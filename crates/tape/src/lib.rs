//! reo's tapes: recordings of a sim's raw data that replay in place of the
//! live sim.
//!
//! A tape holds iRacing's raw shared-memory data, not `reo-model` snapshots:
//! the SDK header and variable table, every telemetry row and every
//! session-info revision. [`Player`] rebuilds the shared-memory image from
//! them, so the real `reo-irsdk` reader and `reo-iracing` adapter run on it as
//! they do live, and a tape stays valid when the adapter or the model changes.
//!
//! [`Player`] reads reo's own `.reo-tape` format and irDashies' `.irdt`,
//! detecting which from the file. [`Recorder`] and [`TapeWriter`] write
//! `.reo-tape`; [`convert`] turns either format into one.
//!
//! A tape is untrusted input: every length is bounds-checked and every size
//! capped, and a corrupt or truncated file gives an [`Error`], never a panic.

mod event;
mod format;
mod image;
mod irdt;
mod name;
mod reader;
mod recorder;
mod writer;

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Duration;

use reo_irsdk::SharedBuffer;

pub use event::{Event, Stamp};
pub use name::{EXTENSION, create_new_tape, default_tape_stem};
pub use recorder::{Recorder, Step};
pub use writer::TapeWriter;

use format::{FLAG_LEAD_LAYOUT, FLAG_LEAD_SESSION, encode_index};
use image::Image;
use irdt::IrdtReader;
use reader::ReoReader;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("not a tape: neither a .reo-tape nor an irDashies .irdt file")]
    NotATape,
    #[error(
        "this tape is format version {found}, and this reo reads only version {}: re-record it",
        format::MAJOR
    )]
    UnsupportedVersion { found: u16 },
    #[error(
        "this tape has no index; re-write it with one (`reo record --tape <tape>`) to jump within it"
    )]
    NoIndex,
    /// The last block was cut off mid-write, as when a recorder crashes while
    /// writing it.
    #[error(
        "the tape ends in the middle of a block; re-write it (`reo record --tape <tape>`) to drop the unfinished block"
    )]
    Truncated,
    #[error("only a .reo-tape can jump; this is an irDashies .irdt tape")]
    CannotJump,
    #[error(transparent)]
    Sdk(#[from] reo_irsdk::Error),
}

pub(crate) fn bad(msg: impl Into<String>) -> Error {
    Error::Invalid(msg.into())
}

/// Which format a tape is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// reo's own `.reo-tape`.
    Reo,
    /// irDashies' `.irdt`, read-only.
    Irdt,
}

/// What a [`Player`] applied to its image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Record {
    /// A telemetry row was published, `elapsed_s` after the recording started.
    Frame { elapsed_s: f64 },
    /// The session-info YAML was revised.
    SessionInfo,
    /// The recorder missed ticks.
    Gap,
    /// The sim disconnected.
    Disconnect,
}

enum Source {
    Reo(ReoReader),
    Irdt(IrdtReader),
}

impl Source {
    fn open(path: &Path) -> Result<(Self, Format), Error> {
        let mut file = File::open(path)?;
        let mut magic = [0u8; 8];
        if file.read_exact(&mut magic).is_err() {
            return Err(Error::NotATape);
        }
        file.seek(SeekFrom::Start(0))?;
        if &magic == format::MAGIC {
            Ok((Self::Reo(ReoReader::open(file)?), Format::Reo))
        } else if &magic == irdt::MAGIC {
            Ok((Self::Irdt(IrdtReader::open(file)?), Format::Irdt))
        } else {
            Err(Error::NotATape)
        }
    }

    fn next_event(&mut self) -> Result<Option<Event<'_>>, Error> {
        match self {
            Self::Reo(r) => r.next_event(),
            Self::Irdt(r) => r.next_event(),
        }
    }
}

/// Plays a tape of either format into an in-process shared-memory image that
/// a [`reo_irsdk::Client`] (or an `IRacingSource`) reads as if it were the sim.
pub struct Player {
    source: Source,
    format: Format,
    image: Image,
    /// A row a jump stopped at, decoded but not yet applied.
    pending: Option<(Stamp, u8)>,
}

impl Player {
    /// Opens a tape, detecting its format from the file.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let (mut source, format) = Source::open(path)?;
        let first = source
            .next_event()?
            .ok_or_else(|| bad("the tape is empty"))?;
        let image = Image::from_layout(&first)?;
        Ok(Self {
            source,
            format,
            image,
            pending: None,
        })
    }

    pub fn format(&self) -> Format {
        self.format
    }

    /// Whether the tape has an index to jump with.
    pub fn has_index(&self) -> bool {
        matches!(&self.source, Source::Reo(r) if r.index().is_some())
    }

    /// The image a [`reo_irsdk::Client`] should read.
    pub fn memory(&self) -> SharedBuffer {
        self.image.memory()
    }

    /// Reads the next record and applies it to the image. `None` at the end
    /// of the tape.
    pub fn next_record(&mut self) -> Result<Option<Record>, Error> {
        if let Some((stamp, buf)) = self.pending.take() {
            let Source::Reo(r) = &self.source else {
                unreachable!("only .reo-tape jumps")
            };
            let row = r.current_row();
            return self.image.apply(&Event::Row { stamp, buf, row });
        }
        loop {
            let Some(event) = self.source.next_event()? else {
                return Ok(None);
            };
            if let Some(record) = self.image.apply(&event)? {
                return Ok(Some(record));
            }
        }
    }

    /// Jumps so that the next record is the first row at or after `to` (the
    /// time since the recording started), with the layout and the session
    /// revision in force there applied. Only a `.reo-tape` with an index can
    /// jump.
    pub fn seek(&mut self, to: Duration) -> Result<(), Error> {
        let Source::Reo(reader) = &mut self.source else {
            return Err(Error::CannotJump);
        };
        let index = reader.index().ok_or(Error::NoIndex)?.to_vec();
        let to_ns = u64::try_from(to.as_nanos()).unwrap_or(u64::MAX);
        let target = index
            .iter()
            .rposition(|e| e.elapsed_ns <= to_ns)
            .unwrap_or(0);
        let before = &index[..=target];
        let layout = before
            .iter()
            .rposition(|e| e.flags & FLAG_LEAD_LAYOUT != 0)
            .ok_or_else(|| bad("the index names no block with the SDK header"))?;
        let session = before
            .iter()
            .rposition(|e| e.flags & FLAG_LEAD_SESSION != 0)
            .filter(|&s| s >= layout);
        self.pending = None;

        // Re-apply what the target block's start depends on but doesn't hold:
        // a block starts with the layout and the session only when they
        // changed during the block before it.
        for block in [Some(layout), session.filter(|&s| s != layout)]
            .into_iter()
            .flatten()
            .filter(|&b| b < target)
        {
            reader.load_block_at(index[block].offset)?;
            while let Some(event) = reader.next_event_in_block()? {
                if matches!(event, Event::Row { .. }) {
                    break;
                }
                self.image.apply(&event)?;
            }
        }

        reader.load_block_at(index[target].offset)?;
        while let Some(event) = reader.next_event()? {
            if let Event::Row { stamp, buf, .. } = event
                && stamp.elapsed >= to
            {
                self.pending = Some((stamp, buf));
                break;
            }
            self.image.apply(&event)?;
        }
        Ok(())
    }
}

/// What [`convert`] wrote.
#[derive(Debug)]
pub struct Converted<W> {
    /// The sink, finished.
    pub out: W,
    /// The input ended in a block cut off mid-write (its recorder crashed),
    /// which was left out.
    pub dropped_cut_block: bool,
}

/// Converts a tape of either format to a `.reo-tape` written to `out`, with
/// an index. A `.reo-tape` whose last block was cut off mid-write converts
/// without that block, so this is also how a crashed recording is recovered.
pub fn convert<W: Write>(input: &Path, out: W) -> Result<Converted<W>, Error> {
    let (mut source, _) = Source::open(input)?;
    let mut writer = TapeWriter::new(out)?;
    let mut dropped_cut_block = false;
    loop {
        match source.next_event() {
            Ok(Some(event)) => writer.write(&event)?,
            Ok(None) => break,
            Err(Error::Truncated) => {
                dropped_cut_block = true;
                break;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(Converted {
        out: writer.finish()?,
        dropped_cut_block,
    })
}

/// What [`reindex`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reindexed {
    /// Blocks the new index lists.
    pub blocks: usize,
    /// Bytes of an unfinished block at the end of the file, removed.
    pub discarded: u64,
}

/// Rebuilds the index of a `.reo-tape` in place by scanning its blocks, so a
/// tape whose recorder crashed can jump again. An unfinished block at the end
/// (cut off mid-write) is removed. [`convert`] does the same into a new file.
pub fn reindex(path: &Path) -> Result<Reindexed, Error> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let data_start = reader::read_file_header(&mut file)?;
    let scan = reader::scan_blocks(&mut file, data_start)?;
    let mut tail = Vec::new();
    encode_index(&scan.blocks, scan.end, &mut tail);
    file.set_len(scan.end)?;
    file.seek(SeekFrom::Start(scan.end))?;
    file.write_all(&tail)?;
    file.sync_all()?;
    Ok(Reindexed {
        blocks: scan.blocks.len(),
        discarded: scan.cut_off,
    })
}
