//! reo, the end-user app: the iRacing adapter (or a tape, for development),
//! the telemetry service, the overlay runtime and the widgets, wired
//! together.
//!
//! Widgets are placed from the driver's layout file (`layout.toml` in
//! `%APPDATA%\reo\`), copied from the shipped default on first run. It
//! runs from a terminal and stops with Ctrl+C.
//! The tray icon, a windowless start, the logs and the counters are #86.

#[cfg_attr(not(windows), allow(dead_code))]
mod layout;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod tape;

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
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
    use std::sync::mpsc;
    use std::time::Duration;

    use anyhow::{Context, Result, anyhow};
    use clap::Parser;
    use reo_iracing::IRacingSource;
    use reo_model::TelemetrySource;
    use reo_overlay::place::Place;
    use reo_overlay::{BoxedWidget, Source, Wake};
    use reo_service::{ConnectionState, Reader, Service, Snapshot};
    use reo_ui::Style;
    use reo_widgets::Relative;
    use windows::Win32::System::Threading::{
        BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, SetPriorityClass,
    };
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };

    use crate::layout::{self, Kind, Layout};
    use crate::settings;
    use crate::tape::TapeSource;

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

    pub fn main() -> Result<()> {
        let args = Args::parse();
        if !(args.speed > 0.0 && args.speed.is_finite()) {
            return Err(anyhow!("--speed must be above 0"));
        }
        // Sizes are device-independent and each monitor's own scaling
        // applies, so the whole process is per-monitor DPI aware (v2).
        // SAFETY: sets this process's DPI awareness before any window exists.
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }
            .context("making the process per-monitor DPI aware")?;
        // Every thread reo starts, the service's, the render thread and the
        // session parser's, runs below normal: reo never takes time from the
        // sim.
        // SAFETY: changes this process's own priority class.
        unsafe { SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS) }
            .context("lowering the process priority")?;

        match &args.tape {
            Some(path) => run(TapeSource::open(path, args.speed)?),
            None => {
                eprintln!("reo-app: waiting for iRacing; Ctrl+C stops");
                run(IRacingSource::live())
            }
        }
    }

    fn run<S: TelemetrySource + 'static>(source: S) -> Result<()> {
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
        )
        .context("starting the render thread")?;

        let (stop_tx, stop_rx) = mpsc::channel();
        ctrlc::set_handler(move || {
            let _ = stop_tx.send(());
        })
        .context("handling Ctrl+C")?;
        while stop_rx.recv_timeout(Duration::from_millis(250)).is_err() {
            if overlay.is_finished() {
                break;
            }
        }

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
