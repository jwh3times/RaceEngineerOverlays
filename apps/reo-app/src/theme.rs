//! The theme file: how every widget looks, as the style table's values.
//!
//! It is hand-edited TOML with a `version` field, provisional until edit mode
//! settles the format. The shipped default is `data/theme.toml`, embedded here
//! as [`DEFAULT`]; it holds the same values as `Style::default()`, which is
//! the fallback when no theme file has ever been read.

use reo_ui::{Colors, Font, Metrics, RelativeColumn, RelativeStyle, Rgba, Style};
use serde::Deserialize;

use crate::versioned;

/// The shipped default theme.
pub const DEFAULT: &str = include_str!("../../../data/theme.toml");

/// The theme file's name in the settings folder.
pub const FILE: &str = "theme.toml";

/// The theme format this reo reads.
const VERSION: i64 = 1;

/// The largest size a theme may set, in device-independent pixels: wider
/// than any monitor, and far short of overflowing a surface's size.
const SIZE_MAX: f32 = 4096.0;

/// Why a theme was rejected.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    File(#[from] versioned::Error),
    #[error("`{setting}`: {message}")]
    Setting {
        setting: &'static str,
        message: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[allow(dead_code)] // Checked before the rest is read.
    version: i64,
    font: FontFile,
    metrics: MetricsFile,
    colors: ColorsFile,
    relative: RelativeFile,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FontFile {
    family: String,
    weight: u16,
    stretch: u8,
    size: f32,
    small_size: f32,
    secondary_size: f32,
    tabular_figures: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MetricsFile {
    width: f32,
    header_height: f32,
    row_height: f32,
    pad_x: f32,
    column_spacing: f32,
    corner_radius: f32,
    class_bar: f32,
    driver_bar: f32,
    shadow_offset: f32,
    chip_height: f32,
    chip_radius: f32,
    class_position_width: f32,
    number_width: f32,
    license_width: f32,
    rating_width: f32,
    time_width: f32,
    pit_tag_width: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ColorsFile {
    background: ColorFile,
    header_rule: ColorFile,
    row_alternate: ColorFile,
    text: ColorFile,
    muted: ColorFile,
    chip_text: ColorFile,
    chip_text_on_light: ColorFile,
    shadow: ColorFile,
    driver_band: ColorFile,
    driver_bar: ColorFile,
    lapping: ColorFile,
    lapped: ColorFile,
    pit_opacity: f32,
}

/// `"#RRGGBB"`, or `{ rgb = "#RRGGBB", alpha = 0.5 }`.
#[derive(Deserialize)]
#[serde(untagged)]
enum ColorFile {
    Opaque(String),
    Translucent(TranslucentFile),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TranslucentFile {
    rgb: String,
    alpha: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RelativeFile {
    columns: Vec<ColumnFile>,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum ColumnFile {
    ClassPosition,
    Number,
    Name,
    License,
    Rating,
    Time,
}

impl From<ColumnFile> for RelativeColumn {
    fn from(c: ColumnFile) -> Self {
        match c {
            ColumnFile::ClassPosition => RelativeColumn::ClassPosition,
            ColumnFile::Number => RelativeColumn::Number,
            ColumnFile::Name => RelativeColumn::Name,
            ColumnFile::License => RelativeColumn::License,
            ColumnFile::Rating => RelativeColumn::Rating,
            ColumnFile::Time => RelativeColumn::Time,
        }
    }
}

/// Parses a theme file's text.
pub fn parse(text: &str) -> Result<Style, Error> {
    let file: File = versioned::parse(text, VERSION)?;
    Ok(Style {
        font: font(file.font)?,
        metrics: metrics(file.metrics)?,
        colors: colors(file.colors)?,
        relative: relative(file.relative)?,
    })
}

fn invalid(setting: &'static str, message: impl Into<String>) -> Error {
    Error::Setting {
        setting,
        message: message.into(),
    }
}

fn font(f: FontFile) -> Result<Font, Error> {
    if f.family.trim().is_empty() {
        return Err(invalid("font.family", "it is empty"));
    }
    if !(1..=999).contains(&f.weight) {
        return Err(invalid("font.weight", "it runs from 1 to 999"));
    }
    if !(1..=9).contains(&f.stretch) {
        return Err(invalid("font.stretch", "it runs from 1 to 9"));
    }
    Ok(Font {
        family: f.family.trim().to_owned(),
        weight: f.weight,
        stretch: f.stretch,
        size: size("font.size", f.size, true)?,
        small_size: size("font.small_size", f.small_size, true)?,
        secondary_size: size("font.secondary_size", f.secondary_size, true)?,
        tabular_figures: f.tabular_figures,
    })
}

/// `value`, a size from 0 (or above 0, when `positive`) to [`SIZE_MAX`].
fn size(setting: &'static str, value: f32, positive: bool) -> Result<f32, Error> {
    let low_ok = if positive { value > 0.0 } else { value >= 0.0 };
    if low_ok && value <= SIZE_MAX {
        Ok(value)
    } else {
        let low = if positive { "above 0" } else { "from 0" };
        Err(invalid(
            setting,
            format!("it must be {low} to {SIZE_MAX}, not {value}"),
        ))
    }
}

fn metrics(m: MetricsFile) -> Result<Metrics, Error> {
    let may_be_zero = |setting, value| size(setting, value, false);
    Ok(Metrics {
        width: size("metrics.width", m.width, true)?,
        header_height: size("metrics.header_height", m.header_height, true)?,
        row_height: size("metrics.row_height", m.row_height, true)?,
        pad_x: may_be_zero("metrics.pad_x", m.pad_x)?,
        column_spacing: may_be_zero("metrics.column_spacing", m.column_spacing)?,
        corner_radius: may_be_zero("metrics.corner_radius", m.corner_radius)?,
        class_bar: may_be_zero("metrics.class_bar", m.class_bar)?,
        driver_bar: may_be_zero("metrics.driver_bar", m.driver_bar)?,
        shadow_offset: may_be_zero("metrics.shadow_offset", m.shadow_offset)?,
        chip_height: may_be_zero("metrics.chip_height", m.chip_height)?,
        chip_radius: may_be_zero("metrics.chip_radius", m.chip_radius)?,
        class_position_width: may_be_zero("metrics.class_position_width", m.class_position_width)?,
        number_width: may_be_zero("metrics.number_width", m.number_width)?,
        license_width: may_be_zero("metrics.license_width", m.license_width)?,
        rating_width: may_be_zero("metrics.rating_width", m.rating_width)?,
        time_width: may_be_zero("metrics.time_width", m.time_width)?,
        pit_tag_width: may_be_zero("metrics.pit_tag_width", m.pit_tag_width)?,
    })
}

/// `value`, a fraction from 0 to 1.
fn fraction(setting: &'static str, value: f32) -> Result<f32, Error> {
    if (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(
            setting,
            format!("it must be from 0 to 1, not {value}"),
        ))
    }
}

fn color(setting: &'static str, c: ColorFile) -> Result<Rgba, Error> {
    let (rgb, alpha) = match c {
        ColorFile::Opaque(rgb) => (rgb, 1.0),
        ColorFile::Translucent(t) => (t.rgb, fraction(setting, t.alpha)?),
    };
    let hex = rgb
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| invalid(setting, format!("{rgb:?} is not a colour like \"#FFB020\"")))?;
    let value = u32::from_str_radix(hex, 16).expect("six hex digits");
    Ok(Rgba::hex(value).alpha(alpha))
}

fn colors(c: ColorsFile) -> Result<Colors, Error> {
    Ok(Colors {
        background: color("colors.background", c.background)?,
        header_rule: color("colors.header_rule", c.header_rule)?,
        row_alternate: color("colors.row_alternate", c.row_alternate)?,
        text: color("colors.text", c.text)?,
        muted: color("colors.muted", c.muted)?,
        chip_text: color("colors.chip_text", c.chip_text)?,
        chip_text_on_light: color("colors.chip_text_on_light", c.chip_text_on_light)?,
        shadow: color("colors.shadow", c.shadow)?,
        driver_band: color("colors.driver_band", c.driver_band)?,
        driver_bar: color("colors.driver_bar", c.driver_bar)?,
        lapping: color("colors.lapping", c.lapping)?,
        lapped: color("colors.lapped", c.lapped)?,
        pit_opacity: fraction("colors.pit_opacity", c.pit_opacity)?,
    })
}

fn relative(r: RelativeFile) -> Result<RelativeStyle, Error> {
    for (i, c) in r.columns.iter().enumerate() {
        if r.columns[..i].contains(c) {
            return Err(invalid(
                "relative.columns",
                "each column may be listed once",
            ));
        }
    }
    Ok(RelativeStyle {
        columns: r.columns.into_iter().map(Into::into).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_default_is_the_built_in_theme() {
        assert_eq!(
            parse(DEFAULT).expect("the default parses"),
            Style::default()
        );
    }

    /// The shipped default with its line starting `key =` replaced by `line`.
    fn default_with(key: &str, line: &str) -> String {
        let prefix = format!("{key} =");
        let mut found = false;
        let text: Vec<&str> = DEFAULT
            .lines()
            .map(|l| {
                if l.starts_with(&prefix) {
                    found = true;
                    line
                } else {
                    l
                }
            })
            .collect();
        assert!(found, "the default sets {key}");
        text.join("\n")
    }

    #[test]
    fn a_theme_sets_each_value() {
        let style = parse(&default_with("background", "background = \"#102030\"")).unwrap();
        assert_eq!(style.colors.background, Rgba::hex(0x102030));
        let style = parse(&default_with(
            "lapped",
            "lapped = { rgb = \"#abcdef\", alpha = 0.5 }",
        ))
        .unwrap();
        assert_eq!(style.colors.lapped, Rgba::hex(0xABCDEF).alpha(0.5));
        let style = parse(&default_with("row_height", "row_height = 30.5")).unwrap();
        assert_eq!(style.metrics.row_height, 30.5);
        let style = parse(&default_with("family", "family = \" Segoe UI \"")).unwrap();
        assert_eq!(style.font.family, "Segoe UI");
        let style = parse(&default_with("columns", "columns = [\"time\", \"name\"]")).unwrap();
        assert_eq!(
            style.relative.columns,
            vec![RelativeColumn::Time, RelativeColumn::Name]
        );
    }

    #[test]
    fn a_theme_from_another_version_is_rejected() {
        let e = parse(&default_with("version", "version = 2")).unwrap_err();
        assert!(
            matches!(
                e,
                Error::File(versioned::Error::UnknownVersion { found: 2, reads: 1 })
            ),
            "{e:?}"
        );
        let e = parse(&default_with("version", "")).unwrap_err();
        assert!(
            matches!(e, Error::File(versioned::Error::NoVersion)),
            "{e:?}"
        );
    }

    #[test]
    fn bad_syntax_a_missing_or_misspelt_setting_or_a_wrong_type_is_rejected() {
        for (key, line) in [
            ("size", "size = "),
            ("size", ""),
            ("size", "sise = 15"),
            ("size", "size = \"15\""),
            ("text", "text = 0xE8EAED"),
            (
                "background",
                "background = { rgb = \"#0C0E12\", opacity = 0.8 }",
            ),
            ("columns", "columns = [\"position\"]"),
        ] {
            let e = parse(&default_with(key, line)).unwrap_err();
            assert!(
                matches!(e, Error::File(versioned::Error::Syntax(_))),
                "{line:?}: {e:?}"
            );
        }
    }

    #[test]
    fn an_out_of_range_value_is_rejected_naming_its_setting() {
        for (key, line, setting) in [
            ("family", "family = \"  \"", "font.family"),
            ("weight", "weight = 0", "font.weight"),
            ("weight", "weight = 1000", "font.weight"),
            ("stretch", "stretch = 0", "font.stretch"),
            ("stretch", "stretch = 10", "font.stretch"),
            ("size", "size = 0", "font.size"),
            ("small_size", "small_size = nan", "font.small_size"),
            ("width", "width = 4097", "metrics.width"),
            ("row_height", "row_height = inf", "metrics.row_height"),
            ("pad_x", "pad_x = -1", "metrics.pad_x"),
            ("text", "text = \"E8EAED\"", "colors.text"),
            ("text", "text = \"#E8EAE\"", "colors.text"),
            ("text", "text = \"#E8EAEG\"", "colors.text"),
            ("text", "text = \"#+8EAED\"", "colors.text"),
            (
                "shadow",
                "shadow = { rgb = \"#000000\", alpha = 1.5 }",
                "colors.shadow",
            ),
            ("pit_opacity", "pit_opacity = -0.1", "colors.pit_opacity"),
            (
                "columns",
                "columns = [\"name\", \"time\", \"name\"]",
                "relative.columns",
            ),
            (
                "columns",
                "columns = [\"time\", \"time\"]",
                "relative.columns",
            ),
        ] {
            match parse(&default_with(key, line)) {
                Err(Error::Setting { setting: s, .. }) => assert_eq!(s, setting, "{line:?}"),
                other => panic!("{line:?}: {other:?}"),
            }
        }
    }

    #[test]
    fn values_at_their_limits_are_accepted() {
        for (key, line) in [
            ("weight", "weight = 1"),
            ("weight", "weight = 999"),
            ("stretch", "stretch = 1"),
            ("stretch", "stretch = 9"),
            ("width", "width = 4096"),
            ("pad_x", "pad_x = 0"),
            ("shadow", "shadow = { rgb = \"#000000\", alpha = 0 }"),
            ("pit_opacity", "pit_opacity = 1"),
            ("columns", "columns = []"),
        ] {
            assert!(parse(&default_with(key, line)).is_ok(), "{line:?}");
        }
    }
}
