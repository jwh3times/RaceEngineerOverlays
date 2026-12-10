//! The Win32 runtime: the source the render thread reads, the widgets it
//! draws, its wake event and its handle.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use reo_ui::{Style, Widget};

use crate::frames::{self, SurfaceFrames, Tally};
use crate::place::Place;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{CreateEventW, SetEvent};

pub use reo_ui::Result;

/// The newest data the widgets draw from, such as the telemetry service's
/// latest snapshot.
pub trait Source {
    type Data;

    /// The newest data, and whether it is newer than at the last read.
    fn read(&mut self) -> (&Self::Data, bool);

    /// Whether the overlay draws anything at all for `data`. While it
    /// doesn't, every surface is empty, whatever the widgets would show.
    fn shows(data: &Self::Data) -> bool;
}

/// A widget the render thread can own.
pub type BoxedWidget<D> = Box<dyn Widget<D> + Send>;

/// What the render thread loads: at start, on each display change and on
/// each [`Running::reload`]. A `None` keeps what it has: at start, no widgets
/// and the default theme.
pub struct Settings<D> {
    /// The widgets and their places.
    pub widgets: Option<Vec<(BoxedWidget<D>, Place)>>,
    /// The theme they draw in, as the style table.
    pub style: Option<Style>,
}

/// Wakes the render thread to read its source. Cheap to clone; waking never
/// blocks or allocates, so it may be called from the telemetry service's
/// thread after every publish.
#[derive(Clone)]
pub struct Wake(Arc<Event>);

struct Event(HANDLE);

// SAFETY: an event handle may be signalled and waited on from any thread.
unsafe impl Send for Event {}
// SAFETY: as above; nothing is mutated through the shared reference.
unsafe impl Sync for Event {}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: the handle was created by `Wake::new` and is closed once,
        // when the last clone goes.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Wake {
    pub fn new() -> Result<Self> {
        // SAFETY: an unnamed auto-reset event, initially unsignalled.
        let handle = unsafe { CreateEventW(None, false, false, None)? };
        Ok(Self(Arc::new(Event(handle))))
    }

    /// Wakes the render thread.
    pub fn wake(&self) {
        // SAFETY: the handle stays open while `self` exists.
        let _ = unsafe { SetEvent(self.0.0) };
    }

    pub(crate) fn handle(&self) -> HANDLE {
        self.0.0
    }
}

/// The overlay running on its render thread.
pub struct Running {
    stop: Arc<AtomicBool>,
    reload: Arc<AtomicBool>,
    wake: Wake,
    frames: Arc<Mutex<Tally>>,
    thread: JoinHandle<Result<()>>,
}

impl Running {
    /// Stops the render thread, closing its windows, and returns whatever
    /// error stopped it early. `Err` from the join carries a panic.
    pub fn stop(self) -> std::thread::Result<Result<()>> {
        self.stop.store(true, Ordering::Relaxed);
        self.wake.wake();
        self.thread.join()
    }

    /// Asks the render thread to load its settings again, place the widgets
    /// and rebuild its surfaces, as on a display change. Never blocks.
    pub fn reload(&self) {
        self.reload.store(true, Ordering::Relaxed);
        self.wake.wake();
    }

    /// Replaces `into` with the frames each monitor's surface presented and
    /// showed since the last take, counted to within about a second.
    pub fn take_frames(&self, into: &mut Vec<SurfaceFrames>) {
        frames::lock(&self.frames).take(into);
    }

    /// Whether the render thread has ended on its own, after an error.
    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }
}

/// Starts the render thread, named `reo-render`, drawing from `source`
/// whenever `wake` is woken.
///
/// `load` gives the widgets, their places and their theme. The render thread
/// calls it at start, whenever the displays change (a monitor added or
/// removed, or a resolution or scaling change) and on [`Running::reload`],
/// then places the widgets on the monitors connected then and rebuilds its
/// surfaces.
pub fn spawn<S, L>(source: S, load: L, wake: Wake) -> std::io::Result<Running>
where
    S: Source + Send + 'static,
    S::Data: 'static,
    L: FnMut() -> Settings<S::Data> + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let reload = Arc::new(AtomicBool::new(false));
    let flags = crate::render::Flags {
        stop: stop.clone(),
        reload: reload.clone(),
    };
    let waker = wake.clone();
    let frames = Arc::new(Mutex::new(Tally::default()));
    let counted = frames.clone();
    let thread = std::thread::Builder::new()
        .name("reo-render".into())
        .spawn(move || crate::render::run(source, load, &waker, &flags, &counted))?;
    Ok(Running {
        stop,
        reload,
        wake,
        frames,
        thread,
    })
}
