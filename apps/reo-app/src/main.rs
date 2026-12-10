//! reo, the end-user app: the iRacing adapter (or a tape, for development),
//! the telemetry service, the overlay runtime and the widgets, wired
//! together.
//!
//! The driver starts it and leaves it running, before or after iRacing. It
//! has no window and no console: it shows an icon in the notification area,
//! with **Open settings folder** and **Quit**, and only one runs at a time.
//! It logs to `%LOCALAPPDATA%\reo\logs\`, with a counters line about once a
//! minute. Widgets are placed from the driver's layout file (`layout.toml`
//! in `%APPDATA%\reo\`), copied from the shipped default on first run.
//! Started from a terminal, it writes its log there too and Ctrl+C stops it.

// No console window: reo-app is a tray app. Tests keep the console.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

#[cfg_attr(not(windows), allow(dead_code))]
mod layout;
#[cfg_attr(not(windows), allow(dead_code))]
mod os;

#[cfg(windows)]
mod counters;
#[cfg(windows)]
mod ico;
#[cfg(windows)]
mod instance;
#[cfg(windows)]
mod logs;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod tape;
#[cfg(windows)]
mod threads;
#[cfg(windows)]
mod tray;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    app::main()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("reo-app draws overlays with Direct2D and runs only on Windows");
    std::process::exit(1);
}

#[cfg(windows)]
mod app {
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use anyhow::{Context, Result, anyhow};
    use clap::Parser;
    use reo_iracing::IRacingSource;
    use reo_model::TelemetrySource;
    use reo_overlay::place::Place;
    use reo_overlay::{BoxedWidget, Source, Wake};
    use reo_service::{ConnectionState, Reader, Service, Snapshot};
    use reo_ui::Style;
    use reo_widgets::Relative;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
        SetConsoleCtrlHandler, SetStdHandle,
    };
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows::core::{BOOL, w};

    use crate::counters::{self, Cpu};
    use crate::instance::{self, Instance};
    use crate::layout::{self, Kind, Layout};
    use crate::logs::{self, Logger};
    use crate::tape::TapeSource;
    use crate::tray::{Tick, Tray};
    use crate::{os, settings, threads};

    /// How often the main thread checks whether to stop.
    const CHECK: Duration = Duration::from_millis(250);

    /// How often the log gets a counters line.
    const COUNTERS: Duration = Duration::from_secs(60);

    /// Set by Ctrl+C in the terminal reo-app was started from.
    static STOP: AtomicBool = AtomicBool::new(false);

    #[derive(Parser)]
    #[command(
        name = "reo-app",
        version,
        about = "Sim-racing overlays: waits for iRacing and draws over it"
    )]
    struct Args {
        /// Play a tape (a `.reo-tape` or an irDashies `.irdt`) instead of
        /// the live sim. For development.
        #[arg(long, hide = true)]
        tape: Option<PathBuf>,
        /// How fast to play the tape: 2 is twice real time.
        #[arg(long, default_value_t = 1.0, hide = true, requires = "tape")]
        speed: f64,
    }

    /// The service's snapshots, as the overlay reads them.
    struct Snapshots(Reader);

    impl Source for Snapshots {
        type Data = Snapshot;

        fn read(&mut self) -> (&Snapshot, bool) {
            let latest = self.0.read();
            (latest.snapshot, latest.is_new)
        }

        /// Nothing is drawn while the sim isn't connected with a session.
        fn shows(snapshot: &Snapshot) -> bool {
            matches!(snapshot.connection, ConnectionState::Live(_))
        }
    }

    pub fn main() -> ExitCode {
        attach_console();
        let args = match Args::try_parse() {
            Ok(args) => args,
            Err(e) => {
                let _ = e.print();
                return if e.use_stderr() {
                    ExitCode::FAILURE
                } else {
                    ExitCode::SUCCESS
                };
            }
        };
        if !(args.speed > 0.0 && args.speed.is_finite()) {
            eprintln!("reo-app: --speed must be above 0");
            return ExitCode::FAILURE;
        }

        // A second reo-app finds the first one's claim and leaves, before it
        // touches the first one's log.
        let _instance = match Instance::claim(instance::NAME) {
            Ok(Some(instance)) => instance,
            Ok(None) => {
                eprintln!("reo-app: already running");
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("reo-app: checking for another reo-app: {e}");
                return ExitCode::FAILURE;
            }
        };
        let logger = logs::folder()
            .and_then(|folder| Ok(logs::open(&folder)?))
            .and_then(|log| Ok(Logger::start(log)?));
        let logger = match logger {
            Ok(logger) => Some(logger),
            Err(e) => {
                eprintln!("reo-app: no log file: {e:#}");
                None
            }
        };
        threads::name_this_thread("reo-app");
        eprintln!("reo-app {}: starting", env!("CARGO_PKG_VERSION"));

        let result = run_app(&args);
        let code = match &result {
            Ok(()) => {
                eprintln!("reo-app: stopped");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("reo-app: {e:#}");
                ExitCode::FAILURE
            }
        };
        if let Some(logger) = logger
            && let Err(e) = logger.stop()
        {
            eprintln!("reo-app: the log stopped early: {e}");
        }
        code
    }

    /// Checks the Windows version, then runs reo until it is quit.
    fn run_app(args: &Args) -> Result<()> {
        let version = os::current();
        os::check(version).map_err(|why| anyhow!(why))?;
        eprintln!("reo-app: Windows {version}");
        // Sizes are device-independent and each monitor's own scaling
        // applies, so the whole process is per-monitor DPI aware (v2).
        // SAFETY: sets this process's DPI awareness before any window exists.
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }
            .context("making the process per-monitor DPI aware")?;
        threads::lower_priority().context("lowering the process priority")?;
        // SAFETY: registers a handler that only sets a flag; it is never
        // removed, and the flag outlives it.
        let _ = unsafe { SetConsoleCtrlHandler(Some(on_ctrl), true) };

        match &args.tape {
            Some(path) => run(TapeSource::open(path, args.speed)?),
            None => {
                eprintln!("reo-app: waiting for iRacing");
                run(IRacingSource::live())
            }
        }
    }

    /// Started from a terminal, reo-app writes there too. A terminal starts a
    /// windowed program with no standard handles, so once attached to its
    /// console, stdout and stderr are pointed at it unless they were already
    /// set, as by a redirection. Started any other way there is no console,
    /// and nothing to do.
    fn attach_console() {
        // SAFETY: attaches to the parent's console, if it has one.
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.is_err() {
            return;
        }
        // SAFETY: reads this process's stderr handle.
        let stderr = unsafe { GetStdHandle(STD_ERROR_HANDLE) }.unwrap_or_default();
        if !stderr.is_invalid() {
            return;
        }
        // SAFETY: opens the attached console's output, kept open for the
        // process's life as its stdout and stderr.
        unsafe {
            let Ok(console) = CreateFileW(
                w!("CONOUT$"),
                (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            ) else {
                return;
            };
            let _ = SetStdHandle(STD_OUTPUT_HANDLE, console);
            let _ = SetStdHandle(STD_ERROR_HANDLE, console);
        }
    }

    /// Ctrl+C, Ctrl+Break or the terminal closing: stop.
    extern "system" fn on_ctrl(_event: u32) -> BOOL {
        STOP.store(true, Ordering::Relaxed);
        BOOL::from(true)
    }

    fn run<S: TelemetrySource + 'static>(source: S) -> Result<()> {
        let tray = Tray::new(CHECK, COUNTERS)?;

        let wake = Wake::new().context("creating the render thread's wake event")?;
        let (mut service, reader) = Service::new(source);
        let waker = wake.clone();
        service.set_notifier(move || waker.wake());
        let service = service.spawn().context("starting the telemetry service")?;

        let layout = settings::folder().and_then(|f| settings::layout_file(&f));
        if let Err(e) = &layout {
            eprintln!("reo-app: {e:#}; using the default layout");
        }
        let overlay = reo_overlay::spawn(
            Snapshots(reader),
            load_layout(layout.ok()),
            Style::default(),
            wake,
        );
        let overlay = match overlay {
            Ok(overlay) => overlay,
            Err(e) => {
                let _ = service.stop();
                return Err(anyhow!(e).context("starting the render thread"));
            }
        };

        let mut cpu = Cpu::default();
        let mut frames = Vec::new();
        let mut threads_now = Vec::new();
        let mut since = Instant::now();
        tray.run(|tick| match tick {
            Tick::Check => !STOP.load(Ordering::Relaxed) && !overlay.is_finished(),
            Tick::Counters => {
                overlay.take_frames(&mut frames);
                if let Err(e) = threads::sample(&mut threads_now) {
                    eprintln!("reo-app: reading the threads' CPU: {e}");
                }
                let used = cpu.interval(&threads_now);
                let line =
                    counters::line(since.elapsed(), &frames, &used, counters::private_bytes());
                since = Instant::now();
                eprintln!("reo-app: {line}");
                true
            }
        });
        drop(tray);

        // The overlay first, then the service, which drops the adapter and
        // its session parser: every thread reo started is joined.
        let drawn = overlay.stop();
        let served = service.stop();
        match drawn {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(anyhow!(e).context("the render thread stopped")),
            Err(_) => return Err(anyhow!("the render thread panicked")),
        }
        served.map_err(|_| anyhow!("the telemetry service panicked"))?;
        Ok(())
    }

    /// The widgets and places the overlay loads, from the layout file at
    /// `path`, read each time the overlay asks: at start and on every display
    /// change. A file that can't be read or parsed is logged; it leaves the
    /// widgets as they were, or at start the shipped default.
    fn load_layout(
        path: Option<PathBuf>,
    ) -> impl FnMut() -> Option<Vec<(BoxedWidget<Snapshot>, Place)>> + Send + 'static {
        let mut started = false;
        move || {
            let read = path.as_deref().map(settings::read_layout);
            let layout = match read {
                Some(Ok(layout)) => Some(layout),
                Some(Err(e)) => {
                    eprintln!("reo-app: {e:#}");
                    None
                }
                None => None,
            };
            let layout = match layout {
                Some(layout) => layout,
                None if started => return None,
                None => default_layout(path.as_deref()),
            };
            started = true;
            Some(widgets(layout))
        }
    }

    fn default_layout(path: Option<&Path>) -> Layout {
        if let Some(path) = path {
            eprintln!(
                "reo-app: using the default layout until {} is fixed",
                path.display()
            );
        }
        layout::parse(layout::DEFAULT).expect("the shipped default layout parses")
    }

    /// A widget for each entry in `layout`, with its place.
    fn widgets(layout: Layout) -> Vec<(BoxedWidget<Snapshot>, Place)> {
        layout
            .widgets
            .into_iter()
            .map(|e| {
                let widget: BoxedWidget<Snapshot> = match e.kind {
                    Kind::Relative { each_side } => Box::new(Relative::new(each_side)),
                };
                (widget, e.place)
            })
            .collect()
    }
}
