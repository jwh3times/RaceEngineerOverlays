//! `reo record`: records a live iRacing run to a `.reo-tape`, or converts a
//! tape to one. The format lives in `reo-tape`; this is only the command.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use reo_model::{Poll, SessionInfo, Telemetry, TelemetrySource};
use reo_tape::{Player, Record};

/// Printed on every run, and in `reo record --help`.
pub const PRIVACY_NOTICE: &str = "\
Tapes hold other drivers' names and iRacing customer IDs, your own customer ID, \
the session's IDs (enough to look the race up on iRacing) and your car setup. \
Keep them to yourself: don't post them or attach them to issues.";

/// Where tapes go when `--out` isn't given, relative to the current folder.
const DEFAULT_DIR: &str = "tapes";

pub fn run(tape: Option<&Path>, out: Option<&Path>) -> Result<()> {
    eprintln!("{PRIVACY_NOTICE}\n");
    match tape {
        Some(input) => convert(input, out),
        None => live(out),
    }
}

/// The local time now, for the default name.
fn local_now() -> jiff::civil::DateTime {
    jiff::ZonedDateTime::now().datetime()
}

/// Creates the output file: `out`, which must not exist, or a new default
/// name in `tapes/`.
fn create(
    out: Option<&Path>,
    session: Option<&SessionInfo>,
    current: Option<u16>,
    started: jiff::civil::DateTime,
) -> Result<(File, PathBuf)> {
    let (file, path) = match out {
        Some(path) => {
            let file = File::create_new(path).with_context(|| {
                format!("creating {} (reo never overwrites a tape)", path.display())
            })?;
            (file, path.to_owned())
        }
        None => {
            let stem = reo_tape::default_tape_stem(session, current, started);
            reo_tape::create_new_tape(Path::new(DEFAULT_DIR), &stem)
                .with_context(|| format!("creating a tape in {DEFAULT_DIR}/"))?
        }
    };
    let path = std::path::absolute(&path).unwrap_or(path);
    Ok((file, path))
}

/// The session description and the current session of a tape, read through
/// the adapter from its start, for the default name.
fn describe(input: &Path) -> Result<(Option<SessionInfo>, Option<u16>)> {
    let mut player = Player::open(input).with_context(|| format!("opening {}", input.display()))?;
    let mut src = crate::tape_source(player.memory());
    let mut t = Telemetry::default();
    while let Some(record) = player.next_record()? {
        if let Record::Frame { .. } = record
            && let Poll::Updated { .. } = src.poll(Duration::ZERO, &mut t)
        {
            src.wait_for_session(Duration::from_secs(5));
            if let Some(info) = src.session() {
                return Ok((Some((*info).clone()), t.session.session_num));
            }
        }
    }
    Ok((None, t.session.session_num))
}

fn convert(input: &Path, out: Option<&Path>) -> Result<()> {
    let started = local_now();
    let (session, current) = if out.is_none() {
        describe(input)?
    } else {
        (None, None)
    };
    let (file, path) = create(out, session.as_ref(), current, started)?;
    eprintln!("converting {} to {}", input.display(), path.display());
    let converted = match reo_tape::convert(input, BufWriter::new(file)) {
        Ok(converted) => converted,
        Err(e) => {
            std::fs::remove_file(&path).ok();
            return Err(e).with_context(|| format!("converting {}", input.display()));
        }
    };
    if converted.dropped_cut_block {
        eprintln!("the input ended in a block cut off mid-write; the tape stops before it");
    }
    let size_in = std::fs::metadata(input)?.len();
    let size_out = std::fs::metadata(&path)?.len();
    eprintln!(
        "wrote {} ({:.1} MB from {:.1} MB)",
        path.display(),
        size_out as f64 / 1e6,
        size_in as f64 / 1e6
    );
    Ok(())
}

#[cfg(not(windows))]
fn live(_: Option<&Path>) -> Result<()> {
    anyhow::bail!("live recording needs Windows; pass --tape <tape> to convert one")
}

#[cfg(windows)]
fn live(out: Option<&Path>) -> Result<()> {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use reo_iracing::IRacingSource;
    use reo_irsdk::{Client, DataValidEvent, IRACING_EVENT_NAME, IRACING_MAPPING_NAME, MappedFile};
    use reo_tape::{Recorder, Step, TapeWriter};

    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst))
        .context("installing the Ctrl+C handler")?;
    let stopped = || stop.load(Ordering::SeqCst);

    // Wait for the sim, and read the session through the adapter for the name.
    eprintln!("waiting for iRacing (Ctrl+C to stop)...");
    let (session, current) = {
        let mut src = IRacingSource::live();
        let mut t = Telemetry::default();
        let mut connected_at = None;
        loop {
            if stopped() {
                return Ok(());
            }
            if let Poll::Updated { .. } = src.poll(Duration::from_millis(200), &mut t) {
                let since = *connected_at.get_or_insert_with(Instant::now);
                src.wait_for_session(Duration::from_millis(100));
                if let Some(info) = src.session() {
                    break (Some((*info).clone()), t.session.session_num);
                }
                if since.elapsed() > Duration::from_secs(5) {
                    break (None, t.session.session_num);
                }
            }
        }
    };
    let started = local_now();

    let (file, path) = create(out, session.as_ref(), current, started)?;
    let mem = MappedFile::open(IRACING_MAPPING_NAME).context("opening iRacing's shared memory")?;
    let event = DataValidEvent::open(IRACING_EVENT_NAME).ok();
    let mut recorder = Recorder::new(Client::new(mem));
    let mut writer = TapeWriter::new(BufWriter::with_capacity(1 << 20, file))?;
    eprintln!("recording to {}", path.display());

    let begun = Instant::now();
    let mut rows = 0u64;
    let result = loop {
        if stopped() {
            break Ok("stopped");
        }
        match recorder.poll(&mut writer) {
            Ok(Step::Recorded) => rows += 1,
            Ok(Step::Unchanged) => match &event {
                Some(ev) => {
                    ev.wait(Duration::from_millis(100));
                }
                None => std::thread::sleep(Duration::from_millis(1)),
            },
            Ok(Step::Disconnected) if rows > 0 => break Ok("the sim exited"),
            Ok(Step::Disconnected) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => break Err(e),
        }
    };
    let finished = writer.finish();
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    eprintln!(
        "{}: wrote {} ({rows} rows, {:.0} s, {:.1} MB)",
        result.as_ref().map_or("failed", |why| why),
        path.display(),
        begun.elapsed().as_secs_f64(),
        size as f64 / 1e6
    );
    finished.context("finishing the tape")?;
    result.context("recording")?;
    Ok(())
}
