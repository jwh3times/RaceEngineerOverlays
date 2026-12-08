//! Applies tape events to an in-process shared-memory image, so the real
//! reader and adapter see what the live sim published.

use reo_irsdk::SharedBuffer;
use reo_irsdk::layout::{HEADER_SIZE, Header, MAX_BUFS, STATUS_CONNECTED, tick_count_offset};

use crate::{Error, Event, Record, bad};

/// Largest shared-memory image a tape may ask for.
pub(crate) const MAX_MAPPING_SIZE: u64 = 512 * 1024 * 1024;
/// Largest session-info region a tape may ask for (the reader's own cap).
const MAX_SESSION_REGION: usize = 16 << 20;

pub(crate) struct Image {
    mem: SharedBuffer,
    header: Header,
    scratch: Vec<u8>,
}

impl Image {
    /// An image sized and laid out by the tape's first layout.
    pub(crate) fn from_layout(first: &Event<'_>) -> Result<Self, Error> {
        let &Event::Layout { mapping_size, .. } = first else {
            return Err(bad("the tape doesn't start with the SDK header"));
        };
        if mapping_size == 0 || mapping_size > MAX_MAPPING_SIZE {
            return Err(bad("implausible mapping size"));
        }
        let mut image = Self {
            mem: SharedBuffer::new(vec![0u8; mapping_size as usize]),
            header: Header::default(),
            scratch: Vec::new(),
        };
        image.apply(first)?;
        Ok(image)
    }

    pub(crate) fn memory(&self) -> SharedBuffer {
        self.mem.clone()
    }

    /// Applies one event. Returns the record a player reports for it, or
    /// `None` for a layout, which players apply silently.
    pub(crate) fn apply(&mut self, event: &Event<'_>) -> Result<Option<Record>, Error> {
        use reo_irsdk::SharedMemory;
        Ok(Some(match *event {
            Event::Layout {
                mapping_size,
                sdk,
                vars,
                ..
            } => {
                if mapping_size as usize > self.mem.len() {
                    return Err(bad("the shared-memory size grew during the tape"));
                }
                let header = Header::parse(sdk);
                if !(1..=MAX_BUFS as i32).contains(&header.num_buf) {
                    return Err(bad(format!("implausible buffer count {}", header.num_buf)));
                }
                if !self.mem.write(0, sdk) {
                    return Err(bad("SDK header outside the mapping"));
                }
                let vars_at = usize::try_from(header.var_header_offset)
                    .map_err(|_| bad("negative variable table offset"))?;
                if !self.mem.write(vars_at, vars) {
                    return Err(bad("variable headers outside the mapping"));
                }
                // Start the way the sim does on connecting: no session info, no ticks.
                self.mem.write_i32(4, STATUS_CONNECTED);
                self.mem.write_i32(12, -1);
                self.mem.write_i32(16, 0);
                for i in 0..header.buffer_count() {
                    self.mem.write_i32(tick_count_offset(i), -1);
                }
                debug_assert_eq!(sdk.len(), HEADER_SIZE);
                self.header = header;
                return Ok(None);
            }
            Event::Row { stamp, buf, row } => {
                let index = usize::from(buf);
                if index >= self.header.buffer_count() {
                    return Err(bad("row names an invalid buffer"));
                }
                if i32::try_from(row.len()).ok() != Some(self.header.buf_len) {
                    return Err(bad("row length doesn't match the SDK row length"));
                }
                let offset = usize::try_from(self.header.var_bufs[index].buf_offset)
                    .map_err(|_| bad("negative buffer offset"))?;
                if !self.mem.write(offset, row) {
                    return Err(bad("row outside the mapping"));
                }
                self.mem.write_i32(4, STATUS_CONNECTED);
                self.mem.write_i32(tick_count_offset(index), stamp.tick);
                Record::Frame {
                    elapsed_s: stamp.elapsed.as_secs_f64(),
                }
            }
            Event::Session {
                update,
                region_len,
                text,
                ..
            } => {
                // Like the live sim: the length is the whole reserved region,
                // and the text ends at the first NUL inside it. Zero-fill the
                // rest of the region rather than write a terminator past its
                // end, which would corrupt the variable headers.
                let region = usize::try_from(region_len).unwrap_or(0).max(text.len());
                if region > MAX_SESSION_REGION {
                    return Err(bad("session info too large"));
                }
                let offset = usize::try_from(self.header.session_info_offset)
                    .map_err(|_| bad("negative session info offset"))?;
                self.scratch.clear();
                self.scratch.extend_from_slice(text);
                self.scratch.resize(region, 0);
                if !self.mem.write(offset, &self.scratch) {
                    return Err(bad("session info outside the mapping"));
                }
                self.mem.write_i32(16, region as i32);
                self.mem.write_i32(12, update);
                Record::SessionInfo
            }
            Event::Gap { .. } => Record::Gap,
            Event::Disconnect { .. } => {
                self.mem.write_i32(4, 0);
                Record::Disconnect
            }
        }))
    }
}
