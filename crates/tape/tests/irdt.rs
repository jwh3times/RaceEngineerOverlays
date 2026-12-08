//! Seam 1: irDashies' `.irdt` tapes play through the same player, and convert
//! to `.reo-tape` without losing anything. The tapes are synthetic, written
//! here byte by byte.

mod common;

use std::path::Path;

use common::{TempFile, temp_path};
use reo_irsdk::testing::ImageBuilder;
use reo_irsdk::{Client, Frame, Update, VarType};
use reo_tape::{Format, Player, Record};

const HEADER_SIZE: usize = 112;
const VAR_HEADER_SIZE: usize = 144;
const FILE_HEADER_SIZE: usize = 96;
const RECORD_HEADER_SIZE: usize = 40;

fn fnv1a(bytes: &[u8]) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for &b in bytes {
        h ^= u32::from(b);
        h = h.wrapping_mul(16_777_619);
    }
    h
}

/// Writes a tape whose session payload fills the whole session region, as
/// real recordings do.
fn write_tape(path: &Path) {
    let mut session = b"WeekendInfo:\n TrackName: x\n".to_vec();
    session.resize(64, 0);
    write_tape_with_session(path, &session);
}

/// One session revision, two rows (the second a gap later), then a
/// disconnect and the end record.
fn write_tape_with_session(path: &Path, session: &[u8]) {
    let img = ImageBuilder::new()
        .var("SessionTime", VarType::Double, 1)
        .var("Gear", VarType::Int, 1)
        .session_capacity(64)
        .build();
    let mut sdk = img.bytes[..HEADER_SIZE].to_vec();
    let var_header_offset = i32::from_le_bytes(sdk[28..32].try_into().unwrap()) as usize;
    let vars = img.bytes[var_header_offset..][..2 * VAR_HEADER_SIZE].to_vec();
    // Match iRacing's layout: a 64-byte session region directly followed by the
    // variable headers (bytes 176..464), then the rows.
    sdk[16..20].copy_from_slice(&64i32.to_le_bytes());
    sdk[20..24].copy_from_slice(&(HEADER_SIZE as i32).to_le_bytes());
    sdk[28..32].copy_from_slice(&((HEADER_SIZE + 64) as i32).to_le_bytes());
    let first_buf = i32::from_le_bytes(sdk[52..56].try_into().unwrap()) as usize;
    assert_eq!(HEADER_SIZE + 64 + vars.len(), first_buf);
    let row_len = i32::from_le_bytes(sdk[36..40].try_into().unwrap()) as usize;

    let mut file = Vec::new();
    file.extend_from_slice(b"IRDTRCE\0");
    for v in [
        1u32,
        0x0102_0304,
        FILE_HEADER_SIZE as u32,
        HEADER_SIZE as u32,
        VAR_HEADER_SIZE as u32,
        2,
    ] {
        file.extend_from_slice(&v.to_le_bytes());
    }
    file.extend_from_slice(&(img.bytes.len() as u64).to_le_bytes());
    file.extend_from_slice(&1000u64.to_le_bytes());
    file.extend_from_slice(&5u64.to_le_bytes());
    file.extend_from_slice(&fnv1a(&vars).to_le_bytes());
    file.resize(FILE_HEADER_SIZE, 0);
    file.extend_from_slice(&sdk);
    file.extend_from_slice(&vars);

    let row = |time: f64, gear: i32| {
        let mut row = vec![0u8; row_len];
        row[0..8].copy_from_slice(&time.to_le_bytes());
        row[8..12].copy_from_slice(&gear.to_le_bytes());
        row
    };
    let (first, second) = (row(12.5, 3), row(12.55, 4));
    let records: [(u32, u64, i32, i32, &[u8]); 6] = [
        (2, 400, 0, 1, session),
        (1, 500, 77, 0, &first),
        (3, 550, 80, 0, &[]),
        (1, 550, 80, 1, &second),
        (4, 600, 80, 0, &[]),
        (5, 600, 80, 0, &[]),
    ];
    for (kind, elapsed, tick, value, payload) in records {
        let mut rh = [0u8; RECORD_HEADER_SIZE];
        rh[0..4].copy_from_slice(&kind.to_le_bytes());
        rh[4..8].copy_from_slice(&(RECORD_HEADER_SIZE as u32).to_le_bytes());
        rh[8..12].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        rh[16..24].copy_from_slice(&elapsed.to_le_bytes());
        rh[24..28].copy_from_slice(&tick.to_le_bytes());
        rh[28..32].copy_from_slice(&value.to_le_bytes());
        rh[32..36].copy_from_slice(&fnv1a(payload).to_le_bytes());
        file.extend_from_slice(&rh);
        file.extend_from_slice(payload);
    }
    std::fs::write(path, &file).unwrap();
}

/// What a player yields, and what a client reads after each frame: the tick,
/// `SessionTime`, `Gear` and, on a revision, the session text, revision and
/// region length.
type Seen = (Vec<Record>, Vec<(i32, f64, i32)>, Vec<(String, i32, i32)>);

fn play(path: &Path) -> Seen {
    let mut player = Player::open(path).unwrap();
    let mut client = Client::new(player.memory());
    let mut frame = Frame::default();
    let (mut records, mut frames, mut sessions) = (Vec::new(), Vec::new(), Vec::new());
    while let Some(record) = player.next_record().unwrap() {
        records.push(record);
        if let Record::Frame { .. } = record {
            let Update::NewFrame {
                session_changed, ..
            } = client.poll(&mut frame).unwrap()
            else {
                panic!("no frame");
            };
            let vars = client.vars().clone();
            frames.push((
                frame.tick,
                vars.handle::<f64>("SessionTime")
                    .unwrap()
                    .get(&frame.row)
                    .unwrap(),
                vars.handle::<i32>("Gear").unwrap().get(&frame.row).unwrap(),
            ));
            if session_changed {
                let (yaml, revision) = client.session_info().unwrap();
                sessions.push((yaml, revision, client.header().session_info_len));
            }
        }
    }
    assert_eq!(client.poll(&mut frame).unwrap(), Update::Disconnected);
    (records, frames, sessions)
}

#[test]
fn plays_an_irdt_tape_with_its_gaps_and_disconnect() {
    let tape = TempFile(temp_path("plays.irdt"));
    write_tape(&tape.0);
    assert_eq!(Player::open(&tape.0).unwrap().format(), Format::Irdt);
    let (records, frames, sessions) = play(&tape.0);
    assert_eq!(
        records,
        [
            Record::SessionInfo,
            Record::Frame { elapsed_s: 0.5 },
            Record::Gap,
            Record::Frame { elapsed_s: 0.55 },
            Record::Disconnect,
        ]
    );
    assert_eq!(frames, [(77, 12.5, 3), (80, 12.55, 4)]);
    assert_eq!(
        sessions,
        [("WeekendInfo:\n TrackName: x\n".to_owned(), 1, 64)]
    );
}

/// iRacing reports the whole reserved session region in `sessionInfoLen`, with
/// the text NUL-terminated inside it. Replay must keep that, or `reo check`
/// measures a smaller copy than the live sim causes.
#[test]
fn replay_keeps_the_recorded_session_region_length() {
    let tape = TempFile(temp_path("region.irdt"));
    write_tape_with_session(&tape.0, b"WeekendInfo:\n TrackName: y\n");
    let (_, _, sessions) = play(&tape.0);
    assert_eq!(
        sessions,
        [("WeekendInfo:\n TrackName: y\n".to_owned(), 1, 64)],
        "the recorded region"
    );
}

#[test]
fn an_irdt_tape_cannot_jump() {
    let tape = TempFile(temp_path("jump.irdt"));
    write_tape(&tape.0);
    let mut player = Player::open(&tape.0).unwrap();
    assert!(!player.has_index());
    assert!(matches!(
        player.seek(std::time::Duration::ZERO),
        Err(reo_tape::Error::CannotJump)
    ));
}

#[test]
fn a_converted_irdt_tape_replays_the_same_records() {
    for session in [&b"WeekendInfo:\n TrackName: y\n"[..], &[b'x'; 64][..]] {
        let irdt = TempFile(temp_path("convert.irdt"));
        write_tape_with_session(&irdt.0, session);
        let converted = TempFile(temp_path("converted.reo-tape"));
        let file = std::fs::File::create(&converted.0).unwrap();
        reo_tape::convert(&irdt.0, file).unwrap();

        let player = Player::open(&converted.0).unwrap();
        assert_eq!(player.format(), Format::Reo);
        assert!(player.has_index());
        assert_eq!(play(&converted.0), play(&irdt.0));
    }
}

#[test]
fn a_converted_reo_tape_is_the_same_tape_with_an_index() {
    let original = TempFile(temp_path("reconvert.reo-tape"));
    let file = std::fs::File::create(&original.0).unwrap();
    let mut writer = reo_tape::TapeWriter::new(file).unwrap();
    let expected = common::record_script(&mut writer);
    drop(writer);
    assert!(!Player::open(&original.0).unwrap().has_index());

    let converted = TempFile(temp_path("reconverted.reo-tape"));
    let file = std::fs::File::create(&converted.0).unwrap();
    reo_tape::convert(&original.0, file).unwrap();
    let mut player = Player::open(&converted.0).unwrap();
    assert!(player.has_index());
    let records: Vec<_> = std::iter::from_fn(|| player.next_record().unwrap()).collect();
    assert_eq!(records, expected.records[..records.len()]);
    assert!(records.len() > 200);
}
