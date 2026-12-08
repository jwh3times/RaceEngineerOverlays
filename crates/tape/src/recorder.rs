//! Records what a [`reo_irsdk::Client`] sees on any shared memory into a tape:
//! the header and variable table on connecting, then every new row and every
//! session-info revision. It only copies out of the shared memory (rule 3).

use std::io::Write;
use std::time::{Duration, Instant};

use reo_irsdk::layout::{HEADER_SIZE, VAR_HEADER_SIZE};
use reo_irsdk::{Client, Frame, SharedMemory, Update};

use crate::{Error, Event, Stamp, TapeWriter, bad};

/// What one [`Recorder::poll`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A new row was recorded.
    Recorded,
    /// Connected, but no new tick since the last poll.
    Unchanged,
    /// The sim isn't connected. The first poll after a connection records a
    /// disconnect.
    Disconnected,
}

/// Copies a sim's raw data into a [`TapeWriter`], one poll at a time.
///
/// In steady state (no layout or session change) a poll allocates nothing.
pub struct Recorder<M> {
    client: Client<M>,
    frame: Frame,
    sdk: [u8; HEADER_SIZE],
    vars: Vec<u8>,
    session: Vec<u8>,
    start: Instant,
    last_tick: Option<i32>,
    connected: bool,
}

impl<M: SharedMemory> Recorder<M> {
    /// Records from `client`, which must not have polled yet, timing records
    /// from now.
    pub fn new(client: Client<M>) -> Self {
        Self {
            client,
            frame: Frame::default(),
            sdk: [0; HEADER_SIZE],
            vars: Vec::new(),
            session: Vec::new(),
            start: Instant::now(),
            last_tick: None,
            connected: false,
        }
    }

    /// Polls once and records what changed, stamped with the time since
    /// [`Self::new`].
    pub fn poll<W: Write>(&mut self, out: &mut TapeWriter<W>) -> Result<Step, Error> {
        let elapsed = self.start.elapsed();
        self.poll_at(out, elapsed)
    }

    /// Like [`Self::poll`], with the time since the recording started given.
    pub fn poll_at<W: Write>(
        &mut self,
        out: &mut TapeWriter<W>,
        elapsed: Duration,
    ) -> Result<Step, Error> {
        let (vars_changed, session_changed) = match self.client.poll(&mut self.frame)? {
            Update::Disconnected => {
                if std::mem::take(&mut self.connected) {
                    let tick = self.last_tick.take().unwrap_or(0);
                    out.write(&Event::Disconnect {
                        stamp: Stamp { tick, elapsed },
                    })?;
                }
                return Ok(Step::Disconnected);
            }
            Update::Unchanged => return Ok(Step::Unchanged),
            Update::NewFrame {
                vars_changed,
                session_changed,
            } => (vars_changed, session_changed),
        };
        self.connected = true;
        let tick = self.frame.tick;
        let stamp = Stamp { tick, elapsed };

        if vars_changed {
            self.copy_layout()?;
            out.write(&Event::Layout {
                stamp,
                mapping_size: self.client.memory().len() as u64,
                sdk: &self.sdk,
                vars: &self.vars,
            })?;
            self.last_tick = None;
        }
        // A failed read leaves the revision unseen, so the next poll retries it.
        if session_changed && let Ok(update) = self.client.read_session_info(&mut self.session) {
            out.write(&Event::Session {
                stamp,
                update,
                region_len: self.client.header().session_info_len,
                text: &self.session,
            })?;
        }
        if self
            .last_tick
            .is_some_and(|prev| tick > prev.wrapping_add(1))
        {
            out.write(&Event::Gap { stamp })?;
        }
        self.last_tick = Some(tick);
        let (buf, _) = self.client.header().latest_buf();
        out.write(&Event::Row {
            stamp,
            buf: buf as u8,
            row: &self.frame.row,
        })?;
        Ok(Step::Recorded)
    }

    /// Copies the SDK header and the variable table out of shared memory.
    fn copy_layout(&mut self) -> Result<(), Error> {
        let mem = self.client.memory();
        if !mem.read_into(0, &mut self.sdk) {
            return Err(bad("shared memory too small for the SDK header"));
        }
        let header = self.client.header();
        let len = usize::try_from(header.num_vars).unwrap_or(0) * VAR_HEADER_SIZE;
        self.vars.resize(len, 0);
        let at = usize::try_from(header.var_header_offset).unwrap_or(usize::MAX);
        if !mem.read_into(at, &mut self.vars) {
            return Err(bad("variable headers outside shared memory"));
        }
        Ok(())
    }
}
