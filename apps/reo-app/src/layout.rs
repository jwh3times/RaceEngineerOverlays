//! The layout file: which widgets reo draws and where each sits.
//!
//! It is hand-edited TOML with a `version` field, provisional until edit mode
//! settles the format. The shipped default is `data/layout.toml`, embedded
//! here as [`DEFAULT`].

use reo_overlay::place::{Anchor, MonitorName, Place};
use serde::Deserialize;

/// The shipped default layout.
pub const DEFAULT: &str = include_str!("../../../data/layout.toml");

/// The layout format this reo reads.
const VERSION: i64 = 1;

/// How many cars Relative shows on each side of the driver unless the layout
/// says otherwise.
const RELATIVE_EACH_SIDE: usize = 3;

/// The most a layout may ask Relative to show on each side.
const RELATIVE_EACH_SIDE_MAX: usize = 20;

/// The farthest an offset may move a widget, in device-independent pixels:
/// past any monitor, but far short of overflowing a pixel coordinate.
const OFFSET_MAX: f32 = 16384.0;

/// A parsed layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub widgets: Vec<Entry>,
}

/// One widget in the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: Kind,
    pub place: Place,
}

/// What a widget is, with its own settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Relative { each_side: usize },
}

/// Why a layout was rejected.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Syntax(#[from] toml::de::Error),
    #[error("the layout has no `version`")]
    NoVersion,
    #[error("layout version {0} is not one this reo reads (it reads version {VERSION})")]
    UnknownVersion(i64),
    #[error("widget {index}: {message}")]
    Widget { index: usize, message: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[allow(dead_code)] // Checked before the rest is read.
    version: i64,
    #[serde(default)]
    widget: Vec<WidgetFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WidgetFile {
    kind: KindFile,
    monitor: String,
    anchor: AnchorFile,
    #[serde(default)]
    offset: [f32; 2],
    #[serde(default = "one")]
    scale: f32,
    each_side: Option<usize>,
}

fn one() -> f32 {
    1.0
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum KindFile {
    Relative,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum AnchorFile {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[serde(alias = "center")]
    Centre,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl From<AnchorFile> for Anchor {
    fn from(a: AnchorFile) -> Self {
        match a {
            AnchorFile::TopLeft => Anchor::TopLeft,
            AnchorFile::Top => Anchor::Top,
            AnchorFile::TopRight => Anchor::TopRight,
            AnchorFile::Left => Anchor::Left,
            AnchorFile::Centre => Anchor::Centre,
            AnchorFile::Right => Anchor::Right,
            AnchorFile::BottomLeft => Anchor::BottomLeft,
            AnchorFile::Bottom => Anchor::Bottom,
            AnchorFile::BottomRight => Anchor::BottomRight,
        }
    }
}

/// Parses a layout file's text.
pub fn parse(text: &str) -> Result<Layout, Error> {
    // The version is read first, so a file from another reo is reported as
    // that rather than as whatever its fields would fail on.
    let table: toml::Table = text.parse()?;
    match table.get("version") {
        None => return Err(Error::NoVersion),
        Some(toml::Value::Integer(VERSION)) => {}
        Some(toml::Value::Integer(v)) => return Err(Error::UnknownVersion(*v)),
        Some(_) => return Err(Error::NoVersion),
    }
    let file: File = table.try_into()?;
    let widgets = file
        .widget
        .into_iter()
        .enumerate()
        .map(|(index, w)| entry(w).map_err(|message| Error::Widget { index, message }))
        .collect::<Result<_, _>>()?;
    Ok(Layout { widgets })
}

fn entry(w: WidgetFile) -> Result<Entry, String> {
    if !(w.scale.is_finite() && w.scale > 0.0) {
        return Err(format!("`scale` must be above 0, not {}", w.scale));
    }
    if !w.offset.iter().all(|o| o.abs() <= OFFSET_MAX) {
        return Err(format!(
            "`offset` must be two numbers from -{OFFSET_MAX} to {OFFSET_MAX}"
        ));
    }
    let monitor = match w.monitor.trim() {
        "" => return Err("`monitor` is empty".into()),
        m if m.eq_ignore_ascii_case("primary") => MonitorName::Primary,
        m => MonitorName::Path(m.to_owned()),
    };
    let kind = match w.kind {
        KindFile::Relative => {
            let each_side = w.each_side.unwrap_or(RELATIVE_EACH_SIDE);
            if each_side > RELATIVE_EACH_SIDE_MAX {
                return Err(format!(
                    "`each_side` is at most {RELATIVE_EACH_SIDE_MAX}, not {each_side}"
                ));
            }
            Kind::Relative { each_side }
        }
    };
    Ok(Entry {
        kind,
        place: Place {
            monitor,
            anchor: w.anchor.into(),
            offset: w.offset,
            scale: w.scale,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_default_places_relative_on_the_primary_monitor() {
        let layout = parse(DEFAULT).expect("the default parses");
        assert_eq!(
            layout.widgets,
            vec![Entry {
                kind: Kind::Relative { each_side: 3 },
                place: Place {
                    monitor: MonitorName::Primary,
                    anchor: Anchor::Bottom,
                    offset: [-216.0, -160.0],
                    scale: 1.0,
                },
            }]
        );
    }

    #[test]
    fn a_layout_from_another_version_is_rejected() {
        let e = parse("version = 2\n[[widget]]\nkind = \"standings\"\n").unwrap_err();
        assert!(matches!(e, Error::UnknownVersion(2)), "{e:?}");
        let e = parse("[[widget]]\nkind = \"relative\"\n").unwrap_err();
        assert!(matches!(e, Error::NoVersion), "{e:?}");
        let e = parse("version = \"1\"\n").unwrap_err();
        assert!(matches!(e, Error::NoVersion), "{e:?}");
    }

    #[test]
    fn bad_syntax_is_rejected() {
        let e = parse("version = 1\n[[widget]\nkind = relative\n").unwrap_err();
        assert!(matches!(e, Error::Syntax(_)), "{e:?}");
    }

    /// A widget with `line` added after a valid kind, monitor and anchor.
    fn widget_with(line: &str) -> String {
        format!(
            "version = 1\n[[widget]]\nkind = \"relative\"\nmonitor = \"primary\"\n\
             anchor = \"top\"\n{line}\n"
        )
    }

    #[test]
    fn a_misspelt_or_out_of_range_setting_is_rejected() {
        for line in ["ofset = [0, 0]", "anchor2 = \"left\""] {
            let e = parse(&widget_with(line)).unwrap_err();
            assert!(matches!(e, Error::Syntax(_)), "{line}: {e:?}");
        }
        for line in [
            "scale = 0.0",
            "scale = -1.0",
            "scale = inf",
            "each_side = 21",
            "offset = [0, 16385]",
            "offset = [-1e30, 0]",
            "offset = [nan, 0]",
        ] {
            let e = parse(&widget_with(line)).unwrap_err();
            assert!(matches!(e, Error::Widget { index: 0, .. }), "{line}: {e:?}");
        }
        let bad_anchor = "version = 1\n[[widget]]\nkind = \"relative\"\n\
                          monitor = \"primary\"\nanchor = \"middle\"\n";
        assert!(matches!(parse(bad_anchor), Err(Error::Syntax(_))));
        for monitor in ["\"\"", "\"   \""] {
            let text = format!(
                "version = 1\n[[widget]]\nkind = \"relative\"\nmonitor = {monitor}\n\
                 anchor = \"top\"\n"
            );
            let e = parse(&text).unwrap_err();
            assert!(
                matches!(e, Error::Widget { index: 0, .. }),
                "{monitor}: {e:?}"
            );
        }
    }

    #[test]
    fn settings_at_their_limits_are_accepted() {
        let layout = parse(&widget_with("each_side = 20\noffset = [-16384, 16384]")).unwrap();
        let w = &layout.widgets[0];
        assert_eq!(w.kind, Kind::Relative { each_side: 20 });
        assert_eq!(w.place.offset, [-16384.0, 16384.0]);
    }

    #[test]
    fn primary_is_read_whatever_its_case_and_padding() {
        for monitor in ["Primary", "PRIMARY", " primary "] {
            let text = format!(
                "version = 1\n[[widget]]\nkind = \"relative\"\nmonitor = \"{monitor}\"\n\
                 anchor = \"top\"\n"
            );
            let layout = parse(&text).unwrap();
            assert_eq!(
                layout.widgets[0].place.monitor,
                MonitorName::Primary,
                "{monitor:?}"
            );
        }
    }

    #[test]
    fn a_widget_names_its_monitor_by_device_path_and_defaults_the_rest() {
        let text = "version = 1\n[[widget]]\nkind = \"relative\"\n\
                    monitor = '\\\\?\\DISPLAY#GSM5B7F#5&1a2b3c&0&UID4354'\n\
                    anchor = \"center\"\n";
        let layout = parse(text).unwrap();
        assert_eq!(
            layout.widgets,
            vec![Entry {
                kind: Kind::Relative { each_side: 3 },
                place: Place {
                    monitor: MonitorName::Path("\\\\?\\DISPLAY#GSM5B7F#5&1a2b3c&0&UID4354".into()),
                    anchor: Anchor::Centre,
                    offset: [0.0, 0.0],
                    scale: 1.0,
                },
            }]
        );
    }
}
