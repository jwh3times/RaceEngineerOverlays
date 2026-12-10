//! A tape played back in real time (or faster) as a [`TelemetrySource`], so
//! the telemetry service can run on its own thread over a tape exactly as it
//! does over the live sim. A developer tool: drivers race live.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use reo_iracing::{Connection, IRacingSource};
use reo_irsdk::{Client, SharedBuffer};
use reo_model::{Poll, SessionInfo, SimId, Telemetry, TelemetrySource};
use reo_tape::{Player, Record};

/// The tape's records fed through the real iRacing adapter, paced to the
/// times they were recorded at, divided by `speed`.
pub struct TapeSource {
    player: Player,
    adapter: IRacingSource<SharedBuffer>,
    speed: f64,
    /// When playback started; set on the first poll.
    start: Option<Instant>,
    ended: bool,
}

impl TapeSource {
    pub fn open(path: &Path, speed: f64) -> Result<Self> {
        let player = Player::open(path).with_context(|| format!("opening {}", path.display()))?;
        let memory = player.memory();
        let adapter = IRacingSource::with_opener(move || {
            Some(Connection {
                client: Client::new(memory.clone()),
                waiter: None,
            })
        });
        Ok(Self {
            player,
            adapter,
            speed,
            start: None,
            ended: false,
        })
    }
}

impl TelemetrySource for TapeSource {
    fn sim(&self) -> SimId {
        self.adapter.sim()
    }

    /// Plays records until one gives a tick, sleeping until each is due. At
    /// the end of the tape the sim is reported disconnected from then on.
    fn poll(&mut self, timeout: Duration, out: &mut Telemetry) -> Poll {
        if self.ended {
            std::thread::sleep(timeout);
            return Poll::Disconnected;
        }
        let start = *self.start.get_or_insert_with(Instant::now);
        loop {
            match self.player.next_record() {
                Ok(Some(Record::Frame { elapsed_s })) => {
                    let due = start + Duration::from_secs_f64(elapsed_s / self.speed);
                    if let Some(wait) = due.checked_duration_since(Instant::now()) {
                        std::thread::sleep(wait);
                    }
                    let poll = self.adapter.poll(Duration::ZERO, out);
                    if poll != Poll::Unchanged {
                        return poll;
                    }
                }
                Ok(Some(_)) => {}
                Ok(None) => {
                    eprintln!("reo-app: the tape has ended");
                    self.ended = true;
                    return Poll::Disconnected;
                }
                Err(e) => {
                    eprintln!("reo-app: reading the tape: {e}");
                    self.ended = true;
                    return Poll::Disconnected;
                }
            }
        }
    }

    fn session(&self) -> Option<Arc<SessionInfo>> {
        self.adapter.session()
    }
}
