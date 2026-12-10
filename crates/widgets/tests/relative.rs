//! Relative's view, built from snapshots of the real telemetry service driven
//! by a scripted source. Expected values are worked by hand: every class's
//! estimated lap is 100 s, so a car a fraction `d` of a lap away is `100 * d`
//! seconds away.

mod common;

use std::time::Duration;

use common::{edit, entries, live, relative_after, snapshot_after};
use reo_model::{CarTelemetry, TrackSurface};
use reo_service::Service;
use reo_service::testing::{Event, Script, car, session, tick};
use reo_widgets::Relative;
use reo_widgets::relative::View;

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
