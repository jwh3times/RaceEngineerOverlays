//! Frames presented and shown per surface, for the app's counters line.
//!
//! The render thread counts each present and samples its swap chain's frame
//! statistics, and adds both to a [`Tally`] about once a second; the app takes
//! the tally about once a minute. Nothing here allocates once a monitor is in
//! the tally, so counting adds nothing to a tick.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Counts the frames one swap chain put on screen, from samples of its frame
/// statistics: the present count of the frame on screen, and the refresh
/// (vblank) count at which it was shown.
///
/// Between two samples, the presents that went by reached the screen only as
/// often as the display refreshed: a present superseded before a refresh was
/// never shown. So the frames shown between samples are the presents that
/// went by, at most one for each refresh.
///
/// The render thread samples after every present and about once a second,
/// so a sample rarely spans more than one present. The refresh count is the
/// one the newest shown frame appeared at, so after an idle stretch a frame
/// superseded within a burst can still count as shown: the figure is at most
/// the frames truly shown plus such frames. With a sync interval of one and a
/// present only when the swap chain's waitable object allows it, frames are
/// queued rather than superseded, and frames shown equal frames presented
/// while the display keeps up.
#[derive(Debug, Default)]
pub struct Shown {
    last: Option<(u32, u32)>,
}

impl Shown {
    /// Takes a sample and returns the frames shown since the last one. The
    /// first sample, and the first after [`disjoint`](Self::disjoint), is a
    /// baseline and counts nothing.
    pub fn sample(&mut self, present: u32, refresh: u32) -> u64 {
        let shown = self.last.map_or(0, |(p, r)| {
            u64::from(present.wrapping_sub(p).min(refresh.wrapping_sub(r)))
        });
        self.last = Some((present, refresh));
        shown
    }

    /// The statistics restarted (DXGI reports them disjoint after a display
    /// mode change), so the next sample is a new baseline.
    pub fn disjoint(&mut self) {
        self.last = None;
    }
}

/// The frames one monitor's surface presented and showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceFrames {
    /// The monitor's device path.
    pub monitor: String,
    pub presented: u64,
    pub shown: u64,
}

/// The tally shared between the render thread and the app, even if a thread
/// panicked holding it: it holds only counts.
pub(crate) fn lock(tally: &Mutex<Tally>) -> MutexGuard<'_, Tally> {
    tally.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Frames per monitor since the last take.
#[derive(Debug, Default)]
pub struct Tally {
    entries: Vec<Entry>,
}

#[derive(Debug)]
struct Entry {
    frames: SurfaceFrames,
    /// The monitor has a surface now.
    surface: bool,
}

impl Tally {
    /// The monitors that have a surface now. Each is reported at every take,
    /// with no frames if it drew none; a monitor that lost its surface is
    /// reported once more, with the frames it drew before, then dropped.
    pub fn set_surfaces<'a>(&mut self, monitors: impl IntoIterator<Item = &'a str>) {
        for e in &mut self.entries {
            e.surface = false;
        }
        for monitor in monitors {
            self.entry(monitor).surface = true;
        }
    }

    /// Adds frames to `monitor`'s count.
    pub fn add(&mut self, monitor: &str, presented: u64, shown: u64) {
        let frames = &mut self.entry(monitor).frames;
        frames.presented += presented;
        frames.shown += shown;
    }

    /// Replaces `into` with the frames counted since the last take, in the
    /// order the monitors were first seen, and starts counting again.
    pub fn take(&mut self, into: &mut Vec<SurfaceFrames>) {
        into.clear();
        into.extend(self.entries.iter().map(|e| e.frames.clone()));
        self.entries.retain(|e| e.surface);
        for e in &mut self.entries {
            e.frames.presented = 0;
            e.frames.shown = 0;
        }
    }

    fn entry(&mut self, monitor: &str) -> &mut Entry {
        let i = match self
            .entries
            .iter()
            .position(|e| e.frames.monitor == monitor)
        {
            Some(i) => i,
            None => {
                self.entries.push(Entry {
                    frames: SurfaceFrames {
                        monitor: monitor.to_owned(),
                        presented: 0,
                        shown: 0,
                    },
                    surface: false,
                });
                self.entries.len() - 1
            }
        };
        &mut self.entries[i]
    }
}
