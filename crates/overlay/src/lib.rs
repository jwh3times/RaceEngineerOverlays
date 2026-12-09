//! The overlay runtime: one click-through window and DirectComposition
//! surface per monitor in use, drawn by one render thread that is paced to
//! each display.
//!
//! The runtime knows nothing of sims or of what widgets show. The app gives
//! it a [`Source`] of the newest data and the widgets that draw from it; the
//! render thread reads the source when it is woken ([`Wake`]), brings every
//! widget up to date, and redraws a surface only when something on it changed
//! and its swap chain can take a frame.
//!
//! This is the tracer (#83): one surface, on the primary monitor, with every
//! widget at one default place. Placing widgets from the layout, on any
//! monitor, is #85.

#![cfg(windows)]

mod render;
mod window;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use reo_ui::{Style, Widget};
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

    fn handle(&self) -> HANDLE {
        self.0.0
    }
}

/// The overlay running on its render thread.
pub struct Running {
    stop: Arc<AtomicBool>,
    wake: Wake,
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

    /// Whether the render thread has ended on its own, after an error.
    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }
}

/// Starts the render thread, named `reo-render`, drawing `widgets` in `style`
/// from `source` whenever `wake` is woken.
pub fn spawn<S>(
    source: S,
    widgets: Vec<BoxedWidget<S::Data>>,
    style: Style,
    wake: Wake,
) -> std::io::Result<Running>
where
    S: Source + Send + 'static,
    S::Data: 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = stop.clone();
    let waker = wake.clone();
    let thread = std::thread::Builder::new()
        .name("reo-render".into())
        .spawn(move || render::run(source, widgets, style, &waker, &stopping))?;
    Ok(Running { stop, wake, thread })
}
