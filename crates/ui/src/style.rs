//! The style table: everything a theme sets, read by every widget.
//!
//! The default is reo's default theme, the timing slab chosen with
//! `/prototype` on #64: a dark slab of rows in Bahnschrift SemiCondensed with
//! tabular figures. `reo-app` reads a driver's theme file into it, and falls
//! back to this default while no theme file has been read.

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

    /// Whether dark text reads better on it than light: its luma, from the
    /// channels as stored, is above 0.7.
    pub fn is_light(self) -> bool {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b > 0.7
    }

    /// The same colour with its alpha multiplied by `opacity`.
    pub const fn fade(self, opacity: f32) -> Self {
        Self {
            a: self.a * opacity,
            ..self
        }
    }
}

/// The typeface every widget's text uses.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    /// The family name, as DirectWrite knows it. Text is drawn in
    /// Segoe UI when it isn't installed.
    pub family: String,
    /// `1..=999`: 100 is thin, 400 regular, 600 semibold and 900 black.
    pub weight: u16,
    /// DirectWrite's stretch, `1..=9`; 4 is semi-condensed, 5 normal.
    pub stretch: u8,
    /// The main text size, in device-independent pixels.
    pub size: f32,
    /// The size of small text: headers, chips and tags.
    pub small_size: f32,
    /// The size of secondary figures, such as a rating.
    pub secondary_size: f32,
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
    /// Space between two columns.
    pub column_spacing: f32,
    pub corner_radius: f32,
    /// The class bar on a row's left edge.
    pub class_bar: f32,
    /// The bar that takes the class bar's place on the driver's own row. Rows'
    /// first column starts after it.
    pub driver_bar: f32,
    /// How far a text's shadow sits below and right of the text.
    pub shadow_offset: f32,
    /// The height of a chip or tag in a row, such as the licence or `PIT`.
    pub chip_height: f32,
    pub chip_radius: f32,
    /// Column widths. The name takes whatever is left.
    pub class_position_width: f32,
    pub number_width: f32,
    pub license_width: f32,
    pub rating_width: f32,
    pub time_width: f32,
    /// The `PIT` tag at the end of a car's name.
    pub pit_tag_width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub background: Rgba,
    /// The line under a header.
    pub header_rule: Rgba,
    /// Laid over every other row.
    pub row_alternate: Rgba,
    pub text: Rgba,
    /// Secondary text, such as a class position.
    pub muted: Rgba,
    /// Text on a dark coloured chip.
    pub chip_text: Rgba,
    /// Text on a light coloured chip, such as a yellow licence.
    pub chip_text_on_light: Rgba,
    /// Every text's shadow.
    pub shadow: Rgba,
    /// The band behind the driver's own row.
    pub driver_band: Rgba,
    /// The bar on the driver's own row, in place of the class bar.
    pub driver_bar: Rgba,
    /// A car lapping the driver.
    pub lapping: Rgba,
    /// A car the driver is lapping.
    pub lapped: Rgba,
    /// How opaque a car's row is drawn while it is in the pits, `0.0..=1.0`.
    pub pit_opacity: f32,
}

/// One of Relative's columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelativeColumn {
    ClassPosition,
    /// The car number, in the class colour.
    Number,
    /// The driver's name, which takes whatever width the others leave.
    Name,
    /// The licence chip.
    License,
    Rating,
    Time,
}

/// What a theme sets for Relative alone.
#[derive(Clone, Debug, PartialEq)]
pub struct RelativeStyle {
    /// The columns, left to right.
    pub columns: Vec<RelativeColumn>,
}

/// A theme's values, as every widget reads them.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub font: Font,
    pub metrics: Metrics,
    pub colors: Colors,
    pub relative: RelativeStyle,
}

impl Default for Style {
    /// The timing slab (#64's prototype, variant A) in Race Engineer Overlays
    /// identity 1.0's colours: a carbon slab with ice text and alloy secondary
    /// figures, and the driver's row marked in lime (the identity's pulse).
    fn default() -> Self {
        Self {
            font: Font {
                family: "Bahnschrift".into(),
                weight: 600,
                stretch: 4,
                size: 15.0,
                small_size: 11.0,
                secondary_size: 13.0,
                tabular_figures: true,
            },
            metrics: Metrics {
                width: 352.0,
                header_height: 20.0,
                row_height: 25.0,
                pad_x: 8.0,
                column_spacing: 8.0,
                corner_radius: 4.0,
                class_bar: 3.0,
                driver_bar: 4.0,
                shadow_offset: 1.0,
                chip_height: 15.0,
                chip_radius: 2.0,
                class_position_width: 20.0,
                number_width: 30.0,
                license_width: 44.0,
                rating_width: 34.0,
                time_width: 38.0,
                pit_tag_width: 26.0,
            },
            colors: Colors {
                background: Rgba::hex(0x090F15).alpha(0.94),
                header_rule: Rgba::hex(0xFFFFFF).alpha(0.08),
                row_alternate: Rgba::hex(0xFFFFFF).alpha(0.03),
                text: Rgba::hex(0xF4F8FC),
                muted: Rgba::hex(0xB8C6D2),
                chip_text: Rgba::hex(0xFFFFFF),
                chip_text_on_light: Rgba::hex(0x090F15),
                shadow: Rgba::hex(0x000000).alpha(0.7),
                driver_band: Rgba::hex(0xD1FF38).alpha(0.14),
                driver_bar: Rgba::hex(0xD1FF38),
                lapping: Rgba::hex(0xFF897A),
                lapped: Rgba::hex(0x78C8FF),
                pit_opacity: 0.68,
            },
            relative: RelativeStyle {
                columns: vec![
                    RelativeColumn::ClassPosition,
                    RelativeColumn::Number,
                    RelativeColumn::Name,
                    RelativeColumn::License,
                    RelativeColumn::Rating,
                    RelativeColumn::Time,
                ],
            },
        }
    }
}
