//! Reads `.reo-tape` files block by block. Every length is checked against
//! the file and the block before it is used: a tape is untrusted input.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

use reo_irsdk::layout::{HEADER_SIZE, VAR_HEADER_SIZE};
use zstd::bulk::Decompressor;

use crate::format::{
    BLOCK_HEADER_LEN, BlockHeader, CHUNK_BLOCK, CHUNK_HEADER_LEN, CHUNK_INDEX, CODEC_STORED,
    CODEC_ZSTD, FILE_HEADER_LEN, INDEX_ENTRY_LEN, INDEX_HEADER_LEN, IndexEntry, LAYOUT_PREFIX_LEN,
    MAGIC, MAJOR, MAX_CHUNK_LEN, RECORD_DISCONNECT, RECORD_GAP, RECORD_HEADER_LEN, RECORD_LAYOUT,
    RECORD_REPEAT, RECORD_ROW, RECORD_SESSION, ROW_PREFIX_LEN, ROW_WHOLE, ROW_XOR,
    SESSION_PREFIX_LEN, SIM_IRACING, TRAILER_LEN, TRAILER_MAGIC, i32_at, u16_at, u32_at, u64_at,
};
use crate::{Error, Event, Stamp, bad};

/// Longest file header a reader accepts; a minor version may lengthen it.
const MAX_FILE_HEADER_LEN: usize = 4096;

pub(crate) struct ReoReader {
    file: BufReader<File>,
    /// Where `file` is positioned.
    pos: u64,
    file_len: u64,
    next_chunk: u64,
    index: Option<Vec<IndexEntry>>,
    decompressor: Decompressor<'static>,
    packed: Vec<u8>,
    raw: Vec<u8>,
    cursor: usize,
    row: Vec<u8>,
    have_row: bool,
    /// The current block was reached by a jump, not in order.
    jumped: bool,
    ended: bool,
}

/// A record found in the current block: kind, stamp, payload start and length.
type Span = (u16, Stamp, usize, usize);

impl ReoReader {
    /// Reads the file header and, if the tape has one, the index.
    pub(crate) fn open(mut file: File) -> Result<Self, Error> {
        let data_start = read_file_header(&mut file)?;
        let file_len = file.metadata()?.len();
        let index = read_index(&mut file, file_len, data_start);
        file.seek(SeekFrom::Start(data_start))?;
        Ok(Self {
            file: BufReader::with_capacity(1 << 20, file),
            pos: data_start,
            file_len,
            next_chunk: data_start,
            index,
            decompressor: Decompressor::new()?,
            packed: Vec::new(),
            raw: Vec::new(),
            cursor: 0,
            row: Vec::new(),
            have_row: false,
            jumped: false,
            ended: false,
        })
    }

    pub(crate) fn index(&self) -> Option<&[IndexEntry]> {
        self.index.as_deref()
    }

    /// The row of the last row event.
    pub(crate) fn current_row(&self) -> &[u8] {
        &self.row
    }

    /// The next event, loading blocks as needed. `None` at the end of the tape.
    pub(crate) fn next_event(&mut self) -> Result<Option<Event<'_>>, Error> {
        match self.next_span(true)? {
            Some(span) => self.decode(span).map(Some),
            None => Ok(None),
        }
    }

    /// The next event in the current block. `None` at the end of the block.
    pub(crate) fn next_event_in_block(&mut self) -> Result<Option<Event<'_>>, Error> {
        match self.next_span(false)? {
            Some(span) => self.decode(span).map(Some),
            None => Ok(None),
        }
    }

    /// Makes the block at `offset` the current one, from its start, as a
    /// jump: its keyframe copies of the layout and session are played.
    pub(crate) fn load_block_at(&mut self, offset: u64) -> Result<(), Error> {
        self.next_chunk = offset;
        self.ended = false;
        if !self.load_next_block()? {
            return Err(bad("the index points past the last block"));
        }
        self.jumped = true;
        Ok(())
    }

    fn next_span(&mut self, cross_blocks: bool) -> Result<Option<Span>, Error> {
        loop {
            if self.cursor >= self.raw.len() {
                if !cross_blocks || !self.load_next_block()? {
                    return Ok(None);
                }
                continue;
            }
            let rest = self.raw.len() - self.cursor;
            if rest < RECORD_HEADER_LEN {
                return Err(bad("a record header is cut off inside a block"));
            }
            let h = &self.raw[self.cursor..];
            let kind = u16_at(h, 0);
            let flags = u16_at(h, 2);
            let len = u32_at(h, 4) as usize;
            let stamp = Stamp {
                tick: i32_at(h, 8),
                elapsed: std::time::Duration::from_nanos(u64_at(h, 12)),
            };
            if len > rest - RECORD_HEADER_LEN {
                return Err(bad("a record runs past the end of its block"));
            }
            let start = self.cursor + RECORD_HEADER_LEN;
            self.cursor = start + len;
            // A keyframe copy repeats what in-order playback already applied.
            let repeat = flags & RECORD_REPEAT != 0 && !self.jumped;
            if (RECORD_LAYOUT..=RECORD_DISCONNECT).contains(&kind) && !repeat {
                return Ok(Some((kind, stamp, start, len)));
            }
            // A repeat, or a kind from a newer minor version: skip it.
        }
    }

    fn decode(&mut self, (kind, stamp, start, len): Span) -> Result<Event<'_>, Error> {
        let payload = &self.raw[start..start + len];
        Ok(match kind {
            RECORD_LAYOUT => {
                let fixed = LAYOUT_PREFIX_LEN + HEADER_SIZE;
                if len < fixed || !(len - fixed).is_multiple_of(VAR_HEADER_SIZE) {
                    return Err(bad("malformed layout record"));
                }
                self.have_row = false;
                Event::Layout {
                    stamp,
                    mapping_size: u64_at(payload, 0),
                    sdk: payload[LAYOUT_PREFIX_LEN..fixed]
                        .try_into()
                        .expect("HEADER_SIZE bytes"),
                    vars: &payload[fixed..],
                }
            }
            RECORD_ROW => {
                if len < ROW_PREFIX_LEN {
                    return Err(bad("malformed row record"));
                }
                let (buf, coding) = (payload[0], payload[1]);
                let data = &payload[ROW_PREFIX_LEN..];
                match coding {
                    ROW_WHOLE => {
                        self.row.clear();
                        self.row.extend_from_slice(data);
                        self.have_row = true;
                    }
                    ROW_XOR if self.have_row && self.row.len() == data.len() => {
                        for (r, d) in self.row.iter_mut().zip(data) {
                            *r ^= d;
                        }
                    }
                    ROW_XOR => return Err(bad("a delta row has no row to apply to")),
                    other => return Err(bad(format!("unknown row coding {other}"))),
                }
                Event::Row {
                    stamp,
                    buf,
                    row: &self.row,
                }
            }
            RECORD_SESSION => {
                if len < SESSION_PREFIX_LEN {
                    return Err(bad("malformed session record"));
                }
                Event::Session {
                    stamp,
                    update: i32_at(payload, 0),
                    region_len: i32_at(payload, 4),
                    text: &payload[SESSION_PREFIX_LEN..],
                }
            }
            RECORD_GAP => Event::Gap { stamp },
            RECORD_DISCONNECT => Event::Disconnect { stamp },
            _ => unreachable!("next_span returns only known kinds"),
        })
    }

    /// Loads the next block, skipping unknown chunks. `false` at the index or
    /// at a clean end of file.
    fn load_next_block(&mut self) -> Result<bool, Error> {
        self.raw.clear();
        self.cursor = 0;
        self.have_row = false;
        self.jumped = false;
        loop {
            if self.ended {
                return Ok(false);
            }
            let at = self.next_chunk;
            if at == self.file_len {
                self.ended = true;
                return Ok(false);
            }
            let mut ch = [0u8; CHUNK_HEADER_LEN];
            if at.saturating_add(CHUNK_HEADER_LEN as u64) > self.file_len {
                return Err(truncated());
            }
            self.read_at(at, &mut ch)?;
            let kind = u32_at(&ch, 0);
            let len = u32_at(&ch, 4) as usize;
            let end = at + (CHUNK_HEADER_LEN + len) as u64;
            if len > MAX_CHUNK_LEN {
                return Err(bad("a chunk is implausibly large"));
            }
            if end > self.file_len {
                return Err(truncated());
            }
            self.next_chunk = end;
            match kind {
                CHUNK_INDEX => {
                    self.ended = true;
                    return Ok(false);
                }
                CHUNK_BLOCK => {
                    self.read_block(len)?;
                    return Ok(true);
                }
                _ => {} // A chunk kind from a newer minor version: skip it.
            }
        }
    }

    /// Reads and unpacks a block chunk of `len` bytes, the file positioned at
    /// its payload.
    fn read_block(&mut self, len: usize) -> Result<(), Error> {
        if len < BLOCK_HEADER_LEN {
            return Err(bad("malformed block header"));
        }
        self.packed.resize(len, 0);
        let mut packed = std::mem::take(&mut self.packed);
        let read = self.read_next(&mut packed);
        self.packed = packed;
        read?;
        let header = BlockHeader::decode(&self.packed);
        let (codec, raw_len) = (header.codec, header.raw_len as usize);
        if raw_len > MAX_CHUNK_LEN {
            return Err(bad("a block is implausibly large"));
        }
        let data = &self.packed[BLOCK_HEADER_LEN..];
        match codec {
            CODEC_ZSTD => {
                self.raw.clear();
                self.raw.reserve(raw_len);
                let n = self
                    .decompressor
                    .decompress_to_buffer(data, &mut self.raw)
                    .map_err(|e| bad(format!("a block is corrupt ({e})")))?;
                if n != raw_len {
                    return Err(bad("a block's size doesn't match its header"));
                }
            }
            CODEC_STORED if data.len() == raw_len => {
                self.raw.clear();
                self.raw.extend_from_slice(data);
            }
            CODEC_STORED => return Err(bad("a block's size doesn't match its header")),
            other => {
                return Err(bad(format!(
                    "a block uses codec {other}, which this reo doesn't know"
                )));
            }
        }
        Ok(())
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> Result<(), Error> {
        if self.pos != at {
            self.file.seek(SeekFrom::Start(at))?;
            self.pos = at;
        }
        self.read_next(buf)
    }

    fn read_next(&mut self, buf: &mut [u8]) -> Result<(), Error> {
        self.file.read_exact(buf).map_err(|e| {
            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                truncated()
            } else {
                e.into()
            }
        })?;
        self.pos += buf.len() as u64;
        Ok(())
    }
}

fn truncated() -> Error {
    Error::Truncated
}

/// The blocks of a `.reo-tape` whose first chunk starts at `at`, found by
/// scanning chunk headers up to the index or the end of the file.
pub(crate) struct Scan {
    pub blocks: Vec<IndexEntry>,
    /// Where the blocks end: the index, or the end of the file, or the start
    /// of a chunk cut off mid-write.
    pub end: u64,
    /// Bytes of a chunk cut off mid-write at `end`.
    pub cut_off: u64,
}

pub(crate) fn scan_blocks(file: &mut File, mut at: u64) -> Result<Scan, Error> {
    let len = file.metadata()?.len();
    let mut blocks = Vec::new();
    let cut_off = loop {
        let remaining = len.saturating_sub(at);
        if remaining == 0 {
            break 0;
        }
        if remaining < CHUNK_HEADER_LEN as u64 {
            break remaining;
        }
        let mut head = [0u8; CHUNK_HEADER_LEN + BLOCK_HEADER_LEN];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut head[..CHUNK_HEADER_LEN])?;
        let kind = u32_at(&head, 0);
        let chunk_len = u64::from(u32_at(&head, 4));
        if kind == CHUNK_INDEX {
            break 0;
        }
        let end = at + CHUNK_HEADER_LEN as u64 + chunk_len;
        if end > len {
            break remaining;
        }
        if kind == CHUNK_BLOCK {
            if chunk_len < BLOCK_HEADER_LEN as u64 {
                return Err(bad("malformed block header"));
            }
            file.read_exact(&mut head[CHUNK_HEADER_LEN..])?;
            blocks.push(BlockHeader::decode(&head[CHUNK_HEADER_LEN..]).entry(at));
        }
        at = end;
    };
    Ok(Scan {
        blocks,
        end: at,
        cut_off,
    })
}

/// Checks the magic, the major version and the sim. Returns where the first
/// chunk starts; `file` is left just past the fixed header fields.
pub(crate) fn read_file_header(file: &mut File) -> Result<u64, Error> {
    file.seek(SeekFrom::Start(0))?;
    let mut h = [0u8; 16];
    file.read_exact(&mut h)
        .map_err(|_| bad("truncated .reo-tape header"))?;
    if &h[0..8] != MAGIC {
        return Err(bad("not a .reo-tape"));
    }
    let major = u16_at(&h, 8);
    if major != MAJOR {
        return Err(Error::UnsupportedVersion { found: major });
    }
    let header_len = usize::from(u16_at(&h, 12));
    if !(FILE_HEADER_LEN..=MAX_FILE_HEADER_LEN).contains(&header_len) {
        return Err(bad("implausible .reo-tape header length"));
    }
    let sim = u16_at(&h, 14);
    if sim != SIM_IRACING {
        return Err(bad(format!(
            "the tape holds sim {sim}, which this reo can't play"
        )));
    }
    Ok(header_len as u64)
}

/// The index named by the trailer, if the tape has a valid one.
fn read_index(file: &mut File, file_len: u64, data_start: u64) -> Option<Vec<IndexEntry>> {
    let min = data_start + (CHUNK_HEADER_LEN + INDEX_HEADER_LEN + TRAILER_LEN) as u64;
    if file_len < min {
        return None;
    }
    let tail_at = file_len - TRAILER_LEN as u64;
    let mut trailer = [0u8; TRAILER_LEN];
    file.seek(SeekFrom::Start(tail_at)).ok()?;
    file.read_exact(&mut trailer).ok()?;
    if &trailer[8..16] != TRAILER_MAGIC {
        return None;
    }
    let at = u64_at(&trailer, 0);
    if at < data_start || at > tail_at.checked_sub((CHUNK_HEADER_LEN + INDEX_HEADER_LEN) as u64)? {
        return None;
    }
    // The trailer is untrusted: cap what it can make us allocate.
    let chunk_len = usize::try_from(tail_at - at)
        .ok()
        .filter(|&n| n <= CHUNK_HEADER_LEN + MAX_CHUNK_LEN)?;
    let mut chunk = vec![0u8; chunk_len];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut chunk).ok()?;
    let len = u32_at(&chunk, 4) as usize;
    let count = u32_at(&chunk, 8) as usize;
    if u32_at(&chunk, 0) != CHUNK_INDEX
        || CHUNK_HEADER_LEN + len != chunk.len()
        || len != INDEX_HEADER_LEN + count.checked_mul(INDEX_ENTRY_LEN)?
    {
        return None;
    }
    let entries: Vec<IndexEntry> = chunk[CHUNK_HEADER_LEN + INDEX_HEADER_LEN..]
        .as_chunks::<INDEX_ENTRY_LEN>()
        .0
        .iter()
        .map(|e| IndexEntry {
            offset: u64_at(e, 0),
            tick: i32_at(e, 8),
            flags: e[12],
            elapsed_ns: u64_at(e, 16),
        })
        .collect();
    let ordered = entries.windows(2).all(|w| w[0].offset < w[1].offset);
    let inside = entries
        .iter()
        .all(|e| e.offset >= data_start && e.offset < at);
    (ordered && inside).then_some(entries)
}
