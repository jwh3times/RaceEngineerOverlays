//! The service on its own thread: named, waking the render side once per
//! publish, and stopping promptly while the sim publishes nothing.

mod common;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Event, Script, car, tick};
use reo_model::{Poll, SessionInfo, SimId, Telemetry, TelemetrySource};
use reo_service::Service;

/// An idle sim: every poll waits out its timeout, as the adapter does on the
/// sim's data-ready signal, and reports nothing new. It records the longest
/// timeout and the thread it was polled on.
#[derive(Default, Clone)]
struct Idle {
    longest_timeout: Arc<Mutex<Duration>>,
    thread_name: Arc<Mutex<Option<String>>>,
}

impl TelemetrySource for Idle {
    fn sim(&self) -> SimId {
        SimId::IRacing
    }

    fn poll(&mut self, timeout: Duration, _out: &mut Telemetry) -> Poll {
        {
            let mut longest = self.longest_timeout.lock().unwrap();
            *longest = (*longest).max(timeout);
        }
        *self.thread_name.lock().unwrap() = std::thread::current().name().map(str::to_owned);
        std::thread::sleep(timeout);
        Poll::Unchanged
    }

    fn session(&self) -> Option<Arc<SessionInfo>> {
        None
    }
}

#[test]
fn the_thread_is_named_and_stops_within_about_a_second_while_the_sim_is_idle() {
    let idle = Idle::default();
    let (svc, _reader) = Service::new(idle.clone());
    let running = svc.spawn().expect("spawned");
    // Let it settle into its blocking wait.
    std::thread::sleep(Duration::from_millis(200));

    let asked = Instant::now();
    running.stop().expect("the service thread did not panic");
    let took = asked.elapsed();

    assert!(took < Duration::from_millis(1500), "stopping took {took:?}");
    assert!(
        *idle.longest_timeout.lock().unwrap() >= Duration::from_millis(100),
        "the thread spun instead of blocking on the sim"
    );
    assert_eq!(
        idle.thread_name.lock().unwrap().as_deref(),
        Some("reo-service")
    );
}

#[test]
fn the_notifier_is_called_once_per_publish() {
    let calls = Arc::new(AtomicU64::new(0));
    let events = (1..=5)
        .map(|n| Event::Tick(tick(n, 0, n as f64, Some(0), &[car(0, 1, 0.1)])))
        .chain([Event::Unchanged, Event::Disconnected, Event::Unchanged]);
    let (mut svc, mut reader) = Service::new(Script::new(events));
    let counter = calls.clone();
    svc.set_notifier(move || {
        counter.fetch_add(1, Ordering::Relaxed);
    });
    for _ in 0..10 {
        svc.step(Duration::ZERO);
    }
    let seq = reader.read().snapshot.seq;
    assert_eq!(seq, 6, "five ticks and one disconnect");
    assert_eq!(calls.load(Ordering::Relaxed), seq);
}
