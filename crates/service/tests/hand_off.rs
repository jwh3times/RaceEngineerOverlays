//! The hand-off across two threads: the service publishes on one, a reader
//! reads on another, and every read must be one complete snapshot.

mod common;

use std::time::{Duration, Instant};

use common::{Steady, session};
use reo_service::Service;

const CARS: usize = 40;
const TICKS: u64 = 100_000;

#[test]
fn every_read_is_a_complete_snapshot_and_sequence_numbers_never_go_backwards() {
    let entries: Vec<_> = (0..CARS as u16).map(|i| (i, Some(100.0))).collect();
    let sessions = vec![session(1, "Spa", &entries), session(2, "Spa", &entries)];
    let (mut svc, mut reader) = Service::new(Steady::new(CARS, sessions, 997));

    let checker = std::thread::spawn(move || {
        let (mut reads, mut fresh, mut last_seq) = (0u64, 0u64, 0u64);
        // Fail rather than hang if the last snapshot never arrives.
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            assert!(
                Instant::now() < deadline,
                "the last snapshot never arrived (seq {last_seq} of {TICKS})"
            );
            let latest = reader.read();
            let s = latest.snapshot;
            reads += 1;
            assert!(s.seq >= last_seq, "seq went from {last_seq} to {}", s.seq);
            assert_eq!(latest.is_new, s.seq != last_seq);
            if latest.is_new {
                fresh += 1;
            }
            last_seq = s.seq;
            if s.seq == 0 {
                continue;
            }
            // Every field is worked out from the tick, which is the seq.
            let t = &s.telemetry;
            assert_eq!(t.tick, s.seq, "telemetry from another snapshot");
            assert_eq!(t.session_time, s.seq as f64 / 60.0);
            assert_eq!(t.cars.len(), CARS);
            for (i, c) in t.cars.iter().enumerate() {
                assert_eq!(c.lap, i32::try_from(s.seq).unwrap(), "car {i} torn");
                assert_eq!(c.lap_dist_pct, Some(Steady::pct(s.seq, i)), "car {i} torn");
            }
            let expected_revision = 1 + i64::try_from((s.seq - 1) / 997 % 2).unwrap();
            assert_eq!(s.session.as_ref().unwrap().revision, expected_revision);
            let rel = s.relative().expect("relative is present");
            assert_eq!(rel.cars().len(), CARS, "relative from another snapshot");
            assert_eq!(rel.cars()[rel.driver_pos()].car_idx, 0);
            for c in rel.cars() {
                let pct = Steady::pct(s.seq, usize::from(c.car_idx));
                let offset = pct - Steady::pct(s.seq, 0);
                let wrapped = offset - offset.round();
                assert!(
                    (c.lap_offset - wrapped).abs() < 1e-5,
                    "car {} offset {} from another tick",
                    c.car_idx,
                    c.lap_offset
                );
            }
            if s.seq == TICKS {
                return (reads, fresh);
            }
        }
    });

    for _ in 0..TICKS {
        svc.step(Duration::ZERO);
    }
    let (reads, fresh) = checker.join().expect("every read was consistent");
    assert!(
        fresh > 1,
        "the reader only ever saw one snapshot ({reads} reads)"
    );
}
