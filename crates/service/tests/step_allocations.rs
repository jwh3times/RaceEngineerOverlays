//! AGENTS.md rule 2: no allocation per tick on hot paths. This binary counts
//! heap allocations made by the stepping thread, so it has its own global
//! allocator.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Duration;

use common::{Steady, session};
use reo_service::{Service, Step};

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

const CARS: usize = 64;

/// Once every slot of the hand-off has been filled, a tick (including one that
/// carries a session revision) allocates nothing, with a reader taking
/// snapshots in between.
#[test]
fn steady_state_steps_allocate_nothing() {
    let entries: Vec<_> = (0..CARS as u16)
        .map(|i| (i, Some(if i % 2 == 0 { 100.0 } else { 90.0 })))
        .collect();
    // Revisions every 7 ticks: about 140 of the 1,000 counted ticks.
    let sessions = vec![
        session(1, "Spa", &entries),
        session(2, "Spa", &entries),
        session(3, "Spa", &entries),
    ];
    let (mut svc, mut reader) = Service::new(Steady::new(CARS, sessions, 7));
    svc.set_notifier(|| {});

    for _ in 0..32 {
        assert_eq!(svc.step(Duration::ZERO), Step::Tick);
        reader.read();
    }
    let mut revised = 0;
    for n in 0..1000 {
        let (step, allocs) = allocations_during(|| svc.step(Duration::ZERO));
        assert_eq!(step, Step::Tick);
        assert_eq!(allocs, 0, "step {n} allocated");
        // Reading on the same thread here also swaps the hand-off's slots.
        if n % 3 == 0 {
            let (latest, allocs) = allocations_during(|| reader.read().snapshot.seq);
            assert!(latest > 0);
            assert_eq!(allocs, 0, "read {n} allocated");
        }
        if svc.source().tick % 7 == 1 {
            revised += 1;
        }
    }
    assert!(revised > 100, "too few revisions were counted: {revised}");
    let latest = reader.read();
    assert!(latest.snapshot.relative().is_some());
    assert_eq!(latest.snapshot.relative().unwrap().cars().len(), CARS);
}
