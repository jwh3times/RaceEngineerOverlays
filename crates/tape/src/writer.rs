//! Writes `.reo-tape` files: about a second of records per zstd block, rows
//! XORed with the row before, and an index at the end.

use std::io::Write;
use std::time::Duration;

use zstd::bulk::Compressor;
use zstd::zstd_safe::CParameter;

use crate::format::{
    BLOCK_HEADER_LEN, BlockHeader, CHUNK_BLOCK, CHUNK_HEADER_LEN, CODEC_ZSTD, FLAG_LEAD_LAYOUT,
    FLAG_LEAD_SESSION, IndexEntry, RECORD_DISCONNECT, RECORD_GAP, RECORD_LAYOUT, RECORD_REPEAT,
    RECORD_ROW, RECORD_SESSION, ROW_PREFIX_LEN, ROW_WHOLE, ROW_XOR, encode_index, file_header,
};
use crate::{Error, Event, Stamp, bad};

/// How much time one block covers.
const BLOCK_SPAN: Duration = Duration::from_secs(1);
/// A block is closed early once its raw records reach this size.
const MAX_BLOCK_RAW: usize = 32 << 20;
/// zstd's level: fast enough to compress a second of 60 Hz rows well inside
/// a tick.
const ZSTD_LEVEL: i32 = 3;
/// Index entries reserved up front: about an hour of blocks.
const INDEX_RESERVE: usize = 4096;

/// Writes one tape. Call [`Self::finish`] to write the index; a tape dropped
/// without it still plays from the start and can be re-indexed.
///
/// Every complete block is flushed to `out` as it is closed, so a recorder
/// that crashes loses at most the open block. In steady state (no layout or
/// session change) writing a row allocates nothing.
pub struct TapeWriter<W: Write> {
    out: W,
    offset: u64,
    compressor: Compressor<'static>,
    block: Vec<u8>,
    packed: Vec<u8>,
    open: Option<OpenBlock>,
    prev_row: Vec<u8>,
    /// The latest layout record's payload; empty before the first.
    layout: Vec<u8>,
    /// The latest session record's payload, if one followed the latest layout.
    session: Vec<u8>,
    has_session: bool,
    /// The layout or session changed after the open block's first row, so the
    /// next block must start with them.
    layout_dirty: bool,
    session_dirty: bool,
    index: Vec<IndexEntry>,
}

struct OpenBlock {
    first: Stamp,
    records: u32,
    rows: u32,
    flags: u8,
}

impl<W: Write> TapeWriter<W> {
    /// Writes the file header to `out`.
    pub fn new(mut out: W) -> Result<Self, Error> {
        let header = file_header();
        out.write_all(&header)?;
        let mut compressor = Compressor::new(ZSTD_LEVEL)?;
        compressor.set_parameter(CParameter::ChecksumFlag(true))?;
        Ok(Self {
            out,
            offset: header.len() as u64,
            compressor,
            block: Vec::with_capacity(1 << 20),
            packed: Vec::new(),
            open: None,
            prev_row: Vec::new(),
            layout: Vec::new(),
            session: Vec::new(),
            has_session: false,
            layout_dirty: false,
            session_dirty: false,
            index: Vec::with_capacity(INDEX_RESERVE),
        })
    }

    /// Appends one event. The first must be a [`Event::Layout`].
    pub fn write(&mut self, event: &Event<'_>) -> Result<(), Error> {
        if self.layout.is_empty() && !matches!(event, Event::Layout { .. }) {
            return Err(bad("a tape must start with the SDK header"));
        }
        let stamp = event.stamp();
        if let Some(open) = &self.open
            && (stamp.elapsed.saturating_sub(open.first.elapsed) >= BLOCK_SPAN
                || self.block.len() >= MAX_BLOCK_RAW)
        {
            self.close_block()?;
        }
        if self.open.is_none() {
            self.open_block(stamp);
        }

        match *event {
            Event::Layout {
                mapping_size,
                sdk,
                vars,
                ..
            } => {
                self.layout.clear();
                self.layout.extend_from_slice(&mapping_size.to_le_bytes());
                self.layout.extend_from_slice(sdk);
                self.layout.extend_from_slice(vars);
                self.push_layout(stamp, 0);
            }
            Event::Row { buf, row, .. } => self.push_row(stamp, buf, row),
            Event::Session {
                update,
                region_len,
                text,
                ..
            } => {
                self.session.clear();
                self.session.extend_from_slice(&update.to_le_bytes());
                self.session.extend_from_slice(&region_len.to_le_bytes());
                self.session.extend_from_slice(text);
                self.has_session = true;
                self.push_session(stamp, 0);
            }
            Event::Gap { .. } => self.push(RECORD_GAP, 0, stamp, &[]),
            Event::Disconnect { .. } => self.push(RECORD_DISCONNECT, 0, stamp, &[]),
        }
        Ok(())
    }

    /// Closes the open block and writes the index. Returns the sink.
    pub fn finish(mut self) -> Result<W, Error> {
        self.close_block()?;
        let mut tail = Vec::new();
        encode_index(&self.index, self.offset, &mut tail);
        self.out.write_all(&tail)?;
        self.out.flush()?;
        Ok(self.out)
    }

    /// Starts a block at `stamp`, leading with whatever changed during the
    /// previous one.
    fn open_block(&mut self, stamp: Stamp) {
        self.open = Some(OpenBlock {
            first: stamp,
            records: 0,
            rows: 0,
            flags: 0,
        });
        if std::mem::take(&mut self.layout_dirty) {
            self.push_layout(stamp, RECORD_REPEAT);
        }
        if std::mem::take(&mut self.session_dirty) && self.has_session {
            self.push_session(stamp, RECORD_REPEAT);
        }
    }

    /// Appends the stored layout and notes what playback must re-apply.
    fn push_layout(&mut self, stamp: Stamp, flags: u16) {
        let payload = std::mem::take(&mut self.layout);
        self.push(RECORD_LAYOUT, flags, stamp, &payload);
        self.layout = payload;
        // A new layout ends the old connection's session and row sequence.
        self.has_session = false;
        self.session_dirty = false;
        self.prev_row.clear();
        let open = self.open.as_mut().expect("a block is open");
        if open.rows == 0 {
            open.flags = (open.flags | FLAG_LEAD_LAYOUT) & !FLAG_LEAD_SESSION;
        } else {
            self.layout_dirty = true;
        }
    }

    fn push_session(&mut self, stamp: Stamp, flags: u16) {
        let payload = std::mem::take(&mut self.session);
        self.push(RECORD_SESSION, flags, stamp, &payload);
        self.session = payload;
        let open = self.open.as_mut().expect("a block is open");
        if open.rows == 0 {
            open.flags |= FLAG_LEAD_SESSION;
        } else {
            self.session_dirty = true;
        }
    }

    fn push_row(&mut self, stamp: Stamp, buf: u8, row: &[u8]) {
        let open = self.open.as_mut().expect("a block is open");
        let whole = open.rows == 0 || self.prev_row.len() != row.len();
        open.rows += 1;
        let coding = if whole { ROW_WHOLE } else { ROW_XOR };
        self.push_header(RECORD_ROW, 0, stamp, ROW_PREFIX_LEN + row.len());
        self.block.extend_from_slice(&[buf, coding, 0, 0]);
        if whole {
            self.block.extend_from_slice(row);
            self.prev_row.clear();
            self.prev_row.extend_from_slice(row);
        } else {
            self.block
                .extend(row.iter().zip(&self.prev_row).map(|(a, b)| a ^ b));
            self.prev_row.copy_from_slice(row);
        }
    }

    fn push(&mut self, kind: u16, flags: u16, stamp: Stamp, payload: &[u8]) {
        self.push_header(kind, flags, stamp, payload.len());
        self.block.extend_from_slice(payload);
    }

    fn push_header(&mut self, kind: u16, flags: u16, stamp: Stamp, len: usize) {
        let open = self.open.as_mut().expect("a block is open");
        open.records += 1;
        self.block.extend_from_slice(&kind.to_le_bytes());
        self.block.extend_from_slice(&flags.to_le_bytes());
        self.block.extend_from_slice(&(len as u32).to_le_bytes());
        self.block.extend_from_slice(&stamp.tick.to_le_bytes());
        self.block
            .extend_from_slice(&elapsed_ns(stamp).to_le_bytes());
    }

    fn close_block(&mut self) -> Result<(), Error> {
        let Some(open) = self.open.take() else {
            return Ok(());
        };
        // zstd writes into a Vec's spare capacity from its start.
        self.packed.clear();
        self.packed.reserve(zstd::compress_bound(self.block.len()));
        let packed_len = self
            .compressor
            .compress_to_buffer(&self.block, &mut self.packed)?;

        let header = BlockHeader {
            codec: CODEC_ZSTD,
            flags: open.flags,
            raw_len: self.block.len() as u32,
            tick: open.first.tick,
            records: open.records,
            elapsed_ns: elapsed_ns(open.first),
        };
        let chunk_len = BLOCK_HEADER_LEN + packed_len;
        let mut chunk = [0u8; CHUNK_HEADER_LEN];
        chunk[0..4].copy_from_slice(&CHUNK_BLOCK.to_le_bytes());
        chunk[4..8].copy_from_slice(&(chunk_len as u32).to_le_bytes());

        self.out.write_all(&chunk)?;
        self.out.write_all(&header.encode())?;
        self.out.write_all(&self.packed)?;
        self.out.flush()?;
        self.index.push(header.entry(self.offset));
        self.offset += (CHUNK_HEADER_LEN + chunk_len) as u64;
        self.block.clear();
        self.prev_row.clear();
        Ok(())
    }
}

fn elapsed_ns(stamp: Stamp) -> u64 {
    u64::try_from(stamp.elapsed.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Player, Record};
    use reo_irsdk::layout::HEADER_SIZE;
    use reo_irsdk::testing::ImageBuilder;
    use reo_irsdk::{Client, Frame, VarType};

    /// A newer minor version may add record kinds; this reader skips them.
    #[test]
    fn an_unknown_record_kind_is_skipped() {
        let img = ImageBuilder::new().var("Gear", VarType::Int, 1).build();
        let sdk: &[u8; HEADER_SIZE] = img.bytes[..HEADER_SIZE].try_into().unwrap();
        let vars = &img.bytes[HEADER_SIZE..HEADER_SIZE + 144];
        let mut row = vec![0u8; img.row_len()];
        row[0..4].copy_from_slice(&5i32.to_le_bytes());
        let stamp = |tick| Stamp {
            tick,
            elapsed: Duration::from_millis(tick as u64),
        };

        let mut w = TapeWriter::new(Vec::new()).unwrap();
        w.write(&Event::Layout {
            stamp: stamp(0),
            mapping_size: img.bytes.len() as u64,
            sdk,
            vars,
        })
        .unwrap();
        w.push(99, 0, stamp(1), b"from the future");
        w.write(&Event::Row {
            stamp: stamp(2),
            buf: 0,
            row: &row,
        })
        .unwrap();
        w.push(RECORD_SESSION + 100, RECORD_REPEAT, stamp(3), &[]);
        let bytes = w.finish().unwrap();

        let path =
            std::env::temp_dir().join(format!("reo-tape-kind-{}.reo-tape", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let mut player = Player::open(&path).unwrap();
        let records: Vec<_> = std::iter::from_fn(|| player.next_record().unwrap()).collect();
        std::fs::remove_file(&path).ok();
        assert_eq!(records, [Record::Frame { elapsed_s: 0.002 }]);

        let mut client = Client::new(player.memory());
        let mut frame = Frame::default();
        client.poll(&mut frame).unwrap();
        assert_eq!(
            client.vars().handle::<i32>("Gear").unwrap().get(&frame.row),
            Some(5)
        );
    }
}
