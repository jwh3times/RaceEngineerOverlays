//! Helpers for driving widgets from the real telemetry service. Every class's
//! estimated lap is 100 s, so a car a fraction `d` of a lap away is `100 * d`
//! seconds away.

#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use reo_model::{CarTelemetry, SessionInfo};
use reo_service::testing::{Event, Script, session, tick};
use reo_service::{Reader, Service, Snapshot};
use reo_widgets::Relative;

/// The snapshot the service publishes after playing `events`.
pub fn snapshot_after(events: Vec<Event>) -> Snapshot {
    let (mut svc, mut reader): (Service<Script>, Reader) = Service::new(Script::new(events));
    for _ in 0..16 {
        svc.step(Duration::ZERO);
    }
    reader.read().snapshot.clone()
}

/// A Relative brought up to the snapshot the service publishes after `events`.
pub fn relative_after(each_side: usize, events: Vec<Event>) -> Relative {
    let mut widget = Relative::new(each_side);
    widget.update(&snapshot_after(events));
    widget
}

/// One live tick of `cars`, the driver in car 0, every car in a 100 s class.
pub fn live(cars: &[CarTelemetry]) -> Vec<Event> {
    vec![Event::Revision(
        tick(1, 0, 10.0, Some(0), cars),
        entries(cars),
    )]
}

pub fn entries(cars: &[CarTelemetry]) -> Arc<SessionInfo> {
    let list: Vec<(u16, Option<f32>)> = cars.iter().map(|c| (c.idx, Some(100.0))).collect();
    session(1, "Spa", &list)
}

/// `info` with its driver entries changed by `f`.
pub fn edit(mut info: Arc<SessionInfo>, f: impl FnOnce(&mut SessionInfo)) -> Arc<SessionInfo> {
    f(Arc::get_mut(&mut info).expect("a fresh session"));
    info
}
