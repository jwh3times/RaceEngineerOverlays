//! The driver's settings folder, `%APPDATA%\reo\`, and the files in it: the
//! layout and the theme, each read again when it changes.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use reo_ui::Style;

use crate::changes::{self, Stamp};
use crate::layout::{self, Layout};
use crate::theme;

/// The driver's settings folder, created if missing.
pub fn folder() -> Result<PathBuf> {
    let appdata = std::env::var_os("APPDATA").context("APPDATA is not set")?;
    let folder = PathBuf::from(appdata).join("reo");
    fs::create_dir_all(&folder).with_context(|| format!("creating {}", folder.display()))?;
    Ok(folder)
}

/// The settings file `name` in `folder`, written from `default` first if it
/// is missing.
pub fn file(folder: &Path, name: &str, default: &str) -> Result<PathBuf> {
    let path = folder.join(name);
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => {
            use std::io::Write as _;
            if let Err(e) = file.write_all(default.as_bytes()) {
                // A part-written copy would read as a broken file.
                drop(file);
                let _ = fs::remove_file(&path);
                return Err(e).with_context(|| format!("writing {}", path.display()));
            }
            eprintln!("reo-app: wrote the default {name} to {}", path.display());
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e).with_context(|| format!("creating {}", path.display())),
    }
    Ok(path)
}

/// The layout and the theme files in the driver's settings folder.
pub struct Files {
    /// `None` when it can't be had, which leaves its default in use.
    pub layout: Option<PathBuf>,
    pub theme: Option<PathBuf>,
}

impl Files {
    /// Each file in the settings folder, copied from the shipped default
    /// first if missing. One that can't be had is logged.
    pub fn find() -> Self {
        let folder = folder();
        let find = |name, default| {
            let path = folder
                .as_ref()
                .map_err(|e| anyhow::anyhow!("{e:#}"))
                .and_then(|f| file(f, name, default));
            path.inspect_err(|e| eprintln!("reo-app: {e:#}; using the default {name}"))
                .ok()
        };
        Self {
            layout: find(layout::FILE, layout::DEFAULT),
            theme: find(theme::FILE, theme::DEFAULT),
        }
    }

    /// The files that could be had.
    pub fn paths(&self) -> impl Iterator<Item = PathBuf> {
        [&self.layout, &self.theme].into_iter().flatten().cloned()
    }
}

/// A settings file read at start and again whenever asked and it has
/// changed, which keeps the last value it read well when it can't be read or
/// parsed.
pub struct Setting<T> {
    /// `None` when the settings folder couldn't be had: the default is used.
    path: Option<PathBuf>,
    /// What it holds, for the log: "layout" or "theme".
    what: &'static str,
    parse: fn(&str) -> Result<T>,
    default: fn() -> T,
    /// Whether a value has been given yet.
    given: bool,
    /// The file's stamp when it was last read, well or not.
    read_at: Option<Stamp>,
}

impl<T> Setting<T> {
    pub fn new(
        path: Option<PathBuf>,
        what: &'static str,
        parse: fn(&str) -> Result<T>,
        default: fn() -> T,
    ) -> Self {
        Self {
            path,
            what,
            parse,
            default,
            given: false,
            read_at: None,
        }
    }

    /// The file's value, when it can be read and parsed. When it can't, the
    /// reason is logged, and the answer is `None`, to keep the last value
    /// given; before any was given, it is the default. A file unchanged since
    /// it was last read isn't read again: the answer is `None`.
    pub fn load(&mut self) -> Option<T> {
        if let Some(path) = &self.path {
            let now = changes::stamp(path);
            if self.given && self.read_at == Some(now) {
                return None;
            }
            self.read_at = Some(now);
        }
        let value = match self.path.as_deref().map(|path| read(path, self.parse)) {
            Some(Ok(value)) => value,
            Some(Err(e)) => {
                eprintln!("reo-app: {e:#}");
                if self.given {
                    eprintln!("reo-app: keeping the last good {}", self.what);
                    return None;
                }
                eprintln!("reo-app: using the default {} until it is fixed", self.what);
                (self.default)()
            }
            None if self.given => return None,
            None => (self.default)(),
        };
        self.given = true;
        Some(value)
    }
}

/// The file at `path`, read and parsed; an error names the file.
fn read<T>(path: &Path, parse: fn(&str) -> Result<T>) -> Result<T> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    parse(&text).with_context(|| format!("in {}", path.display()))
}

/// The layout file at `path`, or the shipped default.
pub fn layout(path: Option<PathBuf>) -> Setting<Layout> {
    Setting::new(
        path,
        "layout",
        |text| Ok(layout::parse(text)?),
        || layout::parse(layout::DEFAULT).expect("the shipped default layout parses"),
    )
}

/// The theme file at `path`, or the built-in default theme.
pub fn theme(path: Option<PathBuf>) -> Setting<Style> {
    Setting::new(
        path,
        "theme",
        |text| Ok(theme::parse(text)?),
        Style::default,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("reo-app-settings-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A setting holding a number, "default" being 0.
    fn number(path: Option<PathBuf>) -> Setting<i32> {
        Setting::new(path, "number", |t| Ok(t.trim().parse::<i32>()?), || 0)
    }

    #[test]
    fn a_missing_settings_file_is_written_from_the_default_and_then_kept() {
        let dir = scratch("first-run");
        let path = file(&dir, "theme.toml", "default\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "default\n");
        fs::write(&path, "the driver's own\n").unwrap();
        file(&dir, "theme.toml", "default\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "the driver's own\n");
    }

    #[test]
    fn a_broken_file_keeps_the_last_good_value_until_it_is_fixed() {
        let dir = scratch("last-good");
        let path = dir.join("number.txt");
        let mut setting = number(Some(path.clone()));
        fs::write(&path, "1").unwrap();
        assert_eq!(setting.load(), Some(1));
        fs::write(&path, "one").unwrap();
        assert_eq!(setting.load(), None, "broken: the last good one stays");
        fs::remove_file(&path).unwrap();
        assert_eq!(setting.load(), None, "gone: the last good one stays");
        fs::write(&path, "2").unwrap();
        assert_eq!(setting.load(), Some(2), "fixed");
    }

    /// A setting whose value is the number of times its file has been
    /// parsed, well or not; a file that isn't a number doesn't parse.
    fn counted(path: PathBuf) -> Setting<usize> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static PARSED: AtomicUsize = AtomicUsize::new(0);
        Setting::new(
            Some(path),
            "count",
            |t| {
                let parses = PARSED.fetch_add(1, Ordering::Relaxed) + 1;
                t.parse::<i32>()?;
                Ok(parses)
            },
            || 0,
        )
    }

    #[test]
    fn a_file_is_read_again_only_once_it_has_changed() {
        let dir = scratch("unchanged");
        let path = dir.join("number.txt");
        fs::write(&path, "1").unwrap();
        let mut setting = counted(path.clone());
        assert_eq!(setting.load(), Some(1));
        assert_eq!(
            setting.load(),
            None,
            "unchanged: not read, and what it gave stays"
        );
        fs::write(&path, "22").unwrap();
        assert_eq!(setting.load(), Some(2), "changed: read");
        fs::write(&path, "x").unwrap();
        assert_eq!(setting.load(), None, "broken");
        assert_eq!(setting.load(), None, "still broken, and not read again");
        fs::write(&path, "333").unwrap();
        assert_eq!(
            setting.load(),
            Some(4),
            "fixed: the fourth parse, the broken file having been parsed once"
        );
    }

    #[test]
    fn with_no_good_file_ever_read_the_default_is_used_once() {
        let dir = scratch("default");
        let path = dir.join("number.txt");
        fs::write(&path, "one").unwrap();
        let mut setting = number(Some(path.clone()));
        assert_eq!(setting.load(), Some(0), "broken at start: the default");
        assert_eq!(setting.load(), None, "then kept");
        let mut setting = number(None);
        assert_eq!(setting.load(), Some(0), "no settings folder: the default");
        assert_eq!(setting.load(), None);
    }

    #[test]
    fn a_settings_error_names_the_file_and_says_why_once() {
        let dir = scratch("message");
        let path = dir.join(theme::FILE);
        fs::write(&path, "version = 1\nfamily = \n").unwrap();
        let e = read(&path, |text| Ok(theme::parse(text)?)).unwrap_err();
        let message = format!("{e:#}");
        assert!(
            message.starts_with(&format!("in {}: ", path.display())),
            "{message}"
        );
        assert_eq!(
            message.matches("string values must be quoted").count(),
            1,
            "{message}"
        );
    }

    #[test]
    fn a_broken_layout_keeps_the_last_good_one() {
        let dir = scratch("layout");
        let path = file(&dir, layout::FILE, layout::DEFAULT).unwrap();
        let mut setting = layout(Some(path.clone()));
        let shipped = layout::parse(layout::DEFAULT).unwrap();
        assert_eq!(setting.load(), Some(shipped));

        let moved = layout::DEFAULT.replace("anchor = \"bottom\"", "anchor = \"top\"");
        assert_ne!(moved, layout::DEFAULT, "the default anchors at the bottom");
        fs::write(&path, &moved).unwrap();
        let top = setting.load().expect("a good layout is read");
        assert_eq!(top, layout::parse(&moved).unwrap());

        fs::write(&path, "version = 2\n").unwrap();
        assert_eq!(
            setting.load(),
            None,
            "an unknown version: the last good one stays"
        );
        fs::write(&path, "version = 1\n[[widget]\n").unwrap();
        assert_eq!(setting.load(), None, "bad syntax: the last good one stays");
    }

    #[test]
    fn a_broken_theme_keeps_the_last_good_one_and_with_none_the_default_is_used() {
        let dir = scratch("theme");
        let path = dir.join(theme::FILE);
        fs::write(&path, "version = 1\n").unwrap();
        let mut setting = theme(Some(path.clone()));
        assert_eq!(
            setting.load(),
            Some(Style::default()),
            "never good: the default"
        );

        // A colour the default uses nowhere, so the read can't be the default.
        assert!(!theme::DEFAULT.contains("#C040FF"));
        let custom = theme::DEFAULT.replace("text = \"#F4F8FC\"", "text = \"#C040FF\"");
        assert_ne!(custom, theme::DEFAULT, "the default sets the text colour");
        fs::write(&path, &custom).unwrap();
        let good = setting.load().expect("a good theme is read");
        assert_eq!(good.colors.text, reo_ui::Rgba::hex(0xC040FF));
        assert_ne!(good, Style::default(), "the custom theme, not the default");

        fs::write(&path, theme::DEFAULT.replace("version = 1", "version = 9")).unwrap();
        assert_eq!(
            setting.load(),
            None,
            "an unknown version: the last good one stays"
        );

        let mut setting = theme(Some(dir.join("missing.toml")));
        assert_eq!(
            setting.load(),
            Some(Style::default()),
            "no file: the default"
        );
    }
}
