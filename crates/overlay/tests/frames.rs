//! Frames shown, counted from a swap chain's frame statistics, and the tally
//! of frames per monitor that the counters line takes.

use reo_overlay::frames::{Shown, SurfaceFrames, Tally};

#[test]
fn the_first_sample_is_a_baseline_and_counts_nothing() {
    let mut shown = Shown::default();
    assert_eq!(shown.sample(19, 13_912_021), 0);
}

#[test]
fn each_present_shown_on_its_own_refresh_counts_once() {
    let mut shown = Shown::default();
    shown.sample(10, 1_000);
    // Three more presents reached the screen over three refreshes.
    assert_eq!(shown.sample(13, 1_003), 3);
    // An idle stretch: one present over many refreshes.
    assert_eq!(shown.sample(14, 1_200), 1);
}

#[test]
fn presents_beyond_the_refreshes_between_samples_were_never_shown() {
    let mut shown = Shown::default();
    shown.sample(10, 1_000);
    // Five presents, but the display refreshed only twice: at most two of
    // them were on screen.
    assert_eq!(shown.sample(15, 1_002), 2);
}

#[test]
fn nothing_new_on_screen_counts_nothing() {
    let mut shown = Shown::default();
    shown.sample(10, 1_000);
    assert_eq!(shown.sample(10, 1_000), 0);
    assert_eq!(shown.sample(10, 1_060), 0);
}

#[test]
fn counts_carry_across_the_counters_wrapping() {
    let mut shown = Shown::default();
    shown.sample(u32::MAX - 1, u32::MAX);
    assert_eq!(shown.sample(1, 3), 3);
}

#[test]
fn a_disjoint_sample_starts_a_new_baseline() {
    let mut shown = Shown::default();
    shown.sample(10, 1_000);
    // The display mode changed: the statistics restart from other numbers.
    shown.disjoint();
    assert_eq!(shown.sample(500, 9_000_000), 0);
    assert_eq!(shown.sample(502, 9_000_002), 2);
}

fn frames(monitor: &str, presented: u64, shown: u64) -> SurfaceFrames {
    SurfaceFrames {
        monitor: monitor.to_owned(),
        presented,
        shown,
    }
}

#[test]
fn a_take_gives_each_surfaces_frames_since_the_last_take() {
    let mut tally = Tally::default();
    tally.set_surfaces(["left", "centre"]);
    tally.add("left", 60, 58);
    tally.add("centre", 3_600, 3_600);
    tally.add("left", 40, 40);
    let mut taken = Vec::new();
    tally.take(&mut taken);
    assert_eq!(
        taken,
        [frames("left", 100, 98), frames("centre", 3_600, 3_600)]
    );

    tally.add("centre", 10, 9);
    tally.take(&mut taken);
    assert_eq!(taken, [frames("left", 0, 0), frames("centre", 10, 9)]);
}

#[test]
fn a_monitor_that_lost_its_surface_is_reported_once_more_then_dropped() {
    let mut tally = Tally::default();
    tally.set_surfaces(["left", "centre"]);
    tally.add("left", 30, 30);
    // The left monitor was unplugged.
    tally.set_surfaces(["centre"]);
    tally.add("centre", 5, 5);
    let mut taken = Vec::new();
    tally.take(&mut taken);
    assert_eq!(taken, [frames("left", 30, 30), frames("centre", 5, 5)]);

    tally.take(&mut taken);
    assert_eq!(taken, [frames("centre", 0, 0)]);
}

#[test]
fn frames_for_a_monitor_with_no_surface_still_count() {
    let mut tally = Tally::default();
    tally.add("right", 7, 6);
    let mut taken = Vec::new();
    tally.take(&mut taken);
    assert_eq!(taken, [frames("right", 7, 6)]);
}
