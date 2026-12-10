//! The render thread: its surfaces, its wait, and its draw.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reo_ui::{Gpu, Size, Style};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_ERROR_FRAME_STATISTICS_DISJOINT,
    DXGI_FRAME_STATISTICS, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2, IDXGIOutput, IDXGISurface, IDXGISwapChain1,
    IDXGISwapChain2,
};
use windows::Win32::System::Threading::WaitForSingleObjectEx;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, TranslateMessage, WM_QUIT,
};
use windows::core::Interface;

use crate::frames::{self, Shown, Tally};
use crate::place::{self, Monitor, MonitorName, Place, SurfacePlan, WidgetPlan};
use crate::runtime::{BoxedWidget, Result, Settings, Source, Wake};
use crate::window::{self, Window};

/// Buffers per swap chain. Three, so a present doesn't wait for DWM to give
/// back the buffer it is still composing (#45). To be confirmed by slice 5's
/// measurements.
pub const BUFFER_COUNT: u32 = 3;

/// The sync interval each present uses: one, so frames go no faster than the
/// display composes them (#45). To be confirmed by slice 5's measurements.
pub const PRESENT_INTERVAL: u32 = 1;

/// How long the render thread sleeps when nothing wakes it, so it notices a
/// stop request even if a wake is lost.
const IDLE_WAIT_MS: u32 = 1000;

/// How long the displays must stay unchanged before the surfaces are rebuilt.
/// Windows sends several messages for one change, some while it is still
/// half made.
const SETTLE: Duration = Duration::from_millis(250);

/// How often the render thread adds its frame counts to the shared tally.
const FLUSH: Duration = Duration::from_secs(1);

/// One swap chain, composed into one monitor's window, and the widgets on it.
struct Surface {
    swap: IDXGISwapChain1,
    target: ID2D1Bitmap1,
    /// The swap chain's frame-latency waitable object: signalled when it can
    /// take another frame. The surface owns the handle and closes it on drop.
    wait: HANDLE,
    widgets: Vec<WidgetPlan>,
    /// The device path of the monitor it is on.
    monitor: String,
    /// Frames presented and shown since the last flush to the tally.
    presented: u64,
    shown: u64,
    /// Counts the frames shown, from its swap chain's frame statistics.
    on_screen: Shown,
    /// Something on it changed and has not been presented.
    pending: bool,
    /// Its waitable object was consumed by a wait, so it can take a frame now.
    ready: bool,
    // Kept alive for as long as the surface shows.
    _visual: IDCompositionVisual,
    _host: IDCompositionTarget,
    _window: Window,
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: `GetFrameLatencyWaitableObject` gave this handle to the
        // caller to close, and it is closed once, here.
        let _ = unsafe { CloseHandle(self.wait) };
    }
}

/// The devices every surface is made with.
struct Devices {
    gpu: Gpu,
    factory: IDXGIFactory2,
    dcomp: IDCompositionDevice,
}

/// The widgets, their places, and the surfaces they are drawn on.
struct Scene<D> {
    widgets: Vec<BoxedWidget<D>>,
    places: Vec<Place>,
    surfaces: Vec<Surface>,
    /// Each widget's surface, by index; `None` while its monitor is missing.
    surface_of: Vec<Option<usize>>,
    /// The monitors the layout names that were missing at the last rebuild.
    missing: Vec<MonitorName>,
}

impl<D> Scene<D> {
    /// Places the widgets on the monitors connected now and builds a surface
    /// for each monitor with a widget on it, replacing the old surfaces.
    fn rebuild(&mut self, devices: &Devices, style: &Style, frames: &Mutex<Tally>) -> Result<()> {
        // The old windows go first, so no monitor shows two at once.
        flush(&mut self.surfaces, frames);
        self.surfaces.clear();
        let monitors = window::monitors();
        for m in &monitors {
            eprintln!(
                "reo-overlay: monitor {}{}: {}×{} at {},{}, {:.0} %",
                m.path,
                if m.primary { " (primary)" } else { "" },
                m.rect.width,
                m.rect.height,
                m.rect.x,
                m.rect.y,
                m.scale * 100.0,
            );
        }
        let sized: Vec<(Place, Size)> = self
            .places
            .iter()
            .zip(&self.widgets)
            .map(|(p, w)| (p.clone(), w.size(style)))
            .collect();
        let placement = place::place(&sized, &monitors);
        // One line for each monitor that goes missing, not one per rebuild.
        let mut missing: Vec<MonitorName> = Vec::new();
        for &i in &placement.skipped {
            let name = &self.places[i].monitor;
            if !missing.contains(name) {
                if !self.missing.contains(name) {
                    eprintln!(
                        "reo-overlay: monitor {name} isn't connected; its widgets are skipped \
                         until it is"
                    );
                }
                missing.push(name.clone());
            }
        }
        self.missing = missing;
        self.surface_of = vec![None; self.widgets.len()];
        for plan in placement.surfaces {
            let monitor = &monitors[plan.monitor];
            let on: Vec<usize> = plan.widgets.iter().map(|w| w.widget).collect();
            // A surface that can't be made leaves its widgets undrawn; the
            // others still draw.
            match new_surface(devices, monitor, plan) {
                Ok(surface) => {
                    for w in on {
                        self.surface_of[w] = Some(self.surfaces.len());
                    }
                    self.surfaces.push(surface);
                }
                Err(e) => eprintln!("reo-overlay: no surface on monitor {}: {e}", monitor.path),
            }
        }
        frames::lock(frames).set_surfaces(self.surfaces.iter().map(|s| s.monitor.as_str()));
        // SAFETY: commits the visual tree just built, on its own thread.
        unsafe { devices.dcomp.Commit()? };
        Ok(())
    }
}

/// What the render thread is asked to do from other threads.
pub(crate) struct Flags {
    pub stop: Arc<AtomicBool>,
    /// Load the settings again, as on a display change.
    pub reload: Arc<AtomicBool>,
}

pub(crate) fn run<S, L>(
    mut source: S,
    mut load: L,
    wake: &Wake,
    flags: &Flags,
    frames: &Mutex<Tally>,
) -> Result<()>
where
    S: Source,
    L: FnMut() -> Settings<S::Data>,
{
    // SAFETY: sets this thread's DPI awareness before it makes any window.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let gpu = Gpu::hardware()?;
    // SAFETY: plain DXGI and DirectComposition device creation.
    let (factory, dcomp): (IDXGIFactory2, IDCompositionDevice) = unsafe {
        let dxgi: windows::Win32::Graphics::Dxgi::IDXGIDevice = gpu.d3d().cast()?;
        (
            CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?,
            DCompositionCreateDevice(&dxgi)?,
        )
    };
    let mut devices = Devices {
        gpu,
        factory,
        dcomp,
    };
    let _listener = Window::listener()?;

    let mut scene = Scene {
        widgets: Vec::new(),
        places: Vec::new(),
        surfaces: Vec::new(),
        surface_of: Vec::new(),
        missing: Vec::new(),
    };
    let mut style = Style::default();
    let mut shows = false;
    // The settings are loaded and the widgets placed at start, again once
    // changed displays have settled, and on each reload.
    let mut loading = true;
    let mut changed_at: Option<Instant> = None;
    // The wait's handles past the wake, and each one's surface; reused so a
    // tick allocates nothing.
    let mut handles: Vec<HANDLE> = Vec::new();
    let mut waiting: Vec<usize> = Vec::new();
    let mut flushed_at = Instant::now();

    while !flags.stop.load(Ordering::Relaxed) {
        if !pump_messages() {
            break;
        }
        if window::displays_changed() {
            changed_at = Some(Instant::now());
        }
        if changed_at.is_some_and(|at| at.elapsed() >= SETTLE) {
            changed_at = None;
            loading = true;
        }
        if flags.reload.swap(false, Ordering::Relaxed) {
            loading = true;
        }
        if loading {
            loading = false;
            let settings = load();
            if let Some(new) = settings.style {
                style = new;
            }
            if let Some(loaded) = settings.widgets {
                let (widgets, places) = loaded.into_iter().unzip();
                scene.widgets = widgets;
                scene.places = places;
                // New widgets are brought up to the newest data at once.
                let (data, _) = source.read();
                shows = S::shows(data);
                for w in &mut scene.widgets {
                    w.update(data);
                }
            }
            scene.rebuild(&devices, &style, frames)?;
        }

        let (data, is_new) = source.read();
        if is_new {
            let now_shows = S::shows(data);
            if now_shows != shows {
                shows = now_shows;
                for s in &mut scene.surfaces {
                    s.pending = true;
                }
            }
            for (w, on) in scene.widgets.iter_mut().zip(&scene.surface_of) {
                // Widgets are brought up to date even while hidden or
                // skipped, so they are current the moment they show again.
                if w.update(data)
                    && shows
                    && let Some(s) = on
                {
                    scene.surfaces[*s].pending = true;
                }
            }
        }

        for s in &mut scene.surfaces {
            if s.pending && !s.ready {
                // SAFETY: polls the surface's open waitable object without
                // waiting.
                s.ready = unsafe { WaitForSingleObjectEx(s.wait, 0, false) } == WAIT_OBJECT_0;
            }
            if s.pending && s.ready {
                draw(&mut devices.gpu, s, &scene.widgets, &style, shows)?;
                s.pending = false;
                s.ready = false;
            }
        }
        if flushed_at.elapsed() >= FLUSH {
            flushed_at = Instant::now();
            flush(&mut scene.surfaces, frames);
        }

        // Sleep until woken, until a waiting surface can take a frame, until a
        // window message arrives, or until changed displays have settled. A
        // surface that can't take a frame is skipped, never waited on alone.
        handles.clear();
        waiting.clear();
        handles.push(wake.handle());
        for (i, s) in scene.surfaces.iter().enumerate() {
            if s.pending && !s.ready {
                handles.push(s.wait);
                waiting.push(i);
            }
        }
        let timeout = changed_at.map_or(IDLE_WAIT_MS, |at| {
            SETTLE.saturating_sub(at.elapsed()).as_millis() as u32
        });
        // SAFETY: waits on handles that stay open across the call.
        let woke = unsafe {
            MsgWaitForMultipleObjectsEx(Some(&handles), timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        let k = woke.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if (1..handles.len()).contains(&k) {
            // The wait consumed that swap chain's signal: it can take a frame.
            scene.surfaces[waiting[k - 1]].ready = true;
        }
    }
    flush(&mut scene.surfaces, frames);
    Ok(())
}

/// Adds each surface's frames since the last flush to `frames`. Allocates
/// nothing once each monitor is in the tally.
fn flush(surfaces: &mut [Surface], frames: &Mutex<Tally>) {
    let mut tally = frames::lock(frames);
    for s in surfaces {
        s.flush_into(&mut tally);
    }
}

impl Surface {
    /// Counts the frames its swap chain put on screen since the last sample,
    /// from its frame statistics.
    fn sample(&mut self) {
        let mut stats = DXGI_FRAME_STATISTICS::default();
        // SAFETY: reads the statistics of a swap chain this thread owns into
        // a local.
        match unsafe { self.swap.GetFrameStatistics(&mut stats) } {
            Ok(()) => {
                self.shown += self
                    .on_screen
                    .sample(stats.PresentCount, stats.PresentRefreshCount)
            }
            Err(e) if e.code() == DXGI_ERROR_FRAME_STATISTICS_DISJOINT => self.on_screen.disjoint(),
            // None yet (nothing presented), or none to be had: nothing is
            // counted.
            Err(_) => {}
        }
    }

    /// Adds its frames since the last flush to `tally`, sampling first so a
    /// frame shown since the last present counts, and starts counting again.
    fn flush_into(&mut self, tally: &mut Tally) {
        self.sample();
        tally.add(&self.monitor, self.presented, self.shown);
        self.presented = 0;
        self.shown = 0;
    }
}

/// Dispatches every waiting window message. Returns `false` on `WM_QUIT`.
fn pump_messages() -> bool {
    let mut msg = MSG::default();
    // SAFETY: the standard message loop for this thread's windows.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT {
                return false;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    true
}

/// Draws every visible widget on `surface` (or nothing, while the overlay
/// doesn't show) and presents it.
fn draw<D>(
    gpu: &mut Gpu,
    surface: &mut Surface,
    widgets: &[BoxedWidget<D>],
    style: &Style,
    shows: bool,
) -> Result<()> {
    let mut canvas = gpu.begin(&surface.target, style);
    if shows {
        for at in &surface.widgets {
            let w = &widgets[at.widget];
            if w.visible() {
                canvas.place(at.rect.x as f32, at.rect.y as f32, at.scale);
                w.draw(&mut canvas)?;
            }
        }
    }
    canvas.end()?;
    // SAFETY: presents the swap chain this thread drew into.
    unsafe {
        surface
            .swap
            .Present(PRESENT_INTERVAL, DXGI_PRESENT(0))
            .ok()?
    };
    surface.presented += 1;
    surface.sample();
    Ok(())
}

/// A surface on `monitor`, the size and place `plan` gives it.
fn new_surface(devices: &Devices, monitor: &Monitor, plan: SurfacePlan) -> Result<Surface> {
    let window = Window::overlay(monitor)?;
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: plan.rect.width.max(1) as u32,
        Height: plan.rect.height.max(1) as u32,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: BUFFER_COUNT,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
        ..Default::default()
    };
    let Devices {
        gpu,
        factory,
        dcomp,
    } = devices;
    // SAFETY: DXGI and DirectComposition calls on this thread; `desc` lives
    // across the call that reads it.
    unsafe {
        let swap = factory.CreateSwapChainForComposition(gpu.d3d(), &desc, None::<&IDXGIOutput>)?;
        let swap2: IDXGISwapChain2 = swap.cast()?;
        swap2.SetMaximumFrameLatency(1)?;
        let wait = swap2.GetFrameLatencyWaitableObject();
        let buffer: IDXGISurface = swap.GetBuffer(0)?;
        let target = gpu.target_for(&buffer)?;
        let visual = dcomp.CreateVisual()?;
        visual.SetContent(&swap)?;
        // The window covers the monitor, so the surface sits at its place on
        // the monitor.
        visual.SetOffsetX2(plan.rect.x as f32)?;
        visual.SetOffsetY2(plan.rect.y as f32)?;
        let host = dcomp.CreateTargetForHwnd(window.0, true)?;
        host.SetRoot(&visual)?;
        Ok(Surface {
            swap,
            target,
            wait,
            widgets: plan.widgets,
            monitor: monitor.path.clone(),
            presented: 0,
            shown: 0,
            on_screen: Shown::default(),
            pending: true,
            ready: false,
            _visual: visual,
            _host: host,
            _window: window,
        })
    }
}
