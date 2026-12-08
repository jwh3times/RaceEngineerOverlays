//! The default tape name: `<yyyy-mm-dd-hhmm>-<track>-<session type>.reo-tape`.
//!
//! The track name and the session come from session-info text, which
//! SECURITY.md treats as untrusted, so both are reduced to `a-z`, `0-9` and
//! single dashes before they go into a path.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use jiff::civil::DateTime;
use reo_model::{SessionInfo, SessionKind};

/// The extension of reo's own tapes.
pub const EXTENSION: &str = "reo-tape";

/// Longest a track or session part of a name may be.
const MAX_PART: usize = 40;

/// Attempts at a free numeric suffix before giving up.
const MAX_SUFFIX: u32 = 10_000;

/// The file stem of a tape that started at `started` (local time), in the
/// session `current` of `info`. `None` for either gives `unknown` and `other`.
pub fn default_tape_stem(
    info: Option<&SessionInfo>,
    current: Option<u16>,
    started: DateTime,
) -> String {
    let track = safe_part(info.map_or("", |i| i.track.name.as_str()));
    let kind = info
        .and_then(|i| i.sessions.iter().find(|s| Some(s.num) == current))
        .map_or(SessionKind::Other, |s| s.kind);
    format!(
        "{:04}-{:02}-{:02}-{:02}{:02}-{track}-{}",
        started.year(),
        started.month(),
        started.day(),
        started.hour(),
        started.minute(),
        kind_word(kind),
    )
}

/// Creates `<dir>/<stem>.reo-tape`, or `<stem>-2.reo-tape` and so on when that
/// exists, creating `dir` if it is missing. An existing file is never opened
/// or overwritten. Returns the new file and its path.
pub fn create_new_tape(dir: &Path, stem: &str) -> io::Result<(File, PathBuf)> {
    std::fs::create_dir_all(dir)?;
    for n in 1..=MAX_SUFFIX {
        let name = if n == 1 {
            format!("{stem}.{EXTENSION}")
        } else {
            format!("{stem}-{n}.{EXTENSION}")
        };
        let path = dir.join(name);
        match File::create_new(&path) {
            Ok(file) => return Ok((file, path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("every name for {stem} is taken"),
    ))
}

fn kind_word(kind: SessionKind) -> &'static str {
    match kind {
        SessionKind::Practice => "practice",
        SessionKind::Qualifying => "qualifying",
        SessionKind::Warmup => "warmup",
        SessionKind::Race => "race",
        SessionKind::Other => "other",
    }
}

/// Lowercase `a-z0-9` words joined by single dashes, at most [`MAX_PART`]
/// characters, or `unknown` when nothing is left.
fn safe_part(text: &str) -> String {
    let mut out = String::new();
    for word in text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if !out.is_empty() {
            out.push('-');
        }
        out.extend(word.chars().map(|c| c.to_ascii_lowercase()));
        if out.len() >= MAX_PART {
            break;
        }
    }
    out.truncate(MAX_PART);
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "unknown".to_owned()
    } else {
        out.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use reo_model::{SessionDefinition, TrackInfo};

    fn info(track: &str) -> SessionInfo {
        SessionInfo {
            track: TrackInfo {
                name: track.to_owned(),
                ..TrackInfo::default()
            },
            sessions: vec![
                SessionDefinition {
                    num: 0,
                    kind: SessionKind::Practice,
                    ..SessionDefinition::default()
                },
                SessionDefinition {
                    num: 1,
                    kind: SessionKind::Qualifying,
                    ..SessionDefinition::default()
                },
                SessionDefinition {
                    num: 2,
                    kind: SessionKind::Race,
                    ..SessionDefinition::default()
                },
            ],
            ..SessionInfo::default()
        }
    }

    fn stem(track: &str, current: Option<u16>) -> String {
        default_tape_stem(
            Some(&info(track)),
            current,
            date(2026, 12, 7).at(9, 5, 0, 0),
        )
    }

    #[test]
    fn names_the_start_time_track_and_session() {
        assert_eq!(
            stem("Circuit de Spa-Francorchamps", Some(2)),
            "2026-12-07-0905-circuit-de-spa-francorchamps-race"
        );
        assert_eq!(stem("Spa", Some(0)), "2026-12-07-0905-spa-practice");
        assert_eq!(stem("Spa", Some(1)), "2026-12-07-0905-spa-qualifying");
    }

    #[test]
    fn an_unknown_session_is_other_and_no_description_is_unknown() {
        assert_eq!(stem("Spa", Some(7)), "2026-12-07-0905-spa-other");
        assert_eq!(stem("Spa", None), "2026-12-07-0905-spa-other");
        assert_eq!(
            default_tape_stem(None, Some(0), date(2026, 1, 2).at(23, 59, 0, 0)),
            "2026-01-02-2359-unknown-other"
        );
    }

    #[test]
    fn hostile_track_names_become_safe() {
        for (track, want) in [
            ("../../Windows/System32", "windows-system32"),
            ("..", "unknown"),
            ("C:\\tapes\\x", "c-tapes-x"),
            ("  Lime   Rock!! Park  ", "lime-rock-park"),
            ("Nürburgring Nordschleife", "n-rburgring-nordschleife"),
            ("鈴鹿サーキット", "unknown"),
            ("", "unknown"),
            ("a--b__c", "a-b-c"),
            ("CON", "con"),
        ] {
            assert_eq!(
                stem(track, Some(2)),
                format!("2026-12-07-0905-{want}-race"),
                "{track:?}"
            );
        }
    }

    #[test]
    fn overlong_track_names_are_capped() {
        let long = "word ".repeat(30);
        let s = stem(&long, Some(2));
        let track = s
            .strip_prefix("2026-12-07-0905-")
            .and_then(|t| t.strip_suffix("-race"))
            .unwrap();
        assert!(track.len() <= 40, "{track}");
        assert!(!track.ends_with('-') && !track.is_empty(), "{track}");
        assert!(
            track
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        );
    }

    #[test]
    fn an_existing_tape_is_never_overwritten() {
        let dir = std::env::temp_dir().join(format!("reo-tape-name-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let nested = dir.join("tapes");
        let (_, first) = create_new_tape(&nested, "x").unwrap();
        std::fs::write(&first, b"keep").unwrap();
        let (_, second) = create_new_tape(&nested, "x").unwrap();
        let (_, third) = create_new_tape(&nested, "x").unwrap();
        assert_eq!(first, nested.join("x.reo-tape"));
        assert_eq!(second, nested.join("x-2.reo-tape"));
        assert_eq!(third, nested.join("x-3.reo-tape"));
        assert_eq!(std::fs::read(&first).unwrap(), b"keep");
        std::fs::remove_dir_all(&dir).ok();
    }
}
