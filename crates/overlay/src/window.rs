//! Monitors, the click-through windows the surfaces are composed into, and
//! the hidden window that hears about display changes.

use std::cell::Cell;

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{
    COLORREF, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, LWA_ALPHA, MONITORINFOF_PRIMARY,
    RegisterClassExW, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes, ShowWindow, WINDOW_EX_STYLE,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{BOOL, w};

use crate::place::{Monitor, PixelRect};
use crate::runtime::Result;

thread_local! {
    /// Set by this thread's windows when the displays change: a monitor
    /// added or removed, or a resolution or scaling change.
    static DISPLAYS_CHANGED: Cell<bool> = const { Cell::new(false) };
}

/// Whether the displays changed since the last call, as heard by the windows
/// on the calling thread.
pub fn displays_changed() -> bool {
    DISPLAYS_CHANGED.with(|c| c.replace(false))
}

/// The connected monitors, in Windows' order. A monitor is named by its
/// device path from the display configuration, or by its GDI device name
/// (`\\.\DISPLAY1`) when the configuration has no path for it. The calling
/// thread must be per-monitor DPI aware for the rectangles to be in physical
/// pixels.
pub fn monitors() -> Vec<Monitor> {
    let paths = device_paths();
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only pushes to `handles`, which outlives the call.
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut handles as *mut Vec<HMONITOR> as isize),
        )
    };
    handles
        .into_iter()
        .filter_map(|h| {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            // SAFETY: `info` is a MONITORINFOEXW whose size says so, which
            // GetMonitorInfoW fills through its MONITORINFO head.
            let ok = unsafe { GetMonitorInfoW(h, &mut info as *mut _ as *mut MONITORINFO) };
            if !ok.as_bool() {
                return None;
            }
            let gdi = wide(&info.szDevice);
            let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
            // SAFETY: plain query into valid locals.
            let _ = unsafe { GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
            let r = info.monitorInfo.rcMonitor;
            let path = paths
                .iter()
                .find(|(source, _)| source.eq_ignore_ascii_case(&gdi))
                .map_or(gdi, |(_, target)| target.clone());
            Some(Monitor {
                path,
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                rect: PixelRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top),
                scale: dpi_x as f32 / 96.0,
            })
        })
        .collect()
}

unsafe extern "system" fn collect(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    // SAFETY: `monitors` passes a pointer to its live Vec as `data`.
    let handles = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    handles.push(h);
    true.into()
}

/// Each active display path's GDI source name and its monitor's device path.
/// A spanned or cloned source has several; the first is kept.
fn device_paths() -> Vec<(String, String)> {
    let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = Vec::new();
    let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = Vec::new();
    // The configuration can change between sizing and querying; try again.
    for _ in 0..3 {
        let (mut n_paths, mut n_modes) = (0u32, 0u32);
        // SAFETY: out-parameters are valid locals.
        let sized = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n_paths, &mut n_modes)
        };
        if sized != ERROR_SUCCESS {
            return Vec::new();
        }
        paths.resize(n_paths as usize, Default::default());
        modes.resize(n_modes as usize, Default::default());
        // SAFETY: the arrays hold the counts passed with them.
        let got = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut n_paths,
                paths.as_mut_ptr(),
                &mut n_modes,
                modes.as_mut_ptr(),
                None,
            )
        };
        if got == ERROR_SUCCESS {
            paths.truncate(n_paths as usize);
            break;
        }
        paths.clear();
        if got != ERROR_INSUFFICIENT_BUFFER {
            break;
        }
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for p in &paths {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        source.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
        source.header.adapterId = p.sourceInfo.adapterId;
        source.header.id = p.sourceInfo.id;
        let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
        target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
        target.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
        target.header.adapterId = p.targetInfo.adapterId;
        target.header.id = p.targetInfo.id;
        // SAFETY: each packet's header gives its own type and size.
        let (s, t) = unsafe {
            (
                DisplayConfigGetDeviceInfo(&mut source.header),
                DisplayConfigGetDeviceInfo(&mut target.header),
            )
        };
        if s != 0 || t != 0 {
            continue;
        }
        let gdi = wide(&source.viewGdiDeviceName);
        let path = wide(&target.monitorDevicePath);
        if path.is_empty() || out.iter().any(|(g, _)| *g == gdi) {
            continue;
        }
        out.push((gdi, path));
    }
    out
}

/// A NUL-terminated UTF-16 buffer as a string.
fn wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_DISPLAYCHANGE || m == WM_DPICHANGED {
        DISPLAYS_CHANGED.with(|c| c.set(true));
    }
    // SAFETY: forwarding the window's own message.
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// A window on this thread, destroyed when dropped.
pub struct Window(pub HWND);

impl Window {
    /// A topmost, click-through, never-activated window covering `monitor`,
    /// with no redirection surface: only what DirectComposition composes into
    /// it shows.
    pub fn overlay(monitor: &Monitor) -> Result<Self> {
        let ex: WINDOW_EX_STYLE = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_LAYERED
            | WS_EX_TRANSPARENT;
        let r = monitor.rect;
        let window = Self::create(ex, r)?;
        // SAFETY: the window was just created on this thread.
        unsafe {
            SetLayeredWindowAttributes(window.0, COLORREF(0), 255, LWA_ALPHA)?;
            let _ = ShowWindow(window.0, SW_SHOWNOACTIVATE);
        }
        Ok(window)
    }

    /// A hidden window that is never shown. As a top-level window it still
    /// gets the display-change broadcast, so the runtime hears of a monitor
    /// returning while no surface is up.
    pub fn listener() -> Result<Self> {
        Self::create(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            PixelRect::new(0, 0, 0, 0),
        )
    }

    fn create(ex: WINDOW_EX_STYLE, r: PixelRect) -> Result<Self> {
        // SAFETY: window class registration and creation on this thread, with
        // a window procedure that only notes display changes and forwards to
        // the default one.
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
            let hwnd = CreateWindowExW(
                ex,
                class,
                w!("reo"),
                WS_POPUP,
                r.x,
                r.y,
                r.width,
                r.height,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            Ok(Self(hwnd))
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the window was created on this thread by `create`.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}
