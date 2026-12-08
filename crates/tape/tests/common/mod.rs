//! A scripted synthetic sim, recorded to a tape while a direct reader watches
//! the same image, so playback can be compared with what the live reader saw.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reo_iracing::{Connection, IRacingSource};
use reo_irsdk::testing::{Image, ImageBuilder};
use reo_irsdk::{Client, Frame, SharedMemory, Update, VarType};
use reo_model::{Poll, SessionInfo, Telemetry, TelemetrySource};
use reo_tape::{Record, Recorder, TapeWriter};

pub const SESSION_1: &str = "\
WeekendInfo:
 TrackDisplayName: Circuit de Spa-Francorchamps
SessionInfo:
 Sessions:
 - SessionNum: 0
   SessionType: Practice
   SessionName: PRACTICE
DriverInfo:
 DriverCarIdx: 1
 Drivers:
 - CarIdx: 1
   UserName: Jürgen Müller
   CarNumber: \"7\"
";

pub const SESSION_2: &str = "\
WeekendInfo:
 TrackDisplayName: Circuit de Spa-Francorchamps
SessionInfo:
 Sessions:
 - SessionNum: 0
   SessionType: Practice
   SessionName: PRACTICE
 - SessionNum: 1
   SessionType: Race
   SessionName: RACE
DriverInfo:
 DriverCarIdx: 1
 Drivers:
 - CarIdx: 1
   UserName: Jürgen Müller
   CarNumber: \"7\"
 - CarIdx: 2
   UserName: Ana Silva
   CarNumber: \"12\"
";

/// The session region the image reserves; replay must report it.
pub const SESSION_CAPACITY: usize = 4096;

/// Ticks the script publishes, at 60 Hz: a little over four seconds, so the
/// tape spans several one-second blocks.
pub const TICKS: i32 = 260;
/// The second session revision lands mid-block.
pub const REVISION_2_AT: i32 = 90;
/// Ticks 130..133 are never published, so the recorder records a gap.
pub const GAP: std::ops::Range<i32> = 130..133;

pub fn builder() -> ImageBuilder {
    ImageBuilder::new()
        .var("SessionTime", VarType::Double, 1)
        .var("SessionNum", VarType::Int, 1)
        .var("PlayerCarIdx", VarType::Int, 1)
        .var("Speed", VarType::Float, 1)
        .var("RPM", VarType::Float, 1)
        .var("Gear", VarType::Int, 1)
        .var("Throttle", VarType::Float, 1)
        .var("Lap", VarType::Int, 1)
        .var("LapDistPct", VarType::Float, 1)
        .var("CarIdxLapDistPct", VarType::Float, 4)
        .var("CarIdxTrackSurface", VarType::Int, 4)
        .session_capacity(SESSION_CAPACITY)
}

/// Thread-safe image the script edits while readers poll it.
#[derive(Clone)]
pub struct Shared(pub Arc<Mutex<Image>>);

impl Shared {
    pub fn new(img: Image) -> Self {
        Self(Arc::new(Mutex::new(img)))
    }
    pub fn edit(&self, f: impl FnOnce(&mut Image)) {
        f(&mut self.0.lock().unwrap());
    }
}

impl SharedMemory for Shared {
    fn len(&self) -> usize {
        self.0.lock().unwrap().bytes.len()
    }
    fn read_into(&self, offset: usize, dst: &mut [u8]) -> bool {
        self.0.lock().unwrap().bytes.read_into(offset, dst)
    }
}

pub fn source<M: SharedMemory + Clone + Send + 'static>(mem: M) -> IRacingSource<M> {
    IRacingSource::with_opener(move || {
        Some(Connection {
            client: Client::new(mem.clone()),
            waiter: None,
        })
    })
}

/// Publishes tick `tick` into the image's rotating buffers.
pub fn publish(img: &mut Image, tick: i32) {
    let buf = (tick % 3) as usize;
    let t = tick as f32;
    img.set(buf, "SessionTime", 0, 100.0 + f64::from(tick) / 60.0);
    img.set(buf, "SessionNum", 0, i32::from(tick >= REVISION_2_AT));
    img.set(buf, "PlayerCarIdx", 0, 1i32);
    img.set(buf, "Speed", 0, 40.0 + (t * 0.1).sin() * 5.0);
    img.set(buf, "RPM", 0, 6000.0 + t * 3.0);
    img.set(buf, "Gear", 0, 3 + tick / 100);
    img.set(buf, "Throttle", 0, (t * 0.05).cos().abs());
    img.set(buf, "Lap", 0, 2 + tick / 120);
    img.set(buf, "LapDistPct", 0, (t / 120.0).fract());
    for car in 0..4 {
        img.set(
            buf,
            "CarIdxLapDistPct",
            car,
            ((t + car as f32 * 10.0) / 120.0).fract(),
        );
        img.set(
            buf,
            "CarIdxTrackSurface",
            car,
            if car == 0 { -1i32 } else { 3 },
        );
    }
    img.set_tick(buf, tick);
}

/// What the direct reader saw at each published tick.
pub struct Expected {
    /// The records a player should yield, in order.
    pub records: Vec<Record>,
    /// Every recorded row with its tick, as a direct client copied it.
    pub rows: Vec<(i32, Vec<u8>)>,
    /// The model the adapter built from each row.
    pub telemetry: Vec<Telemetry>,
    /// The parsed session after the whole script.
    pub session: Arc<SessionInfo>,
    pub yaml: String,
}

pub fn elapsed_of(tick: i32) -> Duration {
    Duration::from_secs_f64(f64::from(tick) / 60.0)
}

/// Runs the script, recording it with `writer`, and returns what a direct
/// reader saw. The writer is returned unfinished.
pub fn record_script<W: std::io::Write>(writer: &mut TapeWriter<W>) -> Expected {
    let mem = Shared::new(builder().build());
    let mut recorder = Recorder::new(Client::new(mem.clone()));
    let mut direct = Client::new(mem.clone());
    let mut adapter = source(mem.clone());
    let mut frame = Frame::default();
    let mut t = Telemetry::default();
    let mut expected = Expected {
        records: Vec::new(),
        rows: Vec::new(),
        telemetry: Vec::new(),
        session: Arc::default(),
        yaml: String::new(),
    };

    for tick in 0..TICKS {
        if GAP.contains(&tick) {
            continue;
        }
        mem.edit(|img| {
            if tick == 0 {
                img.set_session_info(SESSION_1, 1);
            }
            if tick == REVISION_2_AT {
                img.set_session_info(SESSION_2, 2);
            }
            publish(img, tick);
        });
        let elapsed = elapsed_of(tick);
        assert_eq!(
            recorder.poll_at(writer, elapsed).unwrap(),
            reo_tape::Step::Recorded
        );

        let Update::NewFrame {
            session_changed, ..
        } = direct.poll(&mut frame).unwrap()
        else {
            panic!("tick {tick} not published");
        };
        if session_changed {
            direct.session_info().unwrap();
            expected.records.push(Record::SessionInfo);
        }
        if tick == GAP.end {
            expected.records.push(Record::Gap);
        }
        expected.records.push(Record::Frame {
            elapsed_s: elapsed.as_secs_f64(),
        });
        expected.rows.push((frame.tick, frame.row.clone()));

        assert!(matches!(
            adapter.poll(Duration::ZERO, &mut t),
            Poll::Updated { .. }
        ));
        expected.telemetry.push(t.clone());
        if session_changed {
            assert!(adapter.wait_for_session(Duration::from_secs(5)));
        }
    }

    // The sim exits.
    mem.edit(|img| img.set_connected(false));
    assert_eq!(
        recorder
            .poll_at(writer, elapsed_of(TICKS) + Duration::from_millis(5))
            .unwrap(),
        reo_tape::Step::Disconnected
    );
    expected.records.push(Record::Disconnect);
    assert_eq!(
        recorder.poll_at(writer, elapsed_of(TICKS + 1)).unwrap(),
        reo_tape::Step::Disconnected,
        "a disconnect is recorded once"
    );

    expected.session = adapter.session().unwrap();
    expected.yaml = adapter.session_yaml().unwrap().to_owned();
    expected
}

/// A path in the temp folder, unique to this test process and `name`.
pub fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("reo-tape-test-{}-{name}", std::process::id()))
}

/// Records the script to a finished tape at `path`.
pub fn record_to(path: &Path) -> Expected {
    let file = std::fs::File::create(path).unwrap();
    let mut writer = TapeWriter::new(std::io::BufWriter::new(file)).unwrap();
    let expected = record_script(&mut writer);
    writer.finish().unwrap();
    expected
}

/// Removes a temp file when dropped, so a failed assertion doesn't leave it.
pub struct TempFile(pub PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}
