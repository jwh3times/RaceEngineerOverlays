//! Relative's derived state, read through the service's `Reader`. Expected
//! values are worked by hand from the spec's rules.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Event, Script, car, session, tick};
use reo_model::{CarTelemetry, SessionInfo, Telemetry, TrackSurface};
use reo_service::{RelativeCar, Service, Snapshot};

/// The snapshot after the service steps through `events`.
fn snapshot_after(events: Vec<Event>) -> Snapshot {
    let (mut svc, mut reader) = Service::new(Script::new(events));
    for _ in 0..16 {
        svc.step(Duration::ZERO);
    }
    reader.read().snapshot.clone()
}

/// One live tick of `cars`, with the driver in car 0.
fn live(t: Telemetry, info: Arc<SessionInfo>) -> Snapshot {
    snapshot_after(vec![Event::Revision(t, info)])
}

fn order(s: &Snapshot) -> Vec<u16> {
    s.relative()
        .expect("relative is present")
        .cars()
        .iter()
        .map(|c| c.car_idx)
        .collect()
}

fn entry(s: &Snapshot, car_idx: u16) -> RelativeCar {
    *s.relative()
        .unwrap()
        .cars()
        .iter()
        .find(|c| c.car_idx == car_idx)
        .unwrap_or_else(|| panic!("car {car_idx} is not in the order"))
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn with(mut c: CarTelemetry, f: impl FnOnce(&mut CarTelemetry)) -> CarTelemetry {
    f(&mut c);
    c
}

#[test]
fn cars_are_ordered_around_the_driver_from_farthest_ahead_to_farthest_behind() {
    let t = tick(
        1,
        0,
        10.0,
        Some(0),
        &[
            car(0, 5, 0.95),
            // Just across the line ahead: +0.10.
            car(1, 6, 0.05),
            // -0.05, tied with car 6.
            car(2, 5, 0.90),
            car(3, 5, 0.50),
            // A lap fraction behind that wraps to +0.45 ahead.
            car(4, 6, 0.40),
            with(car(5, 5, 0.60), |c| c.surface = TrackSurface::NotInWorld),
            // In its pit stall, tied with car 2 at -0.05.
            with(car(6, 5, 0.90), |c| {
                c.surface = TrackSurface::InPitStall;
                c.on_pit_road = true;
            }),
            // No driver entry yet: +0.02.
            car(7, 5, 0.97),
            // In the world but not placed on the lap.
            with(car(8, 5, 0.0), |c| c.lap_dist_pct = None),
        ],
    );
    let info = session(
        1,
        "Spa",
        &[
            (0, Some(120.0)),
            (1, Some(120.0)),
            (2, Some(120.0)),
            (3, Some(120.0)),
            (4, Some(120.0)),
            (5, Some(120.0)),
            (6, Some(120.0)),
            (8, Some(120.0)),
        ],
    );
    let s = live(t, info);
    let rel = s.relative().unwrap();

    assert_eq!(order(&s), [4, 1, 7, 0, 2, 6, 3]);
    assert_eq!(rel.driver_pos(), 3);
    assert_eq!(rel.cars()[rel.driver_pos()].car_idx, 0);
    for (idx, offset) in [
        (4, 0.45),
        (1, 0.10),
        (7, 0.02),
        (0, 0.0),
        (2, -0.05),
        (6, -0.05),
        (3, -0.45),
    ] {
        let got = entry(&s, idx).lap_offset;
        assert!(
            close(got, offset),
            "car {idx}: lap offset {got}, want {offset}"
        );
    }
}

#[test]
fn relative_is_absent_while_the_drivers_car_is_not_placed_in_the_world() {
    let info = || session(1, "Spa", &[(0, Some(120.0)), (1, Some(120.0))]);
    let other = car(1, 5, 0.5);

    let unknown_driver = tick(1, 0, 10.0, None, &[car(0, 5, 0.4), other.clone()]);
    assert!(live(unknown_driver, info()).relative().is_none());

    let in_garage = tick(
        1,
        0,
        10.0,
        Some(0),
        &[
            with(car(0, 5, 0.4), |c| c.surface = TrackSurface::NotInWorld),
            other.clone(),
        ],
    );
    assert!(live(in_garage, info()).relative().is_none());

    let not_placed = tick(
        1,
        0,
        10.0,
        Some(0),
        &[
            with(car(0, 5, 0.4), |c| c.lap_dist_pct = None),
            other.clone(),
        ],
    );
    assert!(live(not_placed, info()).relative().is_none());

    let disconnected = snapshot_after(vec![
        Event::Revision(tick(1, 0, 10.0, Some(0), &[car(0, 5, 0.4), other]), info()),
        Event::Disconnected,
    ]);
    assert!(
        disconnected.relative().is_none(),
        "relative survived the disconnect"
    );
}

#[test]
fn times_follow_each_cars_estimated_time_on_the_drivers_own_pace() {
    // The driver's class laps in 100 s; class 80 laps in 80 s. The driver is
    // 50 s (half a lap) in. The best lap is deliberately not the reference.
    let est = |c: CarTelemetry, est: f32| with(c, |c| c.est_time = Some(est));
    let mut t = tick(
        1,
        0,
        10.0,
        Some(0),
        &[
            est(car(0, 5, 0.5), 50.0),
            // Same class, 60 s in: 0.1 of a lap ahead, 10 s.
            est(car(1, 5, 0.6), 60.0),
            // Class 80, 44 s in: 0.55 of its lap, 0.05 ahead, 5 s on the
            // driver's pace (subtracting raw times would say 6 s behind).
            est(car(2, 5, 0.55), 44.0),
            // Class 80, 72 s in: 0.9 of its lap, 0.4 ahead, 40 s.
            est(car(3, 5, 0.9), 72.0),
            // No estimated time: falls back to its lap offset, -0.05, -5 s.
            car(4, 5, 0.45),
            // No driver entry, so no class lap time: falls back, +0.2, 20 s.
            est(car(5, 5, 0.7), 70.0),
        ],
    );
    t.driver.lap_best_time = Some(200.0);
    let info = session(
        1,
        "Spa",
        &[
            (0, Some(100.0)),
            (1, Some(100.0)),
            (2, Some(80.0)),
            (3, Some(80.0)),
            (4, Some(100.0)),
        ],
    );
    let s = live(t, info);
    for (idx, want) in [
        (0, 0.0),
        (1, 10.0),
        (2, 5.0),
        (3, 40.0),
        (4, -5.0),
        (5, 20.0),
    ] {
        let got = entry(&s, idx).time.expect("a time");
        assert!(close(got, want), "car {idx}: time {got}, want {want}");
    }
}

#[test]
fn estimated_times_wrap_across_the_line() {
    let est = |c: CarTelemetry, est: f32| with(c, |c| c.est_time = Some(est));
    let t = tick(
        1,
        0,
        10.0,
        Some(0),
        &[
            est(car(0, 5, 0.95), 95.0),
            // 0.03 of the next lap: 0.08 ahead, 8 s.
            est(car(1, 6, 0.03), 3.0),
            // Class 80 at 0.9 of its lap: 0.05 behind, -5 s.
            est(car(2, 5, 0.9), 72.0),
        ],
    );
    let info = session(
        1,
        "Spa",
        &[(0, Some(100.0)), (1, Some(100.0)), (2, Some(80.0))],
    );
    let s = live(t, info);
    for (idx, want) in [(1, 8.0), (2, -5.0)] {
        let got = entry(&s, idx).time.expect("a time");
        assert!(close(got, want), "car {idx}: time {got}, want {want}");
    }
}

#[test]
fn without_a_class_lap_time_times_scale_by_the_drivers_best_lap() {
    let mut t = tick(
        1,
        0,
        10.0,
        Some(0),
        &[car(0, 5, 0.95), car(1, 6, 0.05), car(2, 5, 0.90)],
    );
    t.driver.lap_best_time = Some(100.0);
    let info = session(1, "Spa", &[(0, None), (1, None), (2, None)]);
    let s = live(t, info);
    for (idx, want) in [(0, 0.0), (1, 10.0), (2, -5.0)] {
        let got = entry(&s, idx).time.expect("a time");
        assert!(close(got, want), "car {idx}: time {got}, want {want}");
    }
}

#[test]
fn times_are_absent_with_no_lap_time_to_scale_by() {
    let t = tick(1, 0, 10.0, Some(0), &[car(0, 5, 0.5), car(1, 5, 0.6)]);
    let info = session(1, "Spa", &[(0, None), (1, None)]);
    let s = live(t, info);
    assert_eq!(order(&s), [1, 0], "the order needs no lap time");
    for c in s.relative().unwrap().cars() {
        assert_eq!(c.time, None, "car {}", c.car_idx);
    }
}

#[test]
fn laps_up_and_down_count_whole_laps_once_track_position_is_taken_out() {
    let t = tick(
        1,
        0,
        10.0,
        Some(0),
        &[
            car(0, 5, 0.95),
            // A lap up, just ahead across the line.
            car(1, 7, 0.05),
            // A lap down, just behind.
            car(2, 4, 0.90),
            // A lap down, just ahead across the line.
            car(3, 5, 0.05),
            // A lap up, just behind.
            car(4, 6, 0.90),
            // Same lap, just ahead across the line.
            car(5, 6, 0.05),
        ],
    );
    let info = session(1, "Spa", &[(0, Some(100.0))]);
    let s = live(t, info);
    for (idx, want) in [(0, 0), (1, 1), (2, -1), (3, -1), (4, 1), (5, 0)] {
        assert_eq!(entry(&s, idx).laps, want, "car {idx}");
    }
}

#[test]
fn relative_is_worked_out_while_waiting_for_the_session_description() {
    let mut t = tick(1, 0, 10.0, Some(0), &[car(0, 5, 0.5), car(1, 5, 0.6)]);
    t.driver.lap_best_time = Some(100.0);
    let s = snapshot_after(vec![Event::Tick(t)]);
    assert_eq!(order(&s), [1, 0]);
    assert!(close(entry(&s, 1).time.unwrap(), 10.0));
}

#[test]
fn times_follow_a_revised_class_lap_time() {
    let t = |n| tick(n, 0, 10.0, Some(0), &[car(0, 5, 0.5), car(1, 5, 0.6)]);
    let s = snapshot_after(vec![
        Event::Revision(
            t(1),
            session(1, "Spa", &[(0, Some(100.0)), (1, Some(100.0))]),
        ),
        Event::Revision(t(2), session(2, "Spa", &[(0, Some(50.0)), (1, Some(50.0))])),
    ]);
    let got = entry(&s, 1).time.unwrap();
    assert!(close(got, 5.0), "time {got} kept the old class lap time");
}

#[test]
fn class_lap_times_cover_car_slots_that_appear_after_the_session_description() {
    let est = |c: CarTelemetry, est: f32| with(c, |c| c.est_time = Some(est));
    let info = session(
        1,
        "Spa",
        &[(0, Some(100.0)), (1, Some(100.0)), (5, Some(80.0))],
    );
    let s = snapshot_after(vec![
        Event::Revision(
            tick(
                1,
                0,
                10.0,
                Some(0),
                &[est(car(0, 5, 0.5), 50.0), car(1, 5, 0.6)],
            ),
            info,
        ),
        // The same description; the sim now publishes more car slots.
        Event::Tick(tick(
            2,
            0,
            10.1,
            Some(0),
            &[
                est(car(0, 5, 0.5), 50.0),
                car(1, 5, 0.6),
                // Class 80, 44 s in: 0.05 ahead on the driver's pace, 5 s
                // (its lap fraction alone would say 20 s).
                est(car(5, 5, 0.7), 44.0),
            ],
        )),
    ]);
    let got = entry(&s, 5).time.unwrap();
    assert!(
        close(got, 5.0),
        "time {got}: car 5's class lap time was missed"
    );
}

#[test]
fn ties_in_a_full_field_break_by_car_index() {
    // Forty cars in tied pairs: cars k and k + 20 both at k hundredths of a
    // lap, the driver in car 0, level with car 20.
    let cars: Vec<_> = (0..40u16)
        .map(|i| car(i, 3, f32::from(i % 20) * 0.01))
        .collect();
    let s = live(
        tick(1, 0, 10.0, Some(0), &cars),
        session(1, "Spa", &[(0, Some(100.0))]),
    );
    let mut want = Vec::new();
    for k in (0..20u16).rev() {
        want.extend([k, k + 20]);
    }
    assert_eq!(order(&s), want);
    assert_eq!(s.relative().unwrap().driver_pos(), 38);
}
