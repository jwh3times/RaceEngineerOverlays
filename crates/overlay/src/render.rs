//! The render thread: its surfaces, its wait, and its draw.

use std::sync::atomic::{AtomicBool, Ordering};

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
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2, IDXGIOutput,
    IDXGISurface, IDXGISwapChain1, IDXGISwapChain2,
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

use crate::window::{self, Monitor, OverlayWindow};
use crate::{BoxedWidget, Result, Source, Wake};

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

/// Where the tracer puts its widgets: left of the primary monitor's centre and
/// up from its bottom edge, in device-independent pixels. #85 replaces this
/// with the layout file.
const DEFAULT_LEFT_OF_CENTRE: f32 = 40.0;
const DEFAULT_UP_FROM_BOTTOM: f32 = 160.0;

/// A widget's place on its surface, in the surface's pixels.
struct Placed {
    x: f32,
    y: f32,
    scale: f32,
}

/// One swap chain, composed into one monitor's window, and the widgets on it.
struct Surface {
    swap: IDXGISwapChain1,
    target: ID2D1Bitmap1,
    /// The swap chain's frame-latency waitable object: signalled when it can
    /// take another frame. The surface owns the handle and closes it on drop.
    wait: HANDLE,
    widgets: Vec<(usize, Placed)>,
    /// Something on it changed and has not been presented.
    pending: bool,
    /// Its waitable object was consumed by a wait, so it can take a frame now.
    ready: bool,
    // Kept alive for as long as the surface shows.
    _visual: IDCompositionVisual,
    _host: IDCompositionTarget,
    _window: OverlayWindow,
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: `GetFrameLatencyWaitableObject` gave this handle to the
        // caller to close, and it is closed once, here.
        let _ = unsafe { CloseHandle(self.wait) };
    }
}

pub(crate) fn run<S: Source>(
    mut source: S,
    mut widgets: Vec<BoxedWidget<S::Data>>,
    style: Style,
    wake: &Wake,
    stop: &AtomicBool,
) -> Result<()> {
    // SAFETY: sets this thread's DPI awareness before it makes any window.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mut gpu = Gpu::hardware()?;
    // SAFETY: plain DXGI and DirectComposition device creation.
    let (factory, dcomp): (IDXGIFactory2, IDCompositionDevice) = unsafe {
        let dxgi: windows::Win32::Graphics::Dxgi::IDXGIDevice = gpu.d3d().cast()?;
        (
            CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?,
            DCompositionCreateDevice(&dxgi)?,
        )
    };

    let monitor = window::primary();
    let mut surface = new_surface(&gpu, &factory, &dcomp, &monitor, &widgets, &style)?;
    // SAFETY: commits the visual tree just built, on its own thread.
    unsafe { dcomp.Commit()? };

    let mut shows = false;
    while !stop.load(Ordering::Relaxed) {
        if !pump_messages() {
            break;
        }
        let (data, is_new) = source.read();
        if is_new {
            let now_shows = S::shows(data);
            if now_shows != shows {
                shows = now_shows;
                surface.pending = true;
            }
            for (i, _) in &surface.widgets {
                // Widgets are brought up to date even while hidden, so they
                // are current the moment the overlay shows again.
                if widgets[*i].update(data) && shows {
                    surface.pending = true;
                }
            }
        }

        if surface.pending && !surface.ready {
            // SAFETY: polls the surface's open waitable object without waiting.
            surface.ready =
                unsafe { WaitForSingleObjectEx(surface.wait, 0, false) } == WAIT_OBJECT_0;
        }
        if surface.pending && surface.ready {
            draw(&mut gpu, &surface, &mut widgets, &style, shows)?;
            surface.pending = false;
            surface.ready = false;
        }

        // Sleep until woken, until the waiting surface can take a frame, or
        // until a window message arrives.
        let handles = [wake.handle(), surface.wait];
        let count = if surface.pending && !surface.ready {
            2
        } else {
            1
        };
        // SAFETY: waits on handles that stay open across the call.
        let woke = unsafe {
            MsgWaitForMultipleObjectsEx(
                Some(&handles[..count]),
                IDLE_WAIT_MS,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if count == 2 && woke.0 == WAIT_OBJECT_0.0 + 1 {
            // The wait consumed the swap chain's signal: it can take a frame.
            surface.ready = true;
        }
    }
    Ok(())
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
    surface: &Surface,
    widgets: &mut [BoxedWidget<D>],
    style: &Style,
    shows: bool,
) -> Result<()> {
    let mut canvas = gpu.begin(&surface.target, style);
    if shows {
        for (i, at) in &surface.widgets {
            let w = &widgets[*i];
            if w.visible() {
                canvas.place(at.x, at.y, at.scale);
                w.draw(&mut canvas)?;
            }
        }
    }
    canvas.end()?;
    // SAFETY: presents the swap chain this thread drew into.
    unsafe { surface.swap.Present(PRESENT_INTERVAL, DXGI_PRESENT(0)).ok() }
}

/// A surface on `monitor` holding every widget, stacked at the tracer's
/// default place.
fn new_surface<D>(
    gpu: &Gpu,
    factory: &IDXGIFactory2,
    dcomp: &IDCompositionDevice,
    monitor: &Monitor,
    widgets: &[BoxedWidget<D>],
    style: &Style,
) -> Result<Surface> {
    let scale = monitor.scale;
    let sizes: Vec<Size> = widgets.iter().map(|w| w.size(style)).collect();
    let box_w = sizes.iter().map(|s| s.width).fold(0.0, f32::max) * scale;
    let box_h = sizes.iter().map(|s| s.height).sum::<f32>() * scale;
    let (width, height) = (box_w.ceil().max(1.0) as u32, box_h.ceil().max(1.0) as u32);

    let mut placed = Vec::with_capacity(widgets.len());
    let mut y = 0.0;
    for (i, s) in sizes.iter().enumerate() {
        placed.push((i, Placed { x: 0.0, y, scale }));
        y += s.height * scale;
    }

    // Left of centre and up from the bottom, relative to the monitor.
    let x = monitor.width() as f32 / 2.0 - DEFAULT_LEFT_OF_CENTRE * scale - box_w;
    let y = monitor.height() as f32 - DEFAULT_UP_FROM_BOTTOM * scale - box_h;

    let window = OverlayWindow::new(monitor)?;
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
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
        visual.SetOffsetX2(x.round())?;
        visual.SetOffsetY2(y.round())?;
        let host = dcomp.CreateTargetForHwnd(window.0, true)?;
        host.SetRoot(&visual)?;
        Ok(Surface {
            swap,
            target,
            wait,
            widgets: placed,
            pending: true,
            ready: false,
            _visual: visual,
            _host: host,
            _window: window,
        })
    }
}
