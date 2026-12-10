//! Relative drawn offscreen on Direct2D's software device (WARP), read back
//! pixel by pixel. No golden images: the checks are what the default theme
//! promises (the slab's colour, where it ends, text on it).

#![cfg(windows)]

mod common;

use common::{live, snapshot_after};
use reo_service::Snapshot;
use reo_service::testing::car;
use reo_ui::{Offscreen, Size, Style, Widget};
use reo_widgets::Relative;

/// Within `tolerance` of `want` in every channel.
fn near(got: [u8; 4], want: [u8; 4], tolerance: u8) -> bool {
    got.iter()
        .zip(want)
        .all(|(g, w)| g.abs_diff(w) <= tolerance)
}

#[test]
fn draws_its_rows_on_the_default_slab() {
    let cars = [car(0, 3, 0.50), car(1, 3, 0.52), car(2, 3, 0.47)];
    let snapshot = snapshot_after(live(&cars));
    let style = Style::default();
    let mut w = Relative::new(3);
    Widget::<Snapshot>::update(&mut w, &snapshot);
    assert!(Widget::<Snapshot>::visible(&w));

    // The box fits a 20 px header and 7 rows of 25 px, 352 px wide.
    let size = Widget::<Snapshot>::size(&w, &style);
    assert_eq!(
        size,
        Size {
            width: 352.0,
            height: 195.0
        }
    );

    let mut off = Offscreen::new(352, 195).unwrap();
    off.draw(&style, |c| Widget::<Snapshot>::draw(&w, c))
        .unwrap();
    let px = off.pixels().unwrap();
    let at = |x: usize, y: usize| px[y * 352 + x];

    // #0C0E12 at 82 %, premultiplied.
    assert!(
        near(at(340, 3), [10, 11, 15, 209], 2),
        "the slab's colour, got {:?}",
        at(340, 3)
    );
    // The slab ends after the header and three rows; below it, nothing.
    assert_eq!(at(100, 20 + 3 * 25 + 4)[3], 0, "transparent below the rows");
    // Text (#E8EAED) is drawn somewhere on the rows.
    let bright = (20..20 + 3 * 25).any(|y| (0..352).any(|x| at(x, y)[0] > 150));
    assert!(bright, "no text drawn on the rows");
    // The rows are car 1, the driver, car 2. At the right edge, past the time
    // column, only the slab and the driver's amber band are drawn.
    let (ahead, driver, behind) = (at(348, 32), at(348, 57), at(348, 82));
    assert!(
        driver[0] > ahead[0] + 30 && driver[0] > behind[0] + 30,
        "the amber band is on the driver's row only: {ahead:?} {driver:?} {behind:?}"
    );
    assert_eq!(ahead, behind, "no band on the other rows");
}

#[test]
fn marks_each_row_with_its_class_bar_the_drivers_bar_and_fades_a_car_in_the_pits() {
    let mut in_stall = car(2, 3, 0.47);
    in_stall.surface = reo_model::TrackSurface::InPitStall;
    let cars = [car(0, 3, 0.50), car(1, 3, 0.52), in_stall];
    let info = common::edit(common::entries(&cars), |s| {
        for d in &mut s.drivers {
            d.class.color = Some(0x3FA7FF);
        }
    });
    let events = vec![reo_service::testing::Event::Revision(
        reo_service::testing::tick(1, 0, 10.0, Some(0), &cars),
        info,
    )];
    let snapshot = snapshot_after(events);
    let style = Style::default();
    let mut w = Relative::new(3);
    Widget::<Snapshot>::update(&mut w, &snapshot);
    let mut off = Offscreen::new(352, 195).unwrap();
    off.draw(&style, |c| Widget::<Snapshot>::draw(&w, c))
        .unwrap();
    let px = off.pixels().unwrap();
    let at = |x: usize, y: usize| px[y * 352 + x];

    // Rows: car 1 at y 20..45, the driver at 45..70, car 2 (in its stall) at 70..95.
    assert!(
        near(at(1, 32), [63, 167, 255, 255], 2),
        "car 1's class bar, got {:?}",
        at(1, 32)
    );
    assert!(
        near(at(3, 57), [255, 176, 32, 255], 2),
        "the driver's 4 px amber bar, got {:?}",
        at(3, 57)
    );
    assert!(
        at(3, 32)[2] < 100,
        "the class bar is 3 px, the driver's 4: got {:?}",
        at(3, 32)
    );
    // Faded to 42 % over the slab: well short of car 1's full blue.
    let faded = at(1, 82);
    assert!(
        faded[2] < 180 && faded[2] > 100,
        "a car in the pits has its class bar faded, got {faded:?}"
    );
}
