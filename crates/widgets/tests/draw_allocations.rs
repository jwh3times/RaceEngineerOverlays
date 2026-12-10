//! AGENTS.md rule 2: no allocation per tick on hot paths. Once warmed up,
//! rebuilding Relative's view from a new snapshot and redrawing it allocate
//! nothing on the heap, and lay out no text that was drawn before. This
//! binary counts heap allocations made by its test thread, so it has its own
//! global allocator.

#![cfg(windows)]

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use common::{edit, entries, snapshot_after};
use reo_model::TrackSurface;
use reo_service::Snapshot;
use reo_service::testing::{Event, car, tick};
use reo_ui::{Offscreen, Style, Widget};
use reo_widgets::Relative;

struct CountingAlloc;

thread_local! {
    static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

fn count() {
    // `try_with`: the allocator also runs while thread-locals are torn down.
    let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
}

// SAFETY: every method forwards to `System` with the caller's arguments, so
// `System` upholds the `GlobalAlloc` contract; counting touches no heap memory.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller's guarantees for `alloc` pass straight through.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller's guarantees for `alloc_zeroed` pass straight through.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        // SAFETY: `ptr` came from `System` (every allocation here does), and
        // the caller's guarantees for `realloc` pass straight through.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `System` with this `layout`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAlloc = CountingAlloc;

/// Heap allocations `f` makes on this thread.
fn allocations_during<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = ALLOCATIONS.with(Cell::get);
    let out = f();
    (out, ALLOCATIONS.with(Cell::get) - before)
}

/// A field of seven cars around the driver, with everything a row can show:
/// class colours, licences, ratings, a car lapping the driver, one lapped and
/// one in the pits, in a timed session. `step` moves the cars and the clock.
fn field(step: u32) -> Snapshot {
    let moved = step as f32 * 0.004;
    let mut cars = [
        car(0, 12, 0.50),
        car(1, 13, 0.53 + moved),
        car(2, 12, 0.52 - moved),
        car(3, 12, 0.51 + moved),
        car(4, 11, 0.49 - moved),
        car(5, 12, 0.48 + moved),
        car(6, 12, 0.47 - moved),
    ];
    cars[5].surface = TrackSurface::InPitStall;
    for (n, c) in cars.iter_mut().enumerate() {
        c.class_position = Some(n as u16 + 1);
    }
    let mut t = tick(1, 0, 10.0, Some(0), &cars);
    t.session.time_remaining = Some(1800.0 - f64::from(step));
    let info = edit(entries(&cars), |s| {
        for (n, d) in s.drivers.iter_mut().enumerate() {
            d.car_number = format!("{}", 10 + n);
            d.class.color = Some(if n % 2 == 0 { 0xFF5FA2 } else { 0xF2C230 });
            d.license_class = Some("A".into());
            d.safety_rating = Some(3.41 + n as f32 * 0.1);
            d.license_color = Some(0x0153DB);
            d.rating = Some(1500 + 250 * n as i32);
        }
    });
    snapshot_after(vec![Event::Revision(t, info)])
}

#[test]
fn a_steady_state_rebuild_and_redraw_allocate_nothing() {
    let style = Style::default();
    let mut w = Relative::new(3);
    let mut off = Offscreen::new(352, 195).unwrap();
    // Two views that differ in every time, the clock and the order, shown in
    // turn: once the strings and the text cache have grown to fit both,
    // nothing more is needed.
    let views = [field(0), field(1)];
    for snapshot in views.iter().cycle().take(6) {
        assert!(Widget::<Snapshot>::update(&mut w, snapshot));
        off.draw(&style, |c| Widget::<Snapshot>::draw(&w, c))
            .unwrap();
    }
    let layouts = off.text_layouts_made();
    for (n, snapshot) in views.iter().cycle().take(20).enumerate() {
        let (changed, allocs) = allocations_during(|| Widget::<Snapshot>::update(&mut w, snapshot));
        assert!(changed, "every other view differs");
        assert_eq!(allocs, 0, "rebuild {n} allocated");
        let (drawn, allocs) =
            allocations_during(|| off.draw(&style, |c| Widget::<Snapshot>::draw(&w, c)));
        drawn.unwrap();
        assert_eq!(allocs, 0, "redraw {n} allocated");
    }
    // Nor does DirectWrite: every text drawn was laid out before.
    assert_eq!(
        off.text_layouts_made(),
        layouts,
        "a redraw laid out text again"
    );
}
