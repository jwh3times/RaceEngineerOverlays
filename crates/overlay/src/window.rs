//! Monitors, and the click-through windows the surfaces are composed into.

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, LWA_ALPHA, RegisterClassExW, SW_SHOWNOACTIVATE,
    SetLayeredWindowAttributes, ShowWindow, WINDOW_EX_STYLE, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

use crate::Result;

/// A monitor's rectangle on the virtual desktop, in physical pixels, and its
/// Windows scaling (`1.0` at 100 %).
#[derive(Clone, Copy, Debug)]
pub struct Monitor {
    pub rect: RECT,
    pub scale: f32,
}

impl Monitor {
    pub fn width(&self) -> i32 {
        self.rect.right - self.rect.left
    }

    pub fn height(&self) -> i32 {
        self.rect.bottom - self.rect.top
    }
}

/// The primary monitor. The calling thread must be per-monitor DPI aware for
/// the rectangle to be in physical pixels.
pub fn primary() -> Monitor {
    // SAFETY: plain Win32 queries; `info` and the DPI out-parameters are
    // valid locals.
    unsafe {
        let m = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(m, &mut info);
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        Monitor {
            rect: info.rcMonitor,
            scale: dpi_x as f32 / 96.0,
        }
    }
}

extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: forwarding the window's own message.
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// A topmost, click-through, never-activated window covering `monitor`, with
/// no redirection surface: only what DirectComposition composes into it shows.
/// Destroyed when dropped.
pub struct OverlayWindow(pub HWND);

impl OverlayWindow {
    pub fn new(monitor: &Monitor) -> Result<Self> {
        // SAFETY: window class registration and creation on this thread, with
        // a window procedure that only forwards to the default one.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = w!("reo-overlay");
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            };
            // Fails harmlessly once the class is registered.
            RegisterClassExW(&wc);
            let ex: WINDOW_EX_STYLE = WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT;
            let hwnd = CreateWindowExW(
                ex,
                class,
                w!("reo"),
                WS_POPUP,
                monitor.rect.left,
                monitor.rect.top,
                monitor.width(),
                monitor.height(),
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Ok(Self(hwnd))
        }
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        // SAFETY: the window was created on this thread by `new`.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}
