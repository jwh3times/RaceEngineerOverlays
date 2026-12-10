//! Relative's view, built from snapshots of the real telemetry service driven
//! by a scripted source. Expected values are worked by hand: every class's
//! estimated lap is 100 s, so a car a fraction `d` of a lap away is `100 * d`
//! seconds away.

mod common;

use std::time::Duration;

use common::{edit, entries, live, relative_after, snapshot_after};
use reo_model::{CarTelemetry, SessionDefinition, TrackSurface};
use reo_service::testing::{Event, Script, car, session, tick};
use reo_service::{Service, Snapshot};
use reo_widgets::Relative;
use reo_widgets::relative::{Laps, View};

fn order(view: &View) -> Vec<u16> {
    view.rows().iter().map(|r| r.car_idx()).collect()
}

#[test]
fn shows_the_nearest_cars_each_side_from_farthest_ahead_to_farthest_behind() {
    let cars = [
        car(0, 3, 0.50),
        car(1, 3, 0.51),
        car(2, 3, 0.52),
        car(3, 3, 0.53),
        car(4, 3, 0.54),
        car(5, 3, 0.49),
        car(6, 3, 0.48),
        car(7, 3, 0.47),
        car(8, 3, 0.46),
    ];
    let w = relative_after(3, live(&cars));
    let view = w.view().expect("Relative has rows to show");
    assert_eq!(order(view), [3, 2, 1, 0, 5, 6, 7]);
}

#[test]
fn leaves_the_pace_car_out_before_counting_rows() {
    let cars = [
        car(0, 3, 0.50),
        car(1, 3, 0.51),
        car(2, 3, 0.52),
        car(3, 3, 0.53),
        car(4, 3, 0.54),
        car(5, 3, 0.49),
    ];
    let info = edit(entries(&cars), |s| {
        s.drivers
            .iter_mut()
            .find(|d| d.car_idx == 1)
            .unwrap()
            .is_pace_car = true;
    });
    let events = vec![Event::Revision(tick(1, 0, 10.0, Some(0), &cars), info)];
    let w = relative_after(3, events);
    assert_eq!(order(w.view().unwrap()), [4, 3, 2, 0, 5]);
}

/// `c` with its class position set.
fn placed(mut c: CarTelemetry, class_position: u16) -> CarTelemetry {
    c.class_position = Some(class_position);
    c
}

/// Each row's text as (class position, number, name, time, is the driver).
fn texts(view: &View) -> Vec<(String, String, String, String, bool)> {
    view.rows()
        .iter()
        .map(|r| {
            (
                r.class_position().to_owned(),
                r.number().to_owned(),
                r.name().to_owned(),
                r.time().to_owned(),
                r.is_driver(),
            )
        })
        .collect()
}

fn text(
    pos: &str,
    num: &str,
    name: &str,
    time: &str,
    driver: bool,
) -> (String, String, String, String, bool) {
    (pos.into(), num.into(), name.into(), time.into(), driver)
}

#[test]
fn each_row_shows_class_position_number_name_and_the_unsigned_time() {
    let cars = [
        placed(car(0, 3, 0.50), 2),
        placed(car(1, 3, 0.523), 4),
        placed(car(2, 3, 0.47), 5),
    ];
    let info = edit(entries(&cars), |s| {
        for (idx, num) in [(0, "12"), (1, "7"), (2, "44")] {
            s.drivers
                .iter_mut()
                .find(|d| d.car_idx == idx)
                .unwrap()
                .car_number = num.into();
        }
    });
    let events = vec![Event::Revision(tick(1, 0, 10.0, Some(0), &cars), info)];
    let w = relative_after(3, events);
    assert_eq!(
        texts(w.view().unwrap()),
        [
            text("4", "#7", "Driver 1", "2.3", false),
            text("2", "#12", "Driver 0", "", true),
            text("5", "#44", "Driver 2", "3.0", false),
        ]
    );
}

#[test]
fn a_car_with_no_known_time_shows_a_blank_time() {
    // No class lap time and no best lap for the driver: nothing to scale by.
    let cars = [car(0, 3, 0.50), car(1, 3, 0.52)];
    let info = session(1, "Spa", &[(0, None), (1, None)]);
    let events = vec![Event::Revision(tick(1, 0, 10.0, Some(0), &cars), info)];
    let w = relative_after(3, events);
    let times: Vec<&str> = w.view().unwrap().rows().iter().map(|r| r.time()).collect();
    assert_eq!(times, ["", ""]);
}

#[test]
fn shows_nothing_while_the_drivers_car_is_not_in_the_world() {
    let mut me = car(0, 3, 0.50);
    me.surface = TrackSurface::NotInWorld;
    let cars = [me, car(1, 3, 0.52)];
    let w = relative_after(3, live(&cars));
    assert_eq!(w.view(), None);
}

#[test]
fn shows_nothing_once_the_sim_disconnects() {
    let cars = [car(0, 3, 0.50), car(1, 3, 0.52)];
    let mut events = live(&cars);
    events.push(Event::Disconnected);
    let w = relative_after(3, events);
    assert_eq!(w.view(), None);
}

#[test]
fn hides_after_showing_when_the_driver_leaves_the_world() {
    let cars = [car(0, 3, 0.50), car(1, 3, 0.52)];
    let (mut svc, mut reader) = Service::new(Script::new(live(&cars)));
    svc.step(Duration::ZERO);
    let mut w = Relative::new(3);
    w.update(reader.read().snapshot);
    assert!(w.view().is_some(), "shown while the driver is on track");

    let mut gone = cars.clone();
    gone[0].surface = TrackSurface::NotInWorld;
    let (mut svc, mut reader) = Service::new(Script::new(live(&gone)));
    svc.step(Duration::ZERO);
    w.update(reader.read().snapshot);
    assert_eq!(w.view(), None);
}

#[test]
fn reports_a_change_only_when_what_it_shows_changes() {
    let cars = [car(0, 3, 0.50), car(1, 3, 0.52)];
    let shown = snapshot_after(live(&cars));
    let mut w = Relative::new(3);
    assert!(w.update(&shown), "the first view is a change");
    assert!(!w.update(&shown), "the same snapshot again is not");

    let mut closer = cars.clone();
    closer[1].lap_dist_pct = Some(0.51);
    assert!(
        w.update(&snapshot_after(live(&closer))),
        "a new time is a change"
    );

    let mut events = live(&closer);
    events.push(Event::Disconnected);
    let gone = snapshot_after(events);
    assert!(w.update(&gone), "hiding is a change");
    assert!(!w.update(&gone), "staying hidden is not");
}

#[test]
fn takes_no_more_than_its_count_behind_when_fewer_are_ahead() {
    let cars = [
        car(0, 3, 0.50),
        car(1, 3, 0.51),
        car(2, 3, 0.49),
        car(3, 3, 0.48),
        car(4, 3, 0.47),
        car(5, 3, 0.46),
        car(6, 3, 0.45),
    ];
    let w = relative_after(3, live(&cars));
    assert_eq!(order(w.view().unwrap()), [1, 0, 2, 3, 4]);
}

#[test]
fn a_car_with_no_number_shows_no_number() {
    // The test session gives every entry an empty car number.
    let cars = [car(0, 3, 0.50), car(1, 3, 0.52)];
    let w = relative_after(3, live(&cars));
    let numbers: Vec<&str> = w
        .view()
        .unwrap()
        .rows()
        .iter()
        .map(|r| r.number())
        .collect();
    assert_eq!(numbers, ["", ""]);
}

#[test]
fn each_row_carries_its_class_colour_as_the_sim_gives_it() {
    let cars = [car(0, 3, 0.50), car(1, 3, 0.52), car(2, 3, 0.47)];
    let info = edit(entries(&cars), |s| {
        s.drivers[0].class.color = Some(0xFF5FA2);
        s.drivers[1].class.color = Some(0xF2C230);
    });
    let events = vec![Event::Revision(tick(1, 0, 10.0, Some(0), &cars), info)];
    let w = relative_after(3, events);
    let colors: Vec<Option<u32>> = w
        .view()
        .unwrap()
        .rows()
        .iter()
        .map(|r| r.class_color())
        .collect();
    assert_eq!(colors, [Some(0xF2C230), Some(0xFF5FA2), None]);
}

#[test]
fn the_licence_chip_shows_class_and_safety_rating_only_when_the_sim_gives_a_class() {
    let cars = [
        car(0, 3, 0.50),
        car(1, 3, 0.52),
        car(2, 3, 0.47),
        car(3, 3, 0.46),
    ];
    let info = edit(entries(&cars), |s| {
        let d = &mut s.drivers;
        d[0].license_class = Some("A".into());
        d[0].safety_rating = Some(3.41);
        d[0].license_color = Some(0x0153DB);
        // A class with no rating: the chip shows the letter alone.
        d[1].license_class = Some("R".into());
        d[1].license_color = Some(0xFC0706);
        // No class: no chip, even with a rating and a colour.
        d[2].safety_rating = Some(2.5);
        d[2].license_color = Some(0x00C702);
        // An AI driver's placeholder licence is never shown.
        d[3].license_class = Some("R".into());
        d[3].safety_rating = Some(0.0);
        d[3].license_color = Some(0x8800A0);
        d[3].is_ai = true;
    });
    let events = vec![Event::Revision(tick(1, 0, 10.0, Some(0), &cars), info)];
    let w = relative_after(3, events);
    let chips: Vec<(&str, Option<u32>)> = w
        .view()
        .unwrap()
        .rows()
        .iter()
        .map(|r| (r.license(), r.license_color()))
        .collect();
    // Rows: car 1 ahead, the driver, then cars 2 and 3 behind.
    assert_eq!(
        chips,
        [
            ("R", Some(0xFC0706)),
            ("A 3.41", Some(0x0153DB)),
            ("", None),
            ("", None),
        ]
    );
}

#[test]
fn the_rating_shows_in_thousands_with_one_decimal_and_blank_when_unknown() {
    let cars = [
        car(0, 3, 0.50),
        car(1, 3, 0.52),
        car(2, 3, 0.51),
        car(3, 3, 0.47),
        car(4, 3, 0.46),
    ];
    let info = edit(entries(&cars), |s| {
        s.drivers[0].rating = Some(2412);
        s.drivers[1].rating = Some(1350);
        s.drivers[2].rating = Some(12_960);
        s.drivers[3].rating = Some(999);
    });
    let events = vec![Event::Revision(tick(1, 0, 10.0, Some(0), &cars), info)];
    let w = relative_after(3, events);
    let ratings: Vec<&str> = w
        .view()
        .unwrap()
        .rows()
        .iter()
        .map(|r| r.rating())
        .collect();
    // Rows: car 1, car 2, the driver, car 3, car 4.
    assert_eq!(ratings, ["1.4k", "13.0k", "2.4k", "1.0k", ""]);
}

#[test]
fn marks_a_car_lapping_the_driver_and_a_car_the_driver_is_lapping() {
    let cars = [
        car(0, 3, 0.50),
        car(1, 4, 0.52), // a lap up on the driver: lapping them
        car(2, 3, 0.51),
        car(3, 2, 0.48), // a lap down: the driver is lapping it
        car(4, 3, 0.47),
    ];
    let w = relative_after(3, live(&cars));
    let laps: Vec<(u16, Laps)> = w
        .view()
        .unwrap()
        .rows()
        .iter()
        .map(|r| (r.car_idx(), r.laps()))
        .collect();
    assert_eq!(
        laps,
        [
            (1, Laps::Lapping),
            (2, Laps::Same),
            (0, Laps::Same),
            (3, Laps::Lapped),
            (4, Laps::Same),
        ]
    );
}

#[test]
fn a_car_on_pit_road_in_its_stall_or_approaching_the_pits_is_shown_in_the_pits() {
    let mut me = car(0, 3, 0.50);
    me.on_pit_road = true;
    let mut on_pit_road = car(1, 3, 0.53);
    on_pit_road.on_pit_road = true;
    let mut in_stall = car(2, 3, 0.52);
    in_stall.surface = TrackSurface::InPitStall;
    let mut approaching = car(3, 3, 0.51);
    approaching.surface = TrackSurface::ApproachingPits;
    let mut off_track = car(4, 3, 0.49);
    off_track.surface = TrackSurface::OffTrack;
    let cars = [
        me,
        on_pit_road,
        in_stall,
        approaching,
        off_track,
        car(5, 3, 0.48),
    ];
    let w = relative_after(3, live(&cars));
    let pits: Vec<(u16, bool)> = w
        .view()
        .unwrap()
        .rows()
        .iter()
        .map(|r| (r.car_idx(), r.in_pits()))
        .collect();
    // The driver's own row is never shown in the pits: it stays the driver's.
    assert_eq!(
        pits,
        [
            (1, true),
            (2, true),
            (3, true),
            (0, false),
            (4, false),
            (5, false)
        ]
    );
}

/// The header after a live tick of the driver (car 0, on lap 12) and car 1,
/// with `time_left` on the session clock, in a session of `laps` laps.
fn header_with(time_left: Option<f64>, laps: Option<u32>) -> String {
    let cars = [car(0, 12, 0.50), car(1, 12, 0.52)];
    let mut t = tick(1, 0, 10.0, Some(0), &cars);
    t.session.time_remaining = time_left;
    let info = edit(entries(&cars), |s| {
        s.sessions = vec![SessionDefinition {
            num: 0,
            laps,
            ..SessionDefinition::default()
        }];
    });
    let w = relative_after(3, vec![Event::Revision(t, info)]);
    w.view().unwrap().header().to_owned()
}

#[test]
fn the_header_shows_the_lap_and_the_time_left_in_a_timed_session() {
    assert_eq!(header_with(Some(1872.6), None), "L12 · 31:12");
    assert_eq!(header_with(Some(307.0), None), "L12 · 05:07");
    assert_eq!(header_with(Some(3725.9), None), "L12 · 1:02:05");
}

#[test]
fn the_header_shows_the_lap_out_of_the_total_in_a_lap_race() {
    assert_eq!(header_with(None, Some(30)), "L12/30");
}

#[test]
fn the_header_shows_both_limits_when_a_lap_race_also_has_a_time_limit() {
    assert_eq!(header_with(Some(3492.0), Some(30)), "L12/30 · 58:12");
}

#[test]
fn the_header_leaves_out_a_lap_before_the_first() {
    let cars = [car(0, 0, 0.50), car(1, 0, 0.52)];
    let mut t = tick(1, 0, 10.0, Some(0), &cars);
    t.session.time_remaining = Some(1872.0);
    let w = relative_after(3, vec![Event::Revision(t, entries(&cars))]);
    assert_eq!(w.view().unwrap().header(), "31:12");
}

#[test]
fn the_header_shows_only_the_lap_with_no_limit() {
    assert_eq!(header_with(None, None), "L12");
}

#[test]
fn a_near_level_car_of_another_class_keeps_its_track_place_with_its_time_unsigned() {
    // The driver's class laps in 100 s, car 1's in 90 s. Car 1 is just ahead
    // on track, but its class's estimate puts it 0.11 s behind on time.
    let mut me = car(0, 3, 0.50);
    me.est_time = Some(50.0);
    let mut other_class = car(1, 3, 0.501);
    other_class.est_time = Some(44.9);
    let mut behind = car(2, 3, 0.49);
    behind.est_time = Some(49.0);
    let cars = [me, other_class, behind];
    let info = session(
        1,
        "Spa",
        &[(0, Some(100.0)), (1, Some(90.0)), (2, Some(100.0))],
    );
    let events = vec![Event::Revision(tick(1, 0, 10.0, Some(0), &cars), info)];
    let w = relative_after(3, events);
    let rows: Vec<(u16, &str)> = w
        .view()
        .unwrap()
        .rows()
        .iter()
        .map(|r| (r.car_idx(), r.time()))
        .collect();
    assert_eq!(rows, [(1, "0.1"), (0, ""), (2, "1.0")]);
}

/// A live tick of the driver and car 1 at lap fraction `pct`, with `left`
/// seconds on the session clock.
fn clocked(pct: f32, left: f64) -> Snapshot {
    let cars = [car(0, 3, 0.50), car(1, 3, pct)];
    let mut t = tick(1, 0, 10.0, Some(0), &cars);
    t.session.time_remaining = Some(left);
    snapshot_after(vec![Event::Revision(t, entries(&cars))])
}

#[test]
fn reports_no_change_when_values_differ_only_below_the_shown_precision() {
    let mut w = Relative::new(3);
    // 2.31 s and 30:00.2 left are shown as 2.3 and 30:00.
    assert!(w.update(&clocked(0.5231, 1800.2)));
    assert_eq!(w.view().unwrap().header(), "L3 · 30:00");
    // 2.34 s and 30:00.7 left: still 2.3 and 30:00.
    assert!(!w.update(&clocked(0.5234, 1800.7)), "nothing shown changed");
    assert!(w.update(&clocked(0.5234, 1799.9)), "the clock ticked over");
    assert!(w.update(&clocked(0.525, 1799.9)), "the time went to 2.5");
}

#[test]
fn shows_as_many_cars_each_side_as_it_is_set_to() {
    let cars = [
        car(0, 3, 0.50),
        car(1, 3, 0.51),
        car(2, 3, 0.52),
        car(3, 3, 0.49),
        car(4, 3, 0.48),
    ];
    let w = relative_after(1, live(&cars));
    assert_eq!(order(w.view().unwrap()), [1, 0, 3]);
    let w = relative_after(5, live(&cars));
    assert_eq!(order(w.view().unwrap()), [2, 1, 0, 3, 4]);
}
