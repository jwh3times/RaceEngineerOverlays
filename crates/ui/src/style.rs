//! The style table: everything a theme sets, read by every widget.
//!
//! The default is reo's default theme, the timing slab chosen with
//! `/prototype` on #64: a dark slab of rows in Bahnschrift SemiCondensed with
//! tabular figures. For now it is built in; the theme file arrives with #87.

/// A colour with straight (not premultiplied) alpha, each channel `0.0..=1.0`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    /// An opaque colour from `0xRRGGBB`.
    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            b: (rgb & 0xFF) as f32 / 255.0,
            a: 1.0,
        }
    }

    /// The same colour at alpha `a`.
    pub const fn alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }
}

/// The typeface every widget's text uses.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    /// The family name, as DirectWrite knows it.
    pub family: String,
    /// `100..=900`; 600 is semibold.
    pub weight: u16,
    /// DirectWrite's stretch, `1..=9`; 4 is semi-condensed, 5 normal.
    pub stretch: u8,
    /// The main text size, in device-independent pixels.
    pub size: f32,
    /// The size of small text: headers and secondary columns.
    pub small_size: f32,
    /// Whether digits are drawn tabular (all the same width), so columns of
    /// numbers line up and don't shift as they change.
    pub tabular_figures: bool,
}

/// Sizes, in device-independent pixels at 100 % scaling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub width: f32,
    pub header_height: f32,
    pub row_height: f32,
    /// Space between the slab's edge and its first and last columns.
    pub pad_x: f32,
    pub corner_radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub background: Rgba,
    pub text: Rgba,
    /// Secondary text, such as a class position.
    pub muted: Rgba,
    /// The band behind the driver's own row.
    pub driver_band: Rgba,
}

/// A theme's values, as every widget reads them.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub font: Font,
    pub metrics: Metrics,
    pub colors: Colors,
}

impl Default for Style {
    /// The timing slab (#64's prototype, variant A), with the amber aligned to
    /// the brand accent.
    fn default() -> Self {
        Self {
            font: Font {
                family: "Bahnschrift".into(),
                weight: 600,
                stretch: 4,
                size: 15.0,
                small_size: 12.0,
                tabular_figures: true,
            },
            metrics: Metrics {
                width: 352.0,
                header_height: 20.0,
                row_height: 25.0,
                pad_x: 8.0,
                corner_radius: 4.0,
            },
            colors: Colors {
                background: Rgba::hex(0x0C0E12).alpha(0.82),
                text: Rgba::hex(0xE8EAED),
                muted: Rgba::hex(0x8A9099),
                driver_band: Rgba::hex(0xFFB020).alpha(0.22),
            },
        }
    }
}
