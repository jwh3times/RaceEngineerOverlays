//! Reads irDashies `.irdt` telemetry tapes. Read-only: reo never writes them.
//!
//! The tape holds the original SDK header and variable table, then a stream of
//! checksummed records: telemetry rows, session-info revisions, gaps and
//! disconnects, each stamped with a QueryPerformanceCounter time.

use std::fs::File;
use std::io::{BufReader, Read};
use std::time::Duration;

use reo_irsdk::layout::{HEADER_SIZE, Header, MAX_BUFS, VAR_HEADER_SIZE};

use crate::format::{i32_at, u32_at, u64_at};
use crate::image::MAX_MAPPING_SIZE;
use crate::{Error, Event, Stamp, bad};

pub(crate) const MAGIC: &[u8; 8] = b"IRDTRCE\0";
const FORMAT_VERSION: u32 = 1;
const ENDIAN_MARKER: u32 = 0x0102_0304;
const FILE_HEADER_SIZE: usize = 96;
const RECORD_HEADER_SIZE: usize = 40;
const MAX_PAYLOAD_SIZE: usize = 64 * 1024 * 1024;

pub(crate) struct IrdtReader {
    reader: BufReader<File>,
    sdk: [u8; HEADER_SIZE],
    vars: Vec<u8>,
    session_region: i32,
    mapping_size: u64,
    qpc_frequency: u64,
    layout_pending: bool,
    payload: Vec<u8>,
    ended: bool,
}

impl IrdtReader {
    /// Reads the file header. `file` is positioned at the start.
    pub(crate) fn open(file: File) -> Result<Self, Error> {
        let mut reader = BufReader::with_capacity(1 << 20, file);

        let mut fh = [0u8; FILE_HEADER_SIZE];
        reader
            .read_exact(&mut fh)
            .map_err(|_| bad("truncated .irdt header"))?;
        if &fh[0..8] != MAGIC {
            return Err(bad("not an irDashies telemetry tape"));
        }
        if u32_at(&fh, 8) != FORMAT_VERSION {
            return Err(bad(format!("unsupported .irdt version {}", u32_at(&fh, 8))));
        }
        if u32_at(&fh, 12) != ENDIAN_MARKER {
            return Err(bad(".irdt tape has the wrong byte order"));
        }
        if u32_at(&fh, 16) as usize != FILE_HEADER_SIZE
            || u32_at(&fh, 20) as usize != HEADER_SIZE
            || u32_at(&fh, 24) as usize != VAR_HEADER_SIZE
        {
            return Err(bad(".irdt struct sizes don't match SDK version 2"));
        }
        let var_count = u32_at(&fh, 28) as usize;
        let mapping_size = u64_at(&fh, 32);
        let qpc_frequency = u64_at(&fh, 40);
        let schema_checksum = u32_at(&fh, 56);
        if !(1..=4096).contains(&var_count) {
            return Err(bad(format!("implausible variable count {var_count}")));
        }
        if mapping_size == 0 || mapping_size > MAX_MAPPING_SIZE {
            return Err(bad("implausible mapping size"));
        }
        if qpc_frequency == 0 {
            return Err(bad(".irdt tape has no clock frequency"));
        }

        let mut sdk = [0u8; HEADER_SIZE];
        reader
            .read_exact(&mut sdk)
            .map_err(|_| bad("truncated SDK header"))?;
        let mut vars = vec![0u8; var_count * VAR_HEADER_SIZE];
        reader
            .read_exact(&mut vars)
            .map_err(|_| bad("truncated variable headers"))?;
        if fnv1a(&vars) != schema_checksum {
            return Err(bad("variable schema checksum mismatch"));
        }
        let header = Header::parse(&sdk);
        if !(1..=MAX_BUFS as i32).contains(&header.num_buf) {
            return Err(bad(format!("implausible buffer count {}", header.num_buf)));
        }

        Ok(Self {
            reader,
            sdk,
            vars,
            session_region: header.session_info_len,
            mapping_size,
            qpc_frequency,
            layout_pending: true,
            payload: Vec::new(),
            ended: false,
        })
    }

    /// The next event, starting with the layout from the file header. `None`
    /// at the end of the tape.
    pub(crate) fn next_event(&mut self) -> Result<Option<Event<'_>>, Error> {
        if self.layout_pending {
            self.layout_pending = false;
            return Ok(Some(Event::Layout {
                stamp: Stamp::default(),
                mapping_size: self.mapping_size,
                sdk: &self.sdk,
                vars: &self.vars,
            }));
        }
        if self.ended {
            return Ok(None);
        }
        let mut rh = [0u8; RECORD_HEADER_SIZE];
        match self.reader.read_exact(&mut rh) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                self.ended = true;
                return Ok(None);
            }
            Err(e) => return Err(e.into()),
        }
        let kind = u32_at(&rh, 0);
        if u32_at(&rh, 4) as usize != RECORD_HEADER_SIZE {
            return Err(bad("bad .irdt record header size"));
        }
        let payload_size = u32_at(&rh, 8) as usize;
        if payload_size > MAX_PAYLOAD_SIZE {
            return Err(bad(".irdt record payload too large"));
        }
        let elapsed_ticks = u64_at(&rh, 16);
        let tick = i32_at(&rh, 24);
        let value = i32_at(&rh, 28);
        let checksum = u32_at(&rh, 32);

        self.payload.resize(payload_size, 0);
        self.reader
            .read_exact(&mut self.payload)
            .map_err(|_| bad("truncated .irdt record"))?;
        if fnv1a(&self.payload) != checksum {
            return Err(bad(".irdt record checksum mismatch"));
        }
        let nanos = u128::from(elapsed_ticks) * 1_000_000_000 / u128::from(self.qpc_frequency);
        let stamp = Stamp {
            tick,
            elapsed: Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX)),
        };

        Ok(Some(match kind {
            1 => Event::Row {
                stamp,
                buf: u8::try_from(value)
                    .ok()
                    .filter(|&b| usize::from(b) < MAX_BUFS)
                    .ok_or_else(|| bad("frame record names an invalid buffer"))?,
                row: &self.payload,
            },
            2 => {
                // Recorders may capture the whole session region, NULs and all.
                let text_len = self
                    .payload
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(self.payload.len());
                Event::Session {
                    stamp,
                    update: value,
                    region_len: self
                        .session_region
                        .max(i32::try_from(self.payload.len()).unwrap_or(i32::MAX)),
                    text: &self.payload[..text_len],
                }
            }
            3 => Event::Gap { stamp },
            4 => Event::Disconnect { stamp },
            5 => {
                self.ended = true;
                return Ok(None);
            }
            other => return Err(bad(format!("unknown .irdt record kind {other}"))),
        }))
    }
}

pub(crate) fn fnv1a(bytes: &[u8]) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for &b in bytes {
        h ^= u32::from(b);
        h = h.wrapping_mul(16_777_619);
    }
    h
}
