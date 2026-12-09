//! A scripted [`TelemetrySource`] and builders for the plain model values it
//! plays, for tests of the service and of the widgets above it. The model needs
//! no shared-memory image, so tests build `Telemetry` and `SessionInfo` directly
//! (`AGENTS.md` rule 5).

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use reo_model::{
    CarClass, CarTelemetry, DriverEntry, Poll, SessionInfo, SessionState, SimId, Telemetry,
    TelemetrySource, TrackInfo, TrackSurface,
};

/// One poll's worth of script.
pub enum Event {
    /// A new tick.
    Tick(Telemetry),
    /// A new tick, reported with `session_changed` after the source starts
    /// returning this session description.
    Revision(Telemetry, Arc<SessionInfo>),
    /// A new tick, after which the source returns this session description
    /// but has not reported `session_changed` for it yet.
    Staged(Telemetry, Arc<SessionInfo>),
    Disconnected,
    Unchanged,
}

/// Plays its events one per poll, then reports `Unchanged` for ever.
#[derive(Default)]
pub struct Script {
    events: VecDeque<Event>,
    session: Option<Arc<SessionInfo>>,
}

impl Script {
    pub fn new(events: impl IntoIterator<Item = Event>) -> Self {
        Self {
            events: events.into_iter().collect(),
            session: None,
        }
    }
}

impl TelemetrySource for Script {
    fn sim(&self) -> SimId {
        SimId::IRacing
    }

    fn poll(&mut self, _timeout: Duration, out: &mut Telemetry) -> Poll {
        match self.events.pop_front() {
            None | Some(Event::Unchanged) => Poll::Unchanged,
            Some(Event::Disconnected) => Poll::Disconnected,
            Some(Event::Tick(t)) => {
                *out = t;
                Poll::Updated {
                    session_changed: false,
                }
            }
            Some(Event::Staged(t, s)) => {
                self.session = Some(s);
                *out = t;
                Poll::Updated {
                    session_changed: false,
                }
            }
            Some(Event::Revision(t, s)) => {
                self.session = Some(s);
                *out = t;
                Poll::Updated {
                    session_changed: true,
                }
            }
        }
    }

    fn session(&self) -> Option<Arc<SessionInfo>> {
        self.session.clone()
    }
}

/// A steady stream of ticks, worked out in place from the tick number, so
/// polling it allocates nothing once `out`'s car slots are sized. Every
/// `revise_every` ticks it moves to the next of `sessions` and reports
/// `session_changed`.
pub struct Steady {
    pub tick: u64,
    pub car_slots: usize,
    pub sessions: Vec<Arc<SessionInfo>>,
    pub revise_every: u64,
    current: Option<Arc<SessionInfo>>,
}

impl Steady {
    pub fn new(car_slots: usize, sessions: Vec<Arc<SessionInfo>>, revise_every: u64) -> Self {
        Self {
            tick: 0,
            car_slots,
            sessions,
            revise_every,
            current: None,
        }
    }

    /// The lap fraction of `car` on tick `tick`: each car a fixed spacing
    /// apart, moving round together.
    pub fn pct(tick: u64, car: usize) -> f32 {
        ((tick as f64 * 0.001 + car as f64 * 0.013) % 1.0) as f32
    }
}

impl TelemetrySource for Steady {
    fn sim(&self) -> SimId {
        SimId::IRacing
    }

    fn poll(&mut self, _timeout: Duration, out: &mut Telemetry) -> Poll {
        self.tick += 1;
        let n = self.tick;
        out.tick = n;
        out.session_time = n as f64 / 60.0;
        out.session.session_num = Some(0);
        out.driver.car_idx = Some(0);
        out.driver.lap_best_time = Some(100.0);
        out.cars.resize_with(self.car_slots, CarTelemetry::default);
        for (i, c) in out.cars.iter_mut().enumerate() {
            c.idx = u16::try_from(i).unwrap();
            c.lap = i32::try_from(n).unwrap();
            c.lap_dist_pct = Some(Self::pct(n, i));
            c.est_time = c.lap_dist_pct.map(|p| p * 100.0);
            c.surface = TrackSurface::OnTrack;
        }
        let session_changed =
            !self.sessions.is_empty() && (n - 1).is_multiple_of(self.revise_every);
        if session_changed {
            let next = usize::try_from((n - 1) / self.revise_every).unwrap() % self.sessions.len();
            self.current = Some(self.sessions[next].clone());
        }
        Poll::Updated { session_changed }
    }

    fn session(&self) -> Option<Arc<SessionInfo>> {
        self.current.clone()
    }
}

/// A tick in session `session_num` at `session_time`, with the driver in car
/// `driver` and these cars in their slots (slots in between are empty).
pub fn tick(
    tick: u64,
    session_num: u16,
    session_time: f64,
    driver: Option<u16>,
    cars: &[CarTelemetry],
) -> Telemetry {
    let slots = cars
        .iter()
        .map(|c| usize::from(c.idx) + 1)
        .max()
        .unwrap_or(0);
    let mut all: Vec<CarTelemetry> = (0..slots)
        .map(|i| CarTelemetry {
            idx: u16::try_from(i).unwrap(),
            ..CarTelemetry::default()
        })
        .collect();
    for c in cars {
        all[usize::from(c.idx)] = c.clone();
    }
    let mut t = Telemetry {
        tick,
        session_time,
        session: SessionState {
            session_num: Some(session_num),
            ..SessionState::default()
        },
        cars: all,
        ..Telemetry::default()
    };
    t.driver.car_idx = driver;
    t
}

/// A car on track on `lap` at lap fraction `pct`.
pub fn car(idx: u16, lap: i32, pct: f32) -> CarTelemetry {
    CarTelemetry {
        idx,
        lap,
        lap_dist_pct: Some(pct),
        surface: TrackSurface::OnTrack,
        ..CarTelemetry::default()
    }
}

/// A session at `track` whose entries are `(car_idx, class estimated lap time)`.
pub fn session(revision: i64, track: &str, entries: &[(u16, Option<f32>)]) -> Arc<SessionInfo> {
    Arc::new(SessionInfo {
        sim: Some(SimId::IRacing),
        revision,
        track: TrackInfo {
            name: track.into(),
            ..TrackInfo::default()
        },
        drivers: entries
            .iter()
            .map(|&(car_idx, est_lap_time)| DriverEntry {
                car_idx,
                name: format!("Driver {car_idx}"),
                class: CarClass {
                    id: est_lap_time.map_or(0, |t| t as i32),
                    est_lap_time,
                    ..CarClass::default()
                },
                ..DriverEntry::default()
            })
            .collect(),
        ..SessionInfo::default()
    })
}
