//! AGENTS.md rule 2: no allocation per tick on hot paths. Recording a tick,
//! closing a block included, allocates nothing once the buffers have grown.
//! This binary counts heap allocations made by the recording thread, so it
//! has its own global allocator.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use common::{Shared, builder, elapsed_of, publish};
use reo_irsdk::Client;
use reo_tape::{Recorder, Step, TapeWriter};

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

#[test]
fn recording_a_tick_allocates_nothing_in_steady_state() {
    let mem = Shared::new(builder().build());
    mem.edit(|img| img.set_session_info(common::SESSION_1, 1));
    let mut recorder = Recorder::new(Client::new(mem.clone()));
    let mut writer = TapeWriter::new(std::io::sink()).unwrap();

    let mut record = |tick: i32| {
        mem.edit(|img| publish(img, tick));
        assert_eq!(
            recorder.poll_at(&mut writer, elapsed_of(tick)).unwrap(),
            Step::Recorded
        );
    };
    // Warm up: connect, record the layout and session, and close a few blocks
    // so every buffer has reached its size.
    for tick in 0..300 {
        record(tick);
    }

    let before = ALLOCATIONS.with(Cell::get);
    // Five more seconds: every tick, and four block closes.
    for tick in 300..600 {
        record(tick);
    }
    let allocations = ALLOCATIONS.with(Cell::get) - before;
    assert_eq!(allocations, 0, "allocations while recording 300 ticks");
}
