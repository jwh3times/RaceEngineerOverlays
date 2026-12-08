//! The `.reo-tape` container. All integers are little-endian.
//!
//! ```text
//! file      = file header, chunk*, [index chunk, trailer]
//! header    = magic "REO-TAPE", major u16, minor u16, header length u16, sim u16,
//!             reserved to the header length
//! chunk     = kind u32, length u32, payload (length bytes)
//! block     = codec u8, flags u8, reserved u16, raw length u32, first tick i32,
//!             record count u32, first elapsed ns u64, data
//!             (data is the raw records, compressed by the codec)
//! record    = kind u16, flags u16, length u32, tick i32, elapsed ns u64, payload
//! index     = count u32, reserved u32, entry*
//! entry     = block offset u64, first tick i32, flags u8, reserved [u8; 3],
//!             first elapsed ns u64
//! trailer   = index chunk offset u64, "REOINDEX"
//! ```
//!
//! A reader skips chunk and record kinds it doesn't know, so a minor version
//! can add them. The first row of every block is whole; later rows in the
//! block are XORed with the row before. A block starts with the layout and the
//! session revision when either changed during the previous block, so playback
//! can start at any block (see [`FLAG_LEAD_LAYOUT`]). Those copies carry
//! [`RECORD_REPEAT`]: playback that reached the block in order skips them, and
//! playback that jumped to it applies them.

/// The first eight bytes of every `.reo-tape`.
pub(crate) const MAGIC: &[u8; 8] = b"REO-TAPE";
/// Bumped when the meaning of something that exists changes. A reader refuses
/// a major version it doesn't know.
pub(crate) const MAJOR: u16 = 1;
/// Bumped when record kinds, chunk kinds or header fields are added.
pub(crate) const MINOR: u16 = 0;
pub(crate) const FILE_HEADER_LEN: usize = 32;
/// The sim a tape holds, in the file header.
pub(crate) const SIM_IRACING: u16 = 1;

pub(crate) const CHUNK_HEADER_LEN: usize = 8;
pub(crate) const CHUNK_BLOCK: u32 = 1;
pub(crate) const CHUNK_INDEX: u32 = 2;

pub(crate) const BLOCK_HEADER_LEN: usize = 24;
pub(crate) const CODEC_STORED: u8 = 0;
pub(crate) const CODEC_ZSTD: u8 = 1;
/// The block's leading records (those before its first row) hold a layout.
pub(crate) const FLAG_LEAD_LAYOUT: u8 = 1;
/// The block's leading records hold a session revision after their last layout.
pub(crate) const FLAG_LEAD_SESSION: u8 = 2;

pub(crate) const RECORD_HEADER_LEN: usize = 20;
pub(crate) const RECORD_LAYOUT: u16 = 1;
pub(crate) const RECORD_ROW: u16 = 2;
pub(crate) const RECORD_SESSION: u16 = 3;
pub(crate) const RECORD_GAP: u16 = 4;
pub(crate) const RECORD_DISCONNECT: u16 = 5;
/// Record flag: a keyframe copy of a layout or session record from an earlier
/// block.
pub(crate) const RECORD_REPEAT: u16 = 1;

pub(crate) const ROW_WHOLE: u8 = 0;
pub(crate) const ROW_XOR: u8 = 1;
/// A row record's payload before the row: buffer index, coding, reserved.
pub(crate) const ROW_PREFIX_LEN: usize = 4;
/// A layout record's payload before the SDK header: the mapping size.
pub(crate) const LAYOUT_PREFIX_LEN: usize = 8;
/// A session record's payload before the text: update, region length.
pub(crate) const SESSION_PREFIX_LEN: usize = 8;

pub(crate) const INDEX_HEADER_LEN: usize = 8;
pub(crate) const INDEX_ENTRY_LEN: usize = 24;
pub(crate) const TRAILER_LEN: usize = 16;
pub(crate) const TRAILER_MAGIC: &[u8; 8] = b"REOINDEX";

/// Largest chunk or decompressed block a reader accepts.
pub(crate) const MAX_CHUNK_LEN: usize = 256 << 20;

/// The fixed fields at the start of a block chunk's payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BlockHeader {
    pub codec: u8,
    pub flags: u8,
    /// Length of the records once unpacked.
    pub raw_len: u32,
    pub tick: i32,
    pub records: u32,
    pub elapsed_ns: u64,
}

impl BlockHeader {
    pub(crate) fn encode(&self) -> [u8; BLOCK_HEADER_LEN] {
        let mut h = [0u8; BLOCK_HEADER_LEN];
        h[0] = self.codec;
        h[1] = self.flags;
        h[4..8].copy_from_slice(&self.raw_len.to_le_bytes());
        h[8..12].copy_from_slice(&self.tick.to_le_bytes());
        h[12..16].copy_from_slice(&self.records.to_le_bytes());
        h[16..24].copy_from_slice(&self.elapsed_ns.to_le_bytes());
        h
    }

    /// Reads the header from the start of a block chunk's payload, which
    /// must be at least [`BLOCK_HEADER_LEN`] long.
    pub(crate) fn decode(b: &[u8]) -> Self {
        Self {
            codec: b[0],
            flags: b[1],
            raw_len: u32_at(b, 4),
            tick: i32_at(b, 8),
            records: u32_at(b, 12),
            elapsed_ns: u64_at(b, 16),
        }
    }

    /// The index entry for this block, found at `offset`.
    pub(crate) fn entry(&self, offset: u64) -> IndexEntry {
        IndexEntry {
            offset,
            tick: self.tick,
            flags: self.flags,
            elapsed_ns: self.elapsed_ns,
        }
    }
}

/// One block, as the index lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IndexEntry {
    pub offset: u64,
    pub tick: i32,
    pub flags: u8,
    pub elapsed_ns: u64,
}

/// The index chunk and the trailer, for an index chunk written at `at`.
pub(crate) fn encode_index(entries: &[IndexEntry], at: u64, out: &mut Vec<u8>) {
    let len = INDEX_HEADER_LEN + entries.len() * INDEX_ENTRY_LEN;
    out.extend_from_slice(&CHUNK_INDEX.to_le_bytes());
    out.extend_from_slice(&(len as u32).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for e in entries {
        out.extend_from_slice(&e.offset.to_le_bytes());
        out.extend_from_slice(&e.tick.to_le_bytes());
        out.extend_from_slice(&[e.flags, 0, 0, 0]);
        out.extend_from_slice(&e.elapsed_ns.to_le_bytes());
    }
    out.extend_from_slice(&at.to_le_bytes());
    out.extend_from_slice(TRAILER_MAGIC);
}

pub(crate) fn file_header() -> [u8; FILE_HEADER_LEN] {
    let mut h = [0u8; FILE_HEADER_LEN];
    h[0..8].copy_from_slice(MAGIC);
    h[8..10].copy_from_slice(&MAJOR.to_le_bytes());
    h[10..12].copy_from_slice(&MINOR.to_le_bytes());
    h[12..14].copy_from_slice(&(FILE_HEADER_LEN as u16).to_le_bytes());
    h[14..16].copy_from_slice(&SIM_IRACING.to_le_bytes());
    h
}

pub(crate) fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

pub(crate) fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().expect("4 bytes"))
}

pub(crate) fn i32_at(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(b[at..at + 4].try_into().expect("4 bytes"))
}

pub(crate) fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().expect("8 bytes"))
}
