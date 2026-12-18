//! Relative drawn offscreen on Direct2D's software device (WARP), read back
//! pixel by pixel. No golden images: the checks are what the default theme
//! promises: the slab's colour and where it ends, text on it, the driver's
//! band and bar, and a car in the pits faded.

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

/// The premultiplied pixel `dst` with colour `rgb` at `alpha` laid over it.
fn over(dst: [u8; 4], rgb: u32, alpha: f32) -> [u8; 4] {
    let src = [(rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF, 0xFF];
    std::array::from_fn(|i| (src[i] as f32 * alpha + dst[i] as f32 * (1.0 - alpha)).round() as u8)
}

/// Identity 1.0's colours, as the default theme uses them.
const CARBON: u32 = 0x090F15;
const PULSE: u32 = 0xD1FF38;

/// The class colour the tests give every car.
const CLASS: u32 = 0x3FA7FF;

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

    // Carbon at 94 %, premultiplied.
    assert!(
        near(at(340, 3), over([0; 4], CARBON, 0.94), 2),
        "the slab's colour, got {:?}",
        at(340, 3)
    );
    // The slab ends after the header and three rows; below it, nothing.
    assert_eq!(at(100, 20 + 3 * 25 + 4)[3], 0, "transparent below the rows");
    // Text (ice, #F4F8FC) is drawn somewhere on the rows.
    let bright = (20..20 + 3 * 25).any(|y| (0..352).any(|x| at(x, y)[0] > 150));
    assert!(bright, "no text drawn on the rows");
    // The rows are car 1, the driver, car 2. At the right edge, past the time
    // column, only the slab and the driver's pulse band are drawn.
    let (ahead, driver, behind) = (at(348, 32), at(348, 57), at(348, 82));
    assert!(
        near(ahead, over([0; 4], CARBON, 0.94), 2),
        "the slab alone on car 1's row, got {ahead:?}"
    );
    assert_eq!(ahead, behind, "no band on the other rows");
    assert!(
        near(driver, over(ahead, PULSE, 0.14), 2),
        "the pulse band at 14 % on the driver's row: {ahead:?} {driver:?} {behind:?}"
    );
}

#[test]
fn marks_each_row_with_its_class_bar_the_drivers_bar_and_fades_a_car_in_the_pits() {
    let mut in_stall = car(2, 3, 0.47);
    in_stall.surface = reo_model::TrackSurface::InPitStall;
    let cars = [car(0, 3, 0.50), car(1, 3, 0.52), in_stall];
    let info = common::edit(common::entries(&cars), |s| {
        for d in &mut s.drivers {
            d.class.color = Some(CLASS);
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
        near(at(1, 32), over([0; 4], CLASS, 1.0), 2),
        "car 1's class bar, got {:?}",
        at(1, 32)
    );
    assert!(
        near(at(0, 57), over([0; 4], PULSE, 1.0), 2)
            && near(at(3, 57), over([0; 4], PULSE, 1.0), 2),
        "the driver's 4 px pulse bar, got {:?} {:?}",
        at(0, 57),
        at(3, 57)
    );
    assert!(
        near(at(4, 57), at(348, 57), 2),
        "the bar ends after 4 px, the band behind it: got {:?}",
        at(4, 57)
    );
    assert!(
        at(3, 32)[2] < 100,
        "the class bar is 3 px, the driver's 4: got {:?}",
        at(3, 32)
    );
    // Faded to 68 % over the slab, which the right edge shows alone.
    let faded = at(1, 82);
    assert!(
        near(faded, over(at(348, 82), CLASS, 0.68), 2),
        "a car in the pits has its class bar faded to 68 %, got {faded:?} over {:?}",
        at(348, 82)
    );
}
