//! Seam 1: what the recorder writes, the player gives back, through the real
//! reader and adapter.

mod common;

use std::time::Duration;

use common::{
    GAP, REVISION_2_AT, SESSION_1, SESSION_2, SESSION_CAPACITY, TICKS, TempFile, elapsed_of,
    record_to, source, temp_path,
};
use reo_irsdk::{Client, Frame, Update};
use reo_model::{Poll, Telemetry, TelemetrySource};
use reo_tape::{Error, Format, Player, Record};

#[test]
fn replays_the_same_records_rows_and_session_revisions() {
    let tape = TempFile(temp_path("round-trip.reo-tape"));
    let expected = record_to(&tape.0);

    let mut player = Player::open(&tape.0).unwrap();
    assert_eq!(player.format(), Format::Reo);
    assert!(player.has_index());
    let mut client = Client::new(player.memory());
    let mut frame = Frame::default();
    let mut records = Vec::new();
    let mut rows = Vec::new();
    let mut sessions = Vec::new();
    while let Some(record) = player.next_record().unwrap() {
        records.push(record);
        if let Record::Frame { .. } = record {
            let update = client.poll(&mut frame).unwrap();
            let Update::NewFrame {
                session_changed, ..
            } = update
            else {
                panic!("no new frame after {record:?}: {update:?}");
            };
            rows.push((frame.tick, frame.row.clone()));
            if session_changed {
                let (yaml, revision) = client.session_info().unwrap();
                sessions.push((yaml, revision, client.header().session_info_len));
            }
        }
    }

    assert_eq!(records, expected.records);
    assert_eq!(rows.len(), (TICKS - (GAP.end - GAP.start)) as usize);
    assert!(
        rows == expected.rows,
        "replayed rows differ from the live rows"
    );
    let capacity = SESSION_CAPACITY as i32;
    assert_eq!(
        sessions,
        [
            (SESSION_1.to_owned(), 1, capacity),
            (SESSION_2.to_owned(), 2, capacity)
        ]
    );
    assert_eq!(
        client.poll(&mut frame).unwrap(),
        Update::Disconnected,
        "the disconnect is replayed"
    );
}

#[test]
fn the_adapter_builds_the_same_model_from_the_tape() {
    let tape = TempFile(temp_path("adapter.reo-tape"));
    let expected = record_to(&tape.0);

    let mut player = Player::open(&tape.0).unwrap();
    let mut src = source(player.memory());
    let mut t = Telemetry::default();
    let mut telemetry = Vec::new();
    while let Some(record) = player.next_record().unwrap() {
        if let Record::Frame { .. } = record {
            let revisions = src.session_stats().revisions;
            assert!(matches!(
                src.poll(Duration::ZERO, &mut t),
                Poll::Updated { .. }
            ));
            if src.session_stats().revisions > revisions {
                assert!(src.wait_for_session(Duration::from_secs(5)));
            }
            telemetry.push(t.clone());
        }
    }
    assert!(
        telemetry == expected.telemetry,
        "the replayed model differs from the live model"
    );
    assert_eq!(src.session().unwrap(), expected.session);
    assert_eq!(src.session_yaml().unwrap(), expected.yaml);
    assert_eq!(src.session().unwrap().drivers.len(), 2);
}

/// Plays from `to` and returns the first frame's tick and the session text
/// and revision then in force.
fn play_from(player: &mut Player, to: Duration) -> (Record, i32, String, i32) {
    player.seek(to).unwrap();
    let mut client = Client::new(player.memory());
    let record = player.next_record().unwrap().unwrap();
    let mut frame = Frame::default();
    assert!(matches!(
        client.poll(&mut frame).unwrap(),
        Update::NewFrame { .. }
    ));
    let (yaml, revision) = client.session_info().unwrap();
    (record, frame.tick, yaml, revision)
}

#[test]
fn jumps_to_a_time_with_the_session_in_force_there() {
    let tape = TempFile(temp_path("jump.reo-tape"));
    let expected = record_to(&tape.0);
    let mut player = Player::open(&tape.0).unwrap();

    // Block 3, whose session was revised two blocks earlier, mid-block.
    let (record, tick, yaml, revision) = play_from(&mut player, elapsed_of(200));
    assert_eq!(
        record,
        Record::Frame {
            elapsed_s: elapsed_of(200).as_secs_f64()
        }
    );
    assert_eq!((tick, yaml.as_str(), revision), (200, SESSION_2, 2));

    // Backwards, to before the revision: the first session is in force.
    let (record, tick, yaml, revision) = play_from(&mut player, elapsed_of(REVISION_2_AT - 5));
    assert_eq!((tick, yaml.as_str(), revision), (85, SESSION_1, 1));

    // From there on, playback gives exactly the records the tape holds.
    let from = expected.records.iter().position(|r| *r == record).unwrap();
    let mut rest = vec![record];
    while let Some(r) = player.next_record().unwrap() {
        rest.push(r);
    }
    assert_eq!(rest, expected.records[from..]);

    // Between ticks lands on the next one; inside the gap, on the tick after it.
    let between = elapsed_of(70) + Duration::from_millis(5);
    assert_eq!(play_from(&mut player, between).1, 71);
    assert_eq!(play_from(&mut player, elapsed_of(GAP.start)).1, GAP.end);

    // The very start, and then playback carries on in order.
    let (_, tick, yaml, _) = play_from(&mut player, Duration::ZERO);
    assert_eq!((tick, yaml.as_str()), (0, SESSION_1));
    assert_eq!(
        player.next_record().unwrap(),
        Some(Record::Frame {
            elapsed_s: elapsed_of(1).as_secs_f64()
        })
    );
}

#[test]
fn a_tape_without_its_index_plays_and_can_be_reindexed() {
    let tape = TempFile(temp_path("no-index.reo-tape"));
    let file = std::fs::File::create(&tape.0).unwrap();
    let mut writer = reo_tape::TapeWriter::new(file).unwrap();
    common::record_script(&mut writer);
    // The recorder crashed: no finish, so no index and no open block.
    drop(writer);

    let mut player = Player::open(&tape.0).unwrap();
    assert!(!player.has_index());
    assert!(matches!(player.seek(Duration::ZERO), Err(Error::NoIndex)));
    let mut frames = 0;
    while let Some(record) = player.next_record().unwrap() {
        if let Record::Frame { .. } = record {
            frames += 1;
        }
    }
    // Every closed block: the ticks before the last block (at 4 s) started.
    assert_eq!(frames, 240 - (GAP.end - GAP.start));

    let done = reo_tape::reindex(&tape.0).unwrap();
    assert_eq!(
        done,
        reo_tape::Reindexed {
            blocks: 4,
            discarded: 0
        }
    );
    let mut player = Player::open(&tape.0).unwrap();
    assert!(player.has_index());
    let (_, tick, yaml, _) = play_from(&mut player, elapsed_of(150));
    assert_eq!((tick, yaml.as_str()), (150, SESSION_2));
}

#[test]
fn reindexing_drops_a_block_cut_off_mid_write() {
    let tape = TempFile(temp_path("cut.reo-tape"));
    record_to(&tape.0);
    // Cut the file in the middle of its last (fifth) block: drop the index
    // and the block's last bytes.
    let mut bytes = std::fs::read(&tape.0).unwrap();
    bytes.truncate(index_start(&bytes) - 40);
    std::fs::write(&tape.0, &bytes).unwrap();

    // Playing the cut tape gives an error at the cut, not a panic.
    let mut player = Player::open(&tape.0).unwrap();
    let error = loop {
        match player.next_record() {
            Ok(Some(_)) => {}
            Ok(None) => panic!("a cut block played to a clean end"),
            Err(e) => break e,
        }
    };
    assert!(matches!(error, Error::Truncated), "{error:?}");

    // Converting recovers it into a new tape, without the cut block.
    let recovered = TempFile(temp_path("recovered.reo-tape"));
    let file = std::fs::File::create(&recovered.0).unwrap();
    let converted = reo_tape::convert(&tape.0, file).unwrap();
    assert!(converted.dropped_cut_block);
    drop(converted);
    let mut player = Player::open(&recovered.0).unwrap();
    assert!(player.has_index());
    let mut frames = 0;
    while let Some(record) = player.next_record().unwrap() {
        frames += i32::from(matches!(record, Record::Frame { .. }));
    }
    assert_eq!(frames, 240 - (GAP.end - GAP.start), "the four whole blocks");

    // Re-indexing repairs it in place.
    let done = reo_tape::reindex(&tape.0).unwrap();
    assert_eq!(done.blocks, 4);
    assert!(done.discarded > 0);
    let mut player = Player::open(&tape.0).unwrap();
    assert!(player.has_index());
    while player.next_record().unwrap().is_some() {}
}

/// Where the index chunk starts, from the trailer.
fn index_start(bytes: &[u8]) -> usize {
    let n = bytes.len();
    assert_eq!(&bytes[n - 8..], b"REOINDEX");
    u64::from_le_bytes(bytes[n - 16..n - 8].try_into().unwrap()) as usize
}

/// A new layout mid-block (the sim restarted with other variables): rows of
/// the new length replay, and a jump past it applies the new layout.
#[test]
fn a_layout_change_mid_block_replays_and_jumps() {
    use reo_irsdk::VarType;
    use reo_irsdk::testing::ImageBuilder;

    let small = || {
        ImageBuilder::new()
            .var("SessionTime", VarType::Double, 1)
            .var("Gear", VarType::Int, 1)
            .session_capacity(64)
            .build()
    };
    let mem = common::Shared::new(common::builder().build());
    let tape = TempFile(temp_path("layout-change.reo-tape"));
    let file = std::fs::File::create(&tape.0).unwrap();
    let mut writer = reo_tape::TapeWriter::new(file).unwrap();
    let mut recorder = reo_tape::Recorder::new(Client::new(mem.clone()));
    for tick in 0..150 {
        if tick == 30 {
            *mem.0.lock().unwrap() = small();
        }
        mem.edit(|img| {
            if tick < 30 {
                common::publish(img, tick);
            } else {
                let buf = (tick % 3) as usize;
                img.set(buf, "SessionTime", 0, f64::from(tick));
                img.set(buf, "Gear", 0, tick);
                img.set_tick(buf, tick);
            }
        });
        recorder.poll_at(&mut writer, elapsed_of(tick)).unwrap();
    }
    writer.finish().unwrap();

    let gear_after = |player: &mut Player, client: &mut Client<_>| {
        let mut frame = Frame::default();
        let mut gears = Vec::new();
        while let Some(record) = player.next_record().unwrap() {
            if let Record::Frame { .. } = record {
                client.poll(&mut frame).unwrap();
                if let Some(gear) = client.vars().handle::<i32>("Gear") {
                    gears.push((frame.tick, gear.get(&frame.row).unwrap()));
                }
            }
        }
        gears
    };
    let mut player = Player::open(&tape.0).unwrap();
    let mut client = Client::new(player.memory());
    let gears = gear_after(&mut player, &mut client);
    let small_rows: Vec<_> = gears.iter().filter(|(tick, _)| *tick >= 30).collect();
    assert_eq!(small_rows.len(), 120);
    assert!(small_rows.iter().all(|(tick, gear)| tick == gear));

    // Block 1 leads with the new layout; block 2 depends on it.
    let mut player = Player::open(&tape.0).unwrap();
    player.seek(elapsed_of(130)).unwrap();
    let mut client = Client::new(player.memory());
    let gears = gear_after(&mut player, &mut client);
    assert_eq!(gears.first(), Some(&(130, 130)));
    assert_eq!(client.vars().len(), 2);
}

#[test]
fn reindexing_a_finished_tape_changes_nothing() {
    let tape = TempFile(temp_path("reindex-finished.reo-tape"));
    let expected = record_to(&tape.0);
    let before = std::fs::read(&tape.0).unwrap();
    let done = reo_tape::reindex(&tape.0).unwrap();
    assert_eq!(
        done,
        reo_tape::Reindexed {
            blocks: 5,
            discarded: 0
        }
    );
    assert_eq!(std::fs::read(&tape.0).unwrap(), before);
    let mut player = Player::open(&tape.0).unwrap();
    let records: Vec<_> = std::iter::from_fn(|| player.next_record().unwrap()).collect();
    assert_eq!(records, expected.records);
}

#[test]
fn an_index_entry_outside_the_blocks_is_no_index() {
    let tape = TempFile(temp_path("bad-index.reo-tape"));
    let expected = record_to(&tape.0);
    let mut bytes = std::fs::read(&tape.0).unwrap();
    let at = index_start(&bytes);
    // The last of the five entries: chunk header, index header, 4 entries.
    let last = at + 8 + 8 + 4 * 24;
    bytes[last..last + 8].copy_from_slice(&(at as u64).to_le_bytes());
    std::fs::write(&tape.0, &bytes).unwrap();

    let mut player = Player::open(&tape.0).unwrap();
    assert!(!player.has_index());
    let records: Vec<_> = std::iter::from_fn(|| player.next_record().unwrap()).collect();
    assert_eq!(records, expected.records);
}
