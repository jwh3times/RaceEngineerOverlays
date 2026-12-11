//! Drawing with Direct2D and DirectWrite: the [`Gpu`] that owns the devices,
//! the [`Canvas`] a widget draws on, and [`Offscreen`] for drawing in tests.
//!
//! Every Direct2D object here belongs to the thread that made its [`Gpu`];
//! none of them is `Send`.

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_MAP_OPTIONS_READ,
    D2D1_ROUNDED_RECT, D2D1CreateFactory, ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
    IDWriteTextLayout, IDWriteTypography,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};
use windows::core::{BOOL, Interface, PCWSTR, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::{Rect, Rgba, Size, Style};

pub type Result<T> = windows::core::Result<T>;

/// The font family text is drawn in when the style's isn't installed.
/// DirectWrite would pick a fallback on its own; naming one here makes the
/// result deterministic, and lets the switch be logged.
const FALLBACK_FAMILY: &str = "Segoe UI";

/// A widget: it builds what it will draw from the data it is given, and draws
/// it on a [`Canvas`]. `D` is whatever the app feeds its widgets each tick.
pub trait Widget<D> {
    /// Brings the widget up to `data`. Returns whether what it draws changed.
    fn update(&mut self, data: &D) -> bool;

    /// Whether it has anything to show. A widget that hasn't is not drawn.
    fn visible(&self) -> bool;

    /// The box it draws within, in device-independent pixels at scale 1. It
    /// draws from the box's top-left, and may leave part of it empty.
    fn size(&self, style: &Style) -> Size;

    /// Draws what it shows, from `(0, 0)` in its own box.
    fn draw(&self, canvas: &mut Canvas<'_>) -> Result<()>;
}

/// How text sits in its box, across. Down, it is always centred.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Leading,
    Center,
    Trailing,
}

/// How a piece of text is drawn, besides its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Text {
    /// In device-independent pixels.
    pub size: f32,
    pub align: Align,
}

/// A cached text format: one per size and alignment in use.
struct Format {
    size_bits: u32,
    align: Align,
    format: IDWriteTextFormat,
}

/// How many laid-out texts a [`Gpu`] keeps: room for every cell of several
/// widgets on several surfaces, and the values they last showed.
const TEXT_CACHE_CAPACITY: usize = 512;

/// What a text is laid out for, besides the text itself.
#[derive(Clone, Copy, PartialEq)]
struct TextKey {
    size_bits: u32,
    align: Align,
    width_bits: u32,
    height_bits: u32,
}

impl TextKey {
    fn new(text: Text, r: Rect) -> Self {
        Self {
            size_bits: text.size.to_bits(),
            align: text.align,
            width_bits: r.width.to_bits(),
            height_bits: r.height.to_bits(),
        }
    }
}

/// A text laid out for one box: one per cell of a widget. DirectWrite
/// allocates natively for every layout, so a redraw that shows the same text
/// in the same boxes makes none.
struct CachedText {
    text: Vec<u16>,
    key: TextKey,
    layout: IDWriteTextLayout,
    /// When it was last drawn, by [`Gpu::draws`].
    drawn: u64,
}

/// The Direct3D, Direct2D and DirectWrite devices one thread draws with, and
/// the resources its canvases reuse.
pub struct Gpu {
    d3d: ID3D11Device,
    ctx: ID2D1DeviceContext,
    dwrite: IDWriteFactory,
    brush: ID2D1SolidColorBrush,
    /// Turns on tabular figures for a text layout.
    tabular: IDWriteTypography,
    formats: Vec<Format>,
    /// The font the cached formats were made for.
    formats_for: Option<crate::Font>,
    /// The font's family name, NUL-terminated UTF-16.
    family: Vec<u16>,
    /// The text being drawn, as UTF-16.
    wide: Vec<u16>,
    /// Laid-out texts, up to [`TEXT_CACHE_CAPACITY`]; when full, a new one
    /// takes the place of the one drawn longest ago.
    texts: Vec<CachedText>,
    /// Text layouts made since the devices were.
    layouts_made: u64,
    /// Counts texts drawn.
    draws: u64,
}

impl Gpu {
    /// Devices on the system's default graphics adapter.
    pub fn hardware() -> Result<Self> {
        Self::new(D3D_DRIVER_TYPE_HARDWARE)
    }

    /// Devices on WARP, Direct3D's software rasterizer: no graphics adapter
    /// needed, for tests.
    pub fn warp() -> Result<Self> {
        Self::new(D3D_DRIVER_TYPE_WARP)
    }

    fn new(driver: D3D_DRIVER_TYPE) -> Result<Self> {
        // SAFETY: COM object creation; every out-parameter is a valid local.
        unsafe {
            let mut d3d: Option<ID3D11Device> = None;
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )?;
            let d3d = d3d.ok_or_else(windows::core::Error::empty)?;
            let dxgi: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let ctx = factory
                .CreateDevice(&dxgi)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let brush = ctx.CreateSolidColorBrush(&color(Rgba::default()), None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let tabular = dwrite.CreateTypography()?;
            tabular.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
            Ok(Self {
                d3d,
                ctx,
                dwrite,
                brush,
                tabular,
                formats: Vec::new(),
                formats_for: None,
                family: Vec::new(),
                wide: Vec::with_capacity(64),
                texts: Vec::with_capacity(TEXT_CACHE_CAPACITY),
                layouts_made: 0,
                draws: 0,
            })
        }
    }

    pub fn d3d(&self) -> &ID3D11Device {
        &self.d3d
    }

    /// A target to draw into from a DXGI surface, such as a swap chain's
    /// buffer.
    pub fn target_for(&self, surface: &IDXGISurface) -> Result<ID2D1Bitmap1> {
        let props = bitmap_props(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
        // SAFETY: a plain Direct2D call; `props` lives across it.
        unsafe { self.ctx.CreateBitmapFromDxgiSurface(surface, Some(&props)) }
    }

    /// Starts drawing into `target`, cleared to transparent, in `style`. The
    /// canvas draws at `(0, 0)` and scale 1 until [`Canvas::place`].
    pub fn begin<'a>(&'a mut self, target: &ID2D1Bitmap1, style: &'a Style) -> Canvas<'a> {
        if self.formats_for.as_ref() != Some(&style.font) {
            self.formats.clear();
            self.texts.clear();
            set_wide(&mut self.family, &style.font.family);
            if !self.installed() {
                eprintln!(
                    "reo-ui: the font {:?} isn't installed; drawing in {FALLBACK_FAMILY}",
                    style.font.family
                );
                set_wide(&mut self.family, FALLBACK_FAMILY);
            }
            self.formats_for = Some(style.font.clone());
        }
        // SAFETY: the device context belongs to this thread, and `target` is
        // one of its bitmaps.
        unsafe {
            self.ctx.SetTarget(target);
            self.ctx.BeginDraw();
            self.ctx.SetTransform(&Matrix3x2::identity());
            self.ctx.Clear(Some(&color(Rgba::default())));
        }
        Canvas {
            gpu: self,
            style,
            ended: false,
        }
    }

    /// The font family text is drawn in: the style's, or Segoe UI when the
    /// style's isn't installed.
    pub fn font_family(&self) -> String {
        let end = self.family.len().saturating_sub(1);
        String::from_utf16_lossy(&self.family[..end])
    }

    /// Whether `self.family` is installed. When the system's fonts can't be
    /// read, it is taken to be, and DirectWrite falls back on its own.
    fn installed(&self) -> bool {
        let mut fonts: Option<IDWriteFontCollection> = None;
        let mut index = 0;
        let mut exists = BOOL(1);
        // SAFETY: plain DirectWrite calls; the out-parameters are locals, and
        // `self.family` is NUL-terminated and outlives the call that reads it.
        let found = unsafe {
            self.dwrite
                .GetSystemFontCollection(&mut fonts, false)
                .and_then(|()| {
                    fonts
                        .ok_or_else(windows::core::Error::empty)?
                        .FindFamilyName(PCWSTR(self.family.as_ptr()), &mut index, &mut exists)
                })
        };
        found.is_err() || exists.as_bool()
    }

    /// `self.wide` laid out for a box the size of `r`: the cached layout if
    /// there is one, or a new one, cached.
    fn layout(&mut self, text: Text, r: Rect, tabular: bool) -> Result<IDWriteTextLayout> {
        self.draws += 1;
        let draws = self.draws;
        let key = TextKey::new(text, r);
        if let Some(c) = self
            .texts
            .iter_mut()
            .find(|c| c.key == key && c.text == self.wide)
        {
            c.drawn = draws;
            return Ok(c.layout.clone());
        }
        let format = self.format(text)?;
        self.layouts_made += 1;
        // SAFETY: plain DirectWrite calls on this thread.
        let layout = unsafe {
            let layout = self
                .dwrite
                .CreateTextLayout(&self.wide, &format, r.width, r.height)?;
            if tabular {
                let all = DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: self.wide.len() as u32,
                };
                layout.SetTypography(&self.tabular, all)?;
            }
            layout
        };
        if self.texts.len() < TEXT_CACHE_CAPACITY {
            self.texts.push(CachedText {
                text: self.wide.clone(),
                key,
                layout: layout.clone(),
                drawn: draws,
            });
        } else if let Some(oldest) = self.texts.iter_mut().min_by_key(|c| c.drawn) {
            // Its buffer is reused for the new text.
            oldest.text.clear();
            oldest.text.extend_from_slice(&self.wide);
            oldest.key = key;
            oldest.layout = layout.clone();
            oldest.drawn = draws;
        }
        Ok(layout)
    }

    /// The text format for `text` in the current font, made on first use.
    fn format(&mut self, text: Text) -> Result<IDWriteTextFormat> {
        let size_bits = text.size.to_bits();
        if let Some(f) = self
            .formats
            .iter()
            .find(|f| f.size_bits == size_bits && f.align == text.align)
        {
            return Ok(f.format.clone());
        }
        let font = self
            .formats_for
            .as_ref()
            .expect("formats are only asked for between begin and end");
        // SAFETY: plain DirectWrite calls; `self.family` is NUL-terminated and
        // outlives the call that reads it.
        let format = unsafe {
            let format = self.dwrite.CreateTextFormat(
                PCWSTR(self.family.as_ptr()),
                None::<&IDWriteFontCollection>,
                DWRITE_FONT_WEIGHT(i32::from(font.weight)),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH(i32::from(font.stretch)),
                text.size,
                w!("en-us"),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            format.SetTextAlignment(text_alignment(text.align))?;
            let ellipsis = self.dwrite.CreateEllipsisTrimmingSign(&format)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            format.SetTrimming(&trimming, &ellipsis)?;
            format
        };
        self.formats.push(Format {
            size_bits,
            align: text.align,
            format: format.clone(),
        });
        Ok(format)
    }
}

/// One drawing pass into a target. Ends the pass when dropped, if
/// [`Canvas::end`] wasn't called.
pub struct Canvas<'a> {
    gpu: &'a mut Gpu,
    style: &'a Style,
    ended: bool,
}

impl<'a> Canvas<'a> {
    /// The style this pass draws in. It outlives the borrow of the canvas, so
    /// a widget can read it while it draws.
    pub fn style(&self) -> &'a Style {
        self.style
    }

    /// Draws what follows with its origin at `(x, y)` in the target's pixels,
    /// at `scale` (the monitor's scaling times the widget's own).
    pub fn place(&mut self, x: f32, y: f32, scale: f32) {
        let m = Matrix3x2 {
            m11: scale,
            m12: 0.0,
            m21: 0.0,
            m22: scale,
            m31: x,
            m32: y,
        };
        // SAFETY: the device context is mid-draw on its own thread.
        unsafe { self.gpu.ctx.SetTransform(&m) };
    }

    pub fn fill_rect(&mut self, r: Rect, c: Rgba) {
        // SAFETY: the device context and brush are mid-draw on their thread.
        unsafe {
            self.gpu.brush.SetColor(&color(c));
            self.gpu.ctx.FillRectangle(&rect(r), &self.gpu.brush);
        }
    }

    pub fn fill_rounded_rect(&mut self, r: Rect, radius: f32, c: Rgba) {
        let rr = D2D1_ROUNDED_RECT {
            rect: rect(r),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: the device context and brush are mid-draw on their thread.
        unsafe {
            self.gpu.brush.SetColor(&color(c));
            self.gpu.ctx.FillRoundedRectangle(&rr, &self.gpu.brush);
        }
    }

    /// Draws the outline of `r`, `width` thick, centred on its edge.
    pub fn stroke_rounded_rect(&mut self, r: Rect, radius: f32, width: f32, c: Rgba) {
        let rr = D2D1_ROUNDED_RECT {
            rect: rect(r),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: the device context and brush are mid-draw on their thread.
        unsafe {
            self.gpu.brush.SetColor(&color(c));
            self.gpu
                .ctx
                .DrawRoundedRectangle(&rr, &self.gpu.brush, width, None);
        }
    }

    /// Draws `s` on one line in `r`, cut short with an ellipsis if it doesn't
    /// fit. Empty text draws nothing.
    pub fn text(&mut self, s: &str, r: Rect, text: Text, c: Rgba) -> Result<()> {
        if s.is_empty() {
            return Ok(());
        }
        let gpu = &mut *self.gpu;
        gpu.wide.clear();
        gpu.wide.extend(s.encode_utf16());
        let layout = gpu.layout(text, r, self.style.font.tabular_figures)?;
        // SAFETY: plain Direct2D calls on this thread; the device context is
        // mid-draw.
        unsafe {
            gpu.brush.SetColor(&color(c));
            gpu.ctx.DrawTextLayout(
                Vector2 { x: r.x, y: r.y },
                &layout,
                &gpu.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        Ok(())
    }

    /// Finishes the pass. Direct2D reports here any error from the drawing.
    pub fn end(mut self) -> Result<()> {
        self.ended = true;
        // SAFETY: ends the pass `Gpu::begin` started on this thread.
        unsafe { self.gpu.ctx.EndDraw(None, None) }
    }
}

impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        if !self.ended {
            // SAFETY: ends the pass `Gpu::begin` started on this thread.
            let _ = unsafe { self.gpu.ctx.EndDraw(None, None) };
        }
    }
}

/// A target in memory, drawn on WARP, that can be read back: for drawing a
/// widget in a test.
pub struct Offscreen {
    gpu: Gpu,
    target: ID2D1Bitmap1,
    readback: ID2D1Bitmap1,
    width: u32,
    height: u32,
}

impl Offscreen {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        let gpu = Gpu::warp()?;
        let size = D2D_SIZE_U { width, height };
        let target_props =
            bitmap_props(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
        let read_props =
            bitmap_props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
        // SAFETY: plain Direct2D calls; the properties live across them.
        let (target, readback) = unsafe {
            (
                gpu.ctx.CreateBitmap(size, None, 0, &target_props)?,
                gpu.ctx.CreateBitmap(size, None, 0, &read_props)?,
            )
        };
        Ok(Self {
            gpu,
            target,
            readback,
            width,
            height,
        })
    }

    /// Draws one pass with `draw`, after clearing to transparent.
    pub fn draw(
        &mut self,
        style: &Style,
        draw: impl FnOnce(&mut Canvas<'_>) -> Result<()>,
    ) -> Result<()> {
        let mut canvas = self.gpu.begin(&self.target, style);
        draw(&mut canvas)?;
        canvas.end()
    }

    /// Every pixel as premultiplied `[r, g, b, a]`, row by row.
    pub fn pixels(&self) -> Result<Vec<[u8; 4]>> {
        let mut out = Vec::with_capacity((self.width * self.height) as usize);
        // SAFETY: the read-back bitmap is CPU-readable and mapped only here;
        // each row read stays within `pitch * height` bytes of the mapping.
        unsafe {
            self.readback.CopyFromBitmap(None, &self.target, None)?;
            let map = self.readback.Map(D2D1_MAP_OPTIONS_READ)?;
            for y in 0..self.height {
                let row = map.bits.add((y * map.pitch) as usize);
                for x in 0..self.width as usize {
                    let p = row.add(x * 4);
                    // Stored as BGRA.
                    out.push([*p.add(2), *p.add(1), *p, *p.add(3)]);
                }
            }
            self.readback.Unmap()?;
        }
        Ok(out)
    }

    /// Text layouts made since it was.
    pub fn text_layouts_made(&self) -> u64 {
        self.gpu.layouts_made
    }

    /// The font family the last pass drew its text in.
    pub fn font_family(&self) -> String {
        self.gpu.font_family()
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }
}

fn bitmap_props(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: options,
        ..Default::default()
    }
}

/// Sets `wide` to `s` as NUL-terminated UTF-16.
fn set_wide(wide: &mut Vec<u16>, s: &str) {
    wide.clear();
    wide.extend(s.encode_utf16());
    wide.push(0);
}

fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn text_alignment(a: Align) -> DWRITE_TEXT_ALIGNMENT {
    match a {
        Align::Leading => DWRITE_TEXT_ALIGNMENT_LEADING,
        Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
        Align::Trailing => DWRITE_TEXT_ALIGNMENT_TRAILING,
    }
}
