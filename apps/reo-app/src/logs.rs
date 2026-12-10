//! reo's log, in `%LOCALAPPDATA%\reo\logs\`: everything written to stderr,
//! by reo-app and by every crate it runs, each line stamped with the local
//! time. The last run's log is kept beside it.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::mem::ManuallyDrop;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Console::{
    CONSOLE_MODE, GetConsoleMode, GetStdHandle, STD_ERROR_HANDLE, SetStdHandle, WriteConsoleW,
};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// The log file, and the last run's.
pub const FILE: &str = "reo-app.log";
pub const PREVIOUS: &str = "reo-app.1.log";

/// Starts a new log in `folder`: the last run's log becomes the previous
/// one, replacing the one before it.
pub fn open(folder: &Path) -> io::Result<File> {
    let log = folder.join(FILE);
    match std::fs::rename(&log, folder.join(PREVIOUS)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    File::create(log)
}

/// The log folder, `%LOCALAPPDATA%\reo\logs\`, created if missing.
pub fn folder() -> anyhow::Result<PathBuf> {
    use anyhow::Context;
    let local = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    let folder = PathBuf::from(local).join("reo").join("logs");
    std::fs::create_dir_all(&folder).with_context(|| format!("creating {}", folder.display()))?;
    Ok(folder)
}

/// Copies each line from `from` to `to`, and to `mirror` if there is one,
/// stamped by `stamp`, until `from` ends. A last line with no line end is
/// given one.
pub fn pump(
    mut from: impl BufRead,
    to: &mut impl Write,
    mut mirror: Option<&mut dyn Write>,
    mut stamp: impl FnMut() -> String,
) -> io::Result<()> {
    let mut line = Vec::new();
    let mut out = Vec::new();
    loop {
        line.clear();
        if from.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        out.clear();
        out.extend_from_slice(stamp().as_bytes());
        out.extend_from_slice(&line);
        if !out.ends_with(b"\n") {
            out.push(b'\n');
        }
        to.write_all(&out)?;
        to.flush()?;
        if let Some(m) = mirror.as_mut() {
            // The console may have gone; the log still gets the line.
            let _ = m.write_all(&out);
        }
    }
}

/// The local time, as each log line starts.
fn stamp() -> String {
    // SAFETY: reads the local time into a returned structure.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} ",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

/// The stderr reo-app started with, which the log's lines go on to. Borrowed
/// for the logger's life, never closed.
enum Mirror {
    /// A console, written as UTF-16 so it shows every character whatever its
    /// code page. The handle, as an address, so the thread can take it.
    Console(usize),
    /// A pipe or a file, written as the bytes came.
    Bytes(ManuallyDrop<File>),
}

impl Mirror {
    fn of(handle: HANDLE) -> Mirror {
        let mut mode = CONSOLE_MODE::default();
        // SAFETY: asks whether an open handle is a console.
        if unsafe { GetConsoleMode(handle, &mut mode) }.is_ok() {
            Mirror::Console(handle.0 as usize)
        } else {
            // SAFETY: borrows the handle without owning it: `ManuallyDrop`
            // never closes it.
            Mirror::Bytes(ManuallyDrop::new(unsafe {
                File::from_raw_handle(handle.0)
            }))
        }
    }
}

impl Write for Mirror {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self {
            Mirror::Console(handle) => {
                let text: Vec<u16> = String::from_utf8_lossy(bytes).encode_utf16().collect();
                // SAFETY: writes to the console handle stderr had at start,
                // which stays open for the process's life.
                unsafe { WriteConsoleW(HANDLE(*handle as *mut _), &text, None, None) }?;
                Ok(bytes.len())
            }
            Mirror::Bytes(file) => file.write(bytes),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Mirror::Console(_) => Ok(()),
            Mirror::Bytes(file) => file.flush(),
        }
    }
}

/// stderr, redirected into the log by the `reo-log` thread. Lines go on to
/// the stderr reo-app started with too, when it had one: a console it was
/// started from, or a pipe.
pub struct Logger {
    /// The pipe's write end, which stderr is while the logger runs. Closing
    /// it ends the thread's reading.
    write: File,
    /// The stderr reo-app started with, put back on stop.
    previous: HANDLE,
    thread: JoinHandle<io::Result<()>>,
}

impl Logger {
    /// Sends stderr to `log` from now on. If it can't, stderr is as it was,
    /// and the pipe and any thread started end with it.
    pub fn start(mut log: File) -> io::Result<Logger> {
        let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
        // SAFETY: creates an anonymous pipe into two locals.
        unsafe { CreatePipe(&mut read, &mut write, None, 0) }?;
        // SAFETY: each end of the new pipe is owned by its `File` from here
        // on, and closed when that goes, on every path below.
        let (read, write) = unsafe {
            (
                File::from_raw_handle(read.0),
                File::from_raw_handle(write.0),
            )
        };
        // SAFETY: reads this process's stderr handle, null when it has none.
        let previous = unsafe { GetStdHandle(STD_ERROR_HANDLE) }.unwrap_or_default();
        let mirror = (!previous.is_invalid()).then(|| Mirror::of(previous));
        let thread = std::thread::Builder::new()
            .name("reo-log".into())
            .spawn(move || {
                let mut mirror = mirror;
                let mirror = mirror.as_mut().map(|m| m as &mut dyn Write);
                pump(BufReader::new(read), &mut log, mirror, stamp)
            })?;
        // SAFETY: points this process's stderr at the pipe's write end, which
        // the logger keeps open until `stop`.
        unsafe { SetStdHandle(STD_ERROR_HANDLE, HANDLE(write.as_raw_handle())) }?;
        Ok(Logger {
            write,
            previous,
            thread,
        })
    }

    /// Puts stderr back, writes out every line still in the pipe, and stops
    /// the `reo-log` thread. Call it once every other thread reo started has
    /// stopped, so nothing is still writing to the pipe as it closes.
    pub fn stop(self) -> io::Result<()> {
        // SAFETY: puts back the handle stderr had at start, before the pipe's
        // write end closes.
        let _ = unsafe { SetStdHandle(STD_ERROR_HANDLE, self.previous) };
        // The thread reads to the end of the pipe and stops.
        drop(self.write);
        self.thread
            .join()
            .map_err(|_| io::Error::other("the log thread panicked"))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("reo-app-logs-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn read(path: PathBuf) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn each_start_keeps_the_last_runs_log_and_drops_the_one_before() {
        let dir = scratch("rotate");
        writeln!(open(&dir).unwrap(), "first run").unwrap();
        writeln!(open(&dir).unwrap(), "second run").unwrap();
        assert_eq!(read(dir.join(FILE)), "second run\n");
        assert_eq!(read(dir.join(PREVIOUS)), "first run\n");

        writeln!(open(&dir).unwrap(), "third run").unwrap();
        assert_eq!(read(dir.join(FILE)), "third run\n");
        assert_eq!(read(dir.join(PREVIOUS)), "second run\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_first_start_has_no_previous_log() {
        let dir = scratch("first");
        open(&dir).unwrap();
        assert!(dir.join(FILE).exists());
        assert!(!dir.join(PREVIOUS).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_line_is_stamped_and_copied_to_the_mirror() {
        let mut log = Vec::new();
        let mut console = Vec::new();
        let mut n = 0;
        pump(
            &b"reo-overlay: monitor primary\nreo-app: stopped"[..],
            &mut log,
            Some(&mut console),
            || {
                n += 1;
                format!("t{n} ")
            },
        )
        .unwrap();
        let expected = "t1 reo-overlay: monitor primary\nt2 reo-app: stopped\n";
        assert_eq!(String::from_utf8(log).unwrap(), expected);
        assert_eq!(String::from_utf8(console).unwrap(), expected);
    }

    #[test]
    fn a_line_that_is_not_utf8_is_kept_as_it_came() {
        let mut log = Vec::new();
        pump(&b"Jos\xe9\n"[..], &mut log, None, String::new).unwrap();
        assert_eq!(log, b"Jos\xe9\n");
    }
}
