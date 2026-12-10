//! The telemetry service: it wraps a [`TelemetrySource`] and, for each tick the
//! sim publishes, builds one [`Snapshot`] holding the tick's telemetry, the
//! current session description, the connection state, the session reset count
//! and the derived state widgets need, computed once for all of them.
//!
//! Snapshots reach widgets through a lock-free, latest-value hand-off: a
//! [`Reader`] always gets the newest complete snapshot, and a slow reader never
//! holds up the service. The service allocates nothing per tick in steady state
//! (`AGENTS.md` rule 2), and everything it publishes is worked out from the
//! sim's session time and the tick's data, never the wall clock, so a tape
//! replays exactly as the live run did.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use reo_model::{Poll, SessionInfo, SimId, Telemetry, TelemetrySource};

mod relative;
use relative::ClassLapTimes;
pub use relative::{Relative, RelativeCar};

pub mod testing;

/// Whether a sim is connected, and how far its session has got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectionState {
    /// The source reports no sim, or a sim with no session.
    #[default]
    NotConnected,
    /// Ticks are arriving, but no session description has been parsed yet.
    Waiting(SimId),
    /// Ticks and a session description.
    Live(SimId),
}

impl ConnectionState {
    /// The sim the data comes from, while one is connected.
    pub fn sim(self) -> Option<SimId> {
        match self {
            Self::NotConnected => None,
            Self::Waiting(sim) | Self::Live(sim) => Some(sim),
        }
    }
}

/// Everything a widget draws from, as of one sim tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// Goes up by one per publish; `0` before the first.
    pub seq: u64,
    pub connection: ConnectionState,
    /// The tick's telemetry. While not connected, the last tick received.
    pub telemetry: Telemetry,
    /// The current session description, shared rather than copied.
    pub session: Option<Arc<SessionInfo>>,
    /// Goes up on the first live tick and whenever the sim's session changes
    /// (a new session number, session time running backwards, or a new track),
    /// but not across a reconnect within the same session. A widget that keeps
    /// anything between ticks clears it when this changes.
    pub session_resets: u64,
    relative: Relative,
}

impl Snapshot {
    /// Copies `src` into `self`, reusing `self`'s allocations.
    fn copy_from(&mut self, src: &Self) {
        let Self {
            seq,
            connection,
            telemetry,
            session,
            session_resets,
            relative,
        } = src;
        self.seq = *seq;
        self.connection = *connection;
        copy_telemetry(&mut self.telemetry, telemetry);
        self.session.clone_from(session);
        self.session_resets = *session_resets;
        self.relative.copy_from(relative);
    }

    /// Relative's derived state: absent while not connected, and while the
    /// driver's car is unknown, not in the world or not placed on the lap.
    pub fn relative(&self) -> Option<&Relative> {
        self.relative.is_present().then_some(&self.relative)
    }
}

/// How far session time may run backwards within one session number before it
/// counts as a restart rather than float noise.
const SESSION_TIME_TOLERANCE_S: f64 = 0.01;

/// What the last live tick was in, to tell when the session changed under it.
struct LiveSession {
    session_num: Option<u16>,
    session_time: f64,
    info: Arc<SessionInfo>,
}

impl LiveSession {
    fn is_same_session(&self, t: &Telemetry, info: &Arc<SessionInfo>) -> bool {
        self.session_num == t.session.session_num
            && t.session_time >= self.session_time - SESSION_TIME_TOLERANCE_S
            && (Arc::ptr_eq(&self.info, info)
                || (self.info.track.name == info.track.name
                    && self.info.track.config == info.track.config))
    }
}

/// `dst = src.clone()`, but keeping `dst.cars`' allocation. A derived `Clone`
/// would allocate a new car list every tick.
fn copy_telemetry(dst: &mut Telemetry, src: &Telemetry) {
    let Telemetry {
        tick,
        session_time,
        session,
        driver,
        cars,
    } = src;
    dst.tick = *tick;
    dst.session_time = *session_time;
    dst.session.clone_from(session);
    dst.driver.clone_from(driver);
    dst.cars.clone_from(cars);
}

/// What one [`Service::step`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A new tick was published.
    Tick,
    /// The connection state changed with no tick; a snapshot was published.
    ConnectionChanged,
    /// Nothing new; nothing published.
    Nothing,
}

/// The newest snapshot, as returned by [`Reader::read`].
#[derive(Clone, Copy, Debug)]
pub struct Latest<'a> {
    pub snapshot: &'a Snapshot,
    /// Whether this snapshot is newer than the one the previous read returned.
    pub is_new: bool,
}

/// The widgets' end of the hand-off.
pub struct Reader {
    output: triple_buffer::Output<Snapshot>,
    last_seq: u64,
}

impl Reader {
    /// The newest complete snapshot. It stays valid until the next read, and
    /// the service never waits for it.
    pub fn read(&mut self) -> Latest<'_> {
        let snapshot = self.output.read();
        let is_new = snapshot.seq != self.last_seq;
        self.last_seq = snapshot.seq;
        Latest { snapshot, is_new }
    }
}

/// Wraps a [`TelemetrySource`] and publishes a [`Snapshot`] for each tick.
pub struct Service<S> {
    source: S,
    /// What the next publish copies into a free slot of the hand-off.
    current: Snapshot,
    /// The session of the last live tick; kept across a disconnect.
    live: Option<LiveSession>,
    class_laps: ClassLapTimes,
    input: triple_buffer::Input<Snapshot>,
    notifier: Option<Box<dyn FnMut() + Send>>,
    /// The result of the last [`Service::poll_source`], until applied.
    polled: Option<Poll>,
}

/// How long the service's thread waits for the sim per poll, and so the
/// longest a stop waits while the sim publishes nothing.
pub const POLL_TIMEOUT: Duration = Duration::from_secs(1);

/// The service running on its own thread.
pub struct Running<S> {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Service<S>>,
}

impl<S> Running<S> {
    /// Stops the thread, within about [`POLL_TIMEOUT`], and gives the service
    /// back. `Err` carries the panic if the thread panicked.
    pub fn stop(self) -> std::thread::Result<Service<S>> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.join()
    }
}

impl<S: TelemetrySource> Service<S> {
    /// Builds the service and the one [`Reader`] of its snapshots.
    pub fn new(source: S) -> (Self, Reader) {
        let (input, output) = triple_buffer::triple_buffer(&Snapshot::default());
        let service = Self {
            source,
            current: Snapshot::default(),
            live: None,
            class_laps: ClassLapTimes::default(),
            input,
            notifier: None,
            polled: None,
        };
        (
            service,
            Reader {
                output,
                last_seq: 0,
            },
        )
    }

    pub fn source(&self) -> &S {
        &self.source
    }

    pub fn source_mut(&mut self) -> &mut S {
        &mut self.source
    }

    /// The telemetry of the last poll that delivered a tick.
    pub fn telemetry(&self) -> &Telemetry {
        &self.current.telemetry
    }

    /// Calls `notify` after every publish, so the render side can be woken once
    /// per new snapshot. It runs on the service's thread and must neither
    /// allocate nor block.
    pub fn set_notifier(&mut self, notify: impl FnMut() + Send + 'static) {
        self.notifier = Some(Box::new(notify));
    }

    /// Runs the service on a thread named `reo-service`, stepping with
    /// [`POLL_TIMEOUT`] until [`Running::stop`].
    pub fn spawn(mut self) -> std::io::Result<Running<S>>
    where
        S: 'static,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let thread = std::thread::Builder::new()
            .name("reo-service".into())
            .spawn(move || {
                while !stopping.load(Ordering::Relaxed) {
                    self.step(POLL_TIMEOUT);
                }
                self
            })?;
        Ok(Running { stop, thread })
    }

    /// Polls the source once, waiting up to `timeout`, and publishes what changed.
    pub fn step(&mut self, timeout: Duration) -> Step {
        self.poll_source(timeout);
        self.apply()
    }

    /// The first half of [`Self::step`]: the source's own poll, into the
    /// service's telemetry. Split out so a tool can time it apart from
    /// [`Self::apply`].
    pub fn poll_source(&mut self, timeout: Duration) -> Poll {
        let poll = self.source.poll(timeout, &mut self.current.telemetry);
        self.polled = Some(poll);
        poll
    }

    /// The second half of [`Self::step`]: works out the snapshot from the last
    /// [`Self::poll_source`] and publishes it. Without a poll since the last
    /// apply, it does nothing.
    pub fn apply(&mut self) -> Step {
        let Some(poll) = self.polled.take() else {
            return Step::Nothing;
        };
        let sim = self.source.sim();
        let step = match poll {
            Poll::Unchanged => return Step::Nothing,
            Poll::Disconnected => {
                if self.current.connection == ConnectionState::NotConnected {
                    return Step::Nothing;
                }
                self.current.connection = ConnectionState::NotConnected;
                self.current.relative.clear();
                Step::ConnectionChanged
            }
            Poll::Updated { session_changed } => {
                if session_changed {
                    self.current.session = self.source.session();
                }
                self.current.connection = match &self.current.session {
                    Some(info) => {
                        self.track_session(info.clone());
                        ConnectionState::Live(sim)
                    }
                    None => ConnectionState::Waiting(sim),
                };
                let t = &self.current.telemetry;
                self.class_laps
                    .update(t.cars.len(), self.current.session.as_ref());
                relative::derive(&mut self.current.relative, t, &self.class_laps);
                Step::Tick
            }
        };
        self.publish();
        step
    }

    /// Counts a session reset when this live tick is in a different session
    /// from the last one.
    fn track_session(&mut self, info: Arc<SessionInfo>) {
        let t = &self.current.telemetry;
        match &mut self.live {
            Some(last) if last.is_same_session(t, &info) => {
                last.session_time = t.session_time;
                last.info = info;
            }
            last => {
                self.current.session_resets += 1;
                *last = Some(LiveSession {
                    session_num: t.session.session_num,
                    session_time: t.session_time,
                    info,
                });
            }
        }
    }

    fn publish(&mut self) {
        self.current.seq += 1;
        self.input.input_buffer_mut().copy_from(&self.current);
        self.input.publish();
        if let Some(notify) = &mut self.notifier {
            notify();
        }
    }
}
