//! What a tape holds, independent of how it is stored: iRacing's raw data,
//! stamped with the tick and the time since the recording started.

use std::time::Duration;

use reo_irsdk::layout::HEADER_SIZE;

/// When a record happened: the sim's tick and the time since the recording
/// started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    pub tick: i32,
    pub elapsed: Duration,
}

/// One record of iRacing's raw data, borrowed from the reader or recorder
/// that produced it. Rows are always whole here; a tape's delta coding stays
/// inside the format.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event<'a> {
    /// The SDK header and the variable table, as the sim published them when
    /// the reader connected (or the layout changed). `mapping_size` is the size
    /// of the whole shared-memory region.
    Layout {
        stamp: Stamp,
        mapping_size: u64,
        sdk: &'a [u8; HEADER_SIZE],
        vars: &'a [u8],
    },
    /// A telemetry row the sim published into rotating buffer `buf`.
    Row {
        stamp: Stamp,
        buf: u8,
        row: &'a [u8],
    },
    /// A session-info revision: the Windows-1252 text up to its terminator,
    /// the revision number (`sessionInfoUpdate`) and the length of the region
    /// the sim reserved for it (`sessionInfoLen`).
    Session {
        stamp: Stamp,
        update: i32,
        region_len: i32,
        text: &'a [u8],
    },
    /// The recorder missed ticks before `stamp.tick`.
    Gap { stamp: Stamp },
    /// The sim disconnected.
    Disconnect { stamp: Stamp },
}

impl Event<'_> {
    pub fn stamp(&self) -> Stamp {
        match *self {
            Self::Layout { stamp, .. }
            | Self::Row { stamp, .. }
            | Self::Session { stamp, .. }
            | Self::Gap { stamp }
            | Self::Disconnect { stamp } => stamp,
        }
    }
}
