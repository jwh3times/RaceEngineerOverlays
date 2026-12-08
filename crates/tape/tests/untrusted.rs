//! Seam 1: versions, and tapes as untrusted input. A tape from someone else
//! may be corrupt, truncated or hostile; opening it must be as safe as
//! reading the sim.

mod common;

use common::{TempFile, record_to, temp_path};
use reo_tape::{Error, Player, Record};

/// Plays a whole tape, returning its records or the first error.
fn play(path: &std::path::Path) -> Result<Vec<Record>, Error> {
    let mut player = Player::open(path)?;
    let mut records = Vec::new();
    while let Some(r) = player.next_record()? {
        records.push(r);
    }
    Ok(records)
}

/// A finished tape's bytes, and what it plays.
fn recorded(name: &str) -> (Vec<u8>, Vec<Record>) {
    let tape = TempFile(temp_path(name));
    let expected = record_to(&tape.0);
    (std::fs::read(&tape.0).unwrap(), expected.records)
}

#[test]
fn an_unknown_major_version_is_refused_with_the_re_record_message() {
    let (mut bytes, _) = recorded("major.reo-tape");
    bytes[8..10].copy_from_slice(&2u16.to_le_bytes());
    let tape = TempFile(temp_path("major-2.reo-tape"));
    std::fs::write(&tape.0, &bytes).unwrap();

    let error = Player::open(&tape.0).err().expect("refused");
    assert!(
        matches!(error, Error::UnsupportedVersion { found: 2 }),
        "{error:?}"
    );
    assert!(error.to_string().contains("re-record"), "{error}");
}

#[test]
fn a_higher_minor_version_plays() {
    let (mut bytes, expected) = recorded("minor.reo-tape");
    bytes[10..12].copy_from_slice(&9u16.to_le_bytes());
    let tape = TempFile(temp_path("minor-9.reo-tape"));
    std::fs::write(&tape.0, &bytes).unwrap();
    assert_eq!(play(&tape.0).unwrap(), expected);
}

#[test]
fn a_longer_header_and_an_unknown_chunk_from_a_newer_minor_version_are_skipped() {
    let (bytes, expected) = recorded("chunk.reo-tape");
    // Drop the index (its offsets would move), lengthen the header by 16
    // bytes, and put a chunk of an unknown kind before the first block.
    let header_len = u16::from_le_bytes([bytes[12], bytes[13]]) as usize;
    let index_at = {
        let n = bytes.len();
        u64::from_le_bytes(bytes[n - 16..n - 8].try_into().unwrap()) as usize
    };
    let mut newer = bytes[..header_len].to_vec();
    newer[12..14].copy_from_slice(&((header_len + 16) as u16).to_le_bytes());
    newer.extend_from_slice(&[0xAB; 16]);
    newer.extend_from_slice(&77u32.to_le_bytes());
    newer.extend_from_slice(&5u32.to_le_bytes());
    newer.extend_from_slice(b"later");
    newer.extend_from_slice(&bytes[header_len..index_at]);

    let tape = TempFile(temp_path("chunk-newer.reo-tape"));
    std::fs::write(&tape.0, &newer).unwrap();
    assert_eq!(play(&tape.0).unwrap(), expected);
}

#[test]
fn a_file_that_is_neither_format_is_not_a_tape() {
    let tape = TempFile(temp_path("not-a-tape.reo-tape"));
    for bytes in [&b""[..], b"REO", b"PK\x03\x04 a zip file, say"] {
        std::fs::write(&tape.0, bytes).unwrap();
        let error = Player::open(&tape.0).err().expect("refused");
        assert!(matches!(error, Error::NotATape), "{bytes:?}: {error:?}");
    }
}

#[test]
fn a_truncated_tape_gives_an_error_not_a_panic() {
    let (bytes, expected) = recorded("truncate.reo-tape");
    let tape = TempFile(temp_path("truncated.reo-tape"));
    let mut errors = 0;
    for len in (0..bytes.len()).step_by(37) {
        std::fs::write(&tape.0, &bytes[..len]).unwrap();
        match play(&tape.0) {
            Err(_) => errors += 1,
            // Cut exactly between blocks: what is there plays.
            Ok(records) => assert!(records.len() <= expected.len()),
        }
    }
    assert!(errors > 0);
}

#[test]
fn a_corrupt_tape_gives_an_error_not_a_panic() {
    let (bytes, expected) = recorded("corrupt.reo-tape");
    let tape = TempFile(temp_path("corrupted.reo-tape"));
    let mut errors = 0;
    for at in (0..bytes.len()).step_by(31) {
        for flip in [0x01u8, 0xFF] {
            let mut bad = bytes.clone();
            bad[at] ^= flip;
            std::fs::write(&tape.0, &bad).unwrap();
            match play(&tape.0) {
                Err(_) => errors += 1,
                Ok(records) => assert!(records.len() <= 2 * expected.len()),
            }
            // Jumping reads the index, which may be the corrupt part.
            if let Ok(mut player) = Player::open(&tape.0) {
                for secs in [0.0, 1.5, 3.9, 100.0] {
                    if player
                        .seek(std::time::Duration::from_secs_f64(secs))
                        .is_ok()
                    {
                        while let Ok(Some(_)) = player.next_record() {}
                    }
                }
            }
        }
    }
    assert!(errors > 0);
}
