//! The service's behaviour at its seam: a scripted source goes in, and what the
//! `Reader` returns is checked.

mod common;

use std::time::Duration;

use common::{Event, Script, car, session, tick};
use reo_model::SimId;
use reo_service::{ConnectionState, Service, Step};

const NO_WAIT: Duration = Duration::ZERO;

#[test]
fn connection_moves_from_not_connected_to_waiting_to_live_and_back() {
    let s = session(1, "Spa", &[(0, Some(120.0))]);
    let (mut svc, mut reader) = Service::new(Script::new([
        Event::Disconnected,
        Event::Tick(tick(1, 0, 1.0, Some(0), &[car(0, 1, 0.1)])),
        Event::Revision(tick(2, 0, 1.1, Some(0), &[car(0, 1, 0.1)]), s),
        Event::Disconnected,
        Event::Disconnected,
    ]));

    let first = reader.read();
    assert_eq!(first.snapshot.connection, ConnectionState::NotConnected);
    assert_eq!(first.snapshot.seq, 0);
    assert!(!first.is_new, "nothing has been published yet");

    assert_eq!(
        svc.step(NO_WAIT),
        Step::Nothing,
        "already not connected: no publish"
    );
    assert!(!reader.read().is_new);

    assert_eq!(svc.step(NO_WAIT), Step::Tick);
    let r = reader.read();
    assert!(r.is_new);
    assert_eq!(r.snapshot.seq, 1);
    assert_eq!(
        r.snapshot.connection,
        ConnectionState::Waiting(SimId::IRacing)
    );
    assert_eq!(r.snapshot.connection.sim(), Some(SimId::IRacing));
    assert_eq!(r.snapshot.telemetry.tick, 1);

    assert_eq!(svc.step(NO_WAIT), Step::Tick);
    let r = reader.read();
    assert_eq!(r.snapshot.seq, 2);
    assert_eq!(r.snapshot.connection, ConnectionState::Live(SimId::IRacing));

    assert_eq!(svc.step(NO_WAIT), Step::ConnectionChanged);
    let r = reader.read();
    assert_eq!(r.snapshot.seq, 3);
    assert_eq!(r.snapshot.connection, ConnectionState::NotConnected);
    assert_eq!(r.snapshot.connection.sim(), None);
    assert_eq!(
        r.snapshot.telemetry.tick, 2,
        "the last telemetry stays in the snapshot"
    );

    assert_eq!(svc.step(NO_WAIT), Step::Nothing);
    assert!(!reader.read().is_new);
}

#[test]
fn nothing_is_published_for_an_unchanged_poll() {
    let (mut svc, mut reader) = Service::new(Script::new([
        Event::Tick(tick(1, 0, 1.0, Some(0), &[car(0, 1, 0.1)])),
        Event::Unchanged,
        Event::Unchanged,
    ]));
    assert_eq!(svc.step(NO_WAIT), Step::Tick);
    assert!(reader.read().is_new);
    assert_eq!(svc.step(NO_WAIT), Step::Nothing);
    assert_eq!(svc.step(NO_WAIT), Step::Nothing);
    let r = reader.read();
    assert!(!r.is_new, "an unchanged poll published");
    assert_eq!(r.snapshot.seq, 1);
}

#[test]
fn the_session_description_is_refreshed_only_on_session_changed_and_shared() {
    let s1 = session(1, "Spa", &[(0, Some(120.0))]);
    let s2 = session(2, "Spa", &[(0, Some(120.0)), (1, Some(120.0))]);
    let (mut svc, mut reader) = Service::new(Script::new([
        Event::Revision(tick(1, 0, 1.0, Some(0), &[car(0, 1, 0.1)]), s1.clone()),
        Event::Staged(tick(2, 0, 1.1, Some(0), &[car(0, 1, 0.1)]), s2),
    ]));

    svc.step(NO_WAIT);
    let r = reader.read();
    let held = r.snapshot.session.as_ref().unwrap();
    assert!(
        std::sync::Arc::ptr_eq(held, &s1),
        "the description was copied"
    );

    svc.step(NO_WAIT);
    let r = reader.read();
    assert_eq!(
        r.snapshot.session.as_ref().unwrap().revision,
        1,
        "the description changed without session_changed"
    );
}

/// The session reset count after each tick of `ticks`, all live on one track
/// unless a revision says otherwise.
fn resets(events: Vec<Event>) -> Vec<u64> {
    let (mut svc, mut reader) = Service::new(Script::new(events));
    let mut counts = Vec::new();
    loop {
        match svc.step(NO_WAIT) {
            Step::Nothing => return counts,
            Step::Tick => counts.push(reader.read().snapshot.session_resets),
            Step::ConnectionChanged => {}
        }
    }
}

fn spa_tick(n: u64, session_num: u16, time: f64) -> reo_model::Telemetry {
    tick(n, session_num, time, Some(0), &[car(0, 1, 0.1)])
}

#[test]
fn the_reset_count_rises_on_the_first_live_tick_and_on_a_new_session_number() {
    let spa = session(1, "Spa", &[(0, Some(120.0))]);
    assert_eq!(
        resets(vec![
            Event::Tick(spa_tick(1, 0, 10.0)),
            Event::Revision(spa_tick(2, 0, 10.1), spa),
            Event::Tick(spa_tick(3, 0, 10.2)),
            Event::Tick(spa_tick(4, 1, 0.0)),
            Event::Tick(spa_tick(5, 1, 0.1)),
            Event::Tick(spa_tick(6, 2, 5.0)),
        ]),
        [0, 1, 1, 2, 2, 3]
    );
}

#[test]
fn the_reset_count_rises_when_session_time_runs_backwards() {
    let spa = session(1, "Spa", &[(0, Some(120.0))]);
    assert_eq!(
        resets(vec![
            Event::Revision(spa_tick(1, 0, 100.0), spa),
            // Float noise is not a restart.
            Event::Tick(spa_tick(2, 0, 99.9999)),
            Event::Tick(spa_tick(3, 0, 100.1)),
            Event::Tick(spa_tick(4, 0, 3.0)),
            Event::Tick(spa_tick(5, 0, 3.1)),
        ]),
        [1, 1, 1, 2, 2]
    );
}

#[test]
fn the_reset_count_rises_when_the_track_changes() {
    let spa = session(1, "Spa", &[(0, Some(120.0))]);
    let spa_again = session(2, "Spa", &[(0, Some(120.0)), (1, Some(120.0))]);
    let monza = session(3, "Monza", &[(0, Some(100.0))]);
    assert_eq!(
        resets(vec![
            Event::Revision(spa_tick(1, 0, 100.0), spa),
            Event::Revision(spa_tick(2, 0, 100.1), spa_again),
            Event::Revision(spa_tick(3, 0, 100.2), monza),
            Event::Tick(spa_tick(4, 0, 100.3)),
        ]),
        [1, 1, 2, 2]
    );
}

#[test]
fn a_reconnect_within_the_same_session_keeps_the_reset_count() {
    let spa = session(1, "Spa", &[(0, Some(120.0))]);
    let (mut svc, mut reader) = Service::new(Script::new([
        Event::Revision(spa_tick(1, 0, 100.0), spa),
        Event::Disconnected,
        Event::Disconnected,
        Event::Tick(spa_tick(900, 0, 130.0)),
    ]));
    svc.step(NO_WAIT);
    assert_eq!(reader.read().snapshot.session_resets, 1);
    assert_eq!(svc.step(NO_WAIT), Step::ConnectionChanged);
    assert_eq!(svc.step(NO_WAIT), Step::Nothing);
    assert_eq!(svc.step(NO_WAIT), Step::Tick);
    let r = reader.read();
    assert_eq!(r.snapshot.connection, ConnectionState::Live(SimId::IRacing));
    assert_eq!(
        r.snapshot.session_resets, 1,
        "a reconnect reset the session"
    );
}

/// A short race: a session revision, cars moving round, a disconnect and a
/// new session.
fn race() -> Vec<Event> {
    let spa = session(1, "Spa", &[(0, Some(100.0)), (1, Some(100.0))]);
    let mut events = Vec::new();
    for n in 0..20u16 {
        let pct = f32::from(n) * 0.05;
        let t = tick(
            u64::from(n),
            u16::from(n >= 15),
            f64::from(n) / 60.0,
            Some(0),
            &[car(0, 1, pct), car(1, 2, (pct + 0.97) % 1.0)],
        );
        events.push(match n {
            3 => Event::Revision(t, spa.clone()),
            10 => Event::Disconnected,
            _ => Event::Tick(t),
        });
    }
    events
}

#[test]
fn the_same_script_gives_the_same_snapshots_however_fast_it_is_stepped() {
    let run = |pause: Duration| {
        let (mut svc, mut reader) = Service::new(Script::new(race()));
        let mut seen = Vec::new();
        for _ in 0..25 {
            if svc.step(NO_WAIT) != Step::Nothing {
                seen.push(reader.read().snapshot.clone());
            }
            std::thread::sleep(pause);
        }
        seen
    };
    let fast = run(Duration::ZERO);
    assert_eq!(fast.len(), 20);
    assert_eq!(fast, run(Duration::from_millis(3)));
}

#[test]
fn the_reset_count_rises_when_the_track_config_changes() {
    let config = |revision, config: &str| {
        let mut info = (*session(revision, "Spa", &[(0, Some(120.0))])).clone();
        info.track.config = Some(config.into());
        std::sync::Arc::new(info)
    };
    assert_eq!(
        resets(vec![
            Event::Revision(spa_tick(1, 0, 100.0), config(1, "Grand Prix")),
            Event::Revision(spa_tick(2, 0, 100.1), config(2, "Grand Prix")),
            Event::Revision(spa_tick(3, 0, 100.2), config(3, "Endurance")),
        ]),
        [1, 1, 2]
    );
}

#[test]
fn session_time_running_backwards_is_measured_from_the_latest_tick() {
    let spa = session(1, "Spa", &[(0, Some(120.0))]);
    assert_eq!(
        resets(vec![
            Event::Revision(spa_tick(1, 0, 10.0), spa),
            Event::Tick(spa_tick(2, 0, 500.0)),
            // Still ahead of the first tick, but well behind the latest.
            Event::Tick(spa_tick(3, 0, 50.0)),
        ]),
        [1, 1, 2]
    );
}

#[test]
fn a_backwards_step_just_past_the_float_tolerance_is_a_reset() {
    let spa = session(1, "Spa", &[(0, Some(120.0))]);
    assert_eq!(
        resets(vec![
            Event::Revision(spa_tick(1, 0, 100.0), spa),
            Event::Tick(spa_tick(2, 0, 99.985)),
        ]),
        [1, 2]
    );
}

#[test]
fn apply_without_a_poll_publishes_nothing() {
    let (mut svc, mut reader) = Service::new(Script::new([Event::Tick(spa_tick(1, 0, 1.0))]));
    assert_eq!(svc.apply(), Step::Nothing);
    svc.poll_source(NO_WAIT);
    assert_eq!(svc.apply(), Step::Tick);
    assert_eq!(
        svc.apply(),
        Step::Nothing,
        "the same poll was applied twice"
    );
    assert_eq!(reader.read().snapshot.seq, 1);
}
