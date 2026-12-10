//! AGENTS.md rule 2: no allocation per tick on hot paths. The render thread
//! counts frames every pass, so counting them must allocate nothing once a
//! monitor is in the tally. This binary counts heap allocations made on its
//! test thread, so it has its own global allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use reo_overlay::frames::{Shown, Tally};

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
fn allocations_during(f: impl FnOnce()) -> u64 {
    let before = ALLOCATIONS.with(Cell::get);
    f();
    ALLOCATIONS.with(Cell::get) - before
}

#[test]
fn counting_frames_allocates_nothing_once_the_monitors_are_known() {
    let mut tally = Tally::default();
    tally.set_surfaces(["left", "centre", "right"]);
    let mut shown = Shown::default();
    shown.sample(0, 0);

    let allocations = allocations_during(|| {
        for tick in 1..=600_u32 {
            let new = shown.sample(tick, tick);
            tally.add("centre", 1, new);
            tally.add("right", 1, new);
        }
        tally.set_surfaces(["left", "centre", "right"]);
    });
    assert_eq!(allocations, 0);
}
