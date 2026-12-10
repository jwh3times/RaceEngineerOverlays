//! The driver's settings folder, `%APPDATA%\reo\`, and the layout in it.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::layout::{self, Layout};

/// The layout file's name in the settings folder.
const LAYOUT_FILE: &str = "layout.toml";

/// The driver's settings folder, created if missing.
pub fn folder() -> Result<PathBuf> {
    let appdata = std::env::var_os("APPDATA").context("APPDATA is not set")?;
    let folder = PathBuf::from(appdata).join("reo");
    fs::create_dir_all(&folder).with_context(|| format!("creating {}", folder.display()))?;
    Ok(folder)
}

/// The driver's layout file in `folder`, copied from the shipped default
/// first if it is missing.
pub fn layout_file(folder: &Path) -> Result<PathBuf> {
    let path = folder.join(LAYOUT_FILE);
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => {
            use std::io::Write as _;
            if let Err(e) = file.write_all(layout::DEFAULT.as_bytes()) {
                // A part-written copy would read as a broken layout.
                drop(file);
                let _ = fs::remove_file(&path);
                return Err(e).with_context(|| format!("writing {}", path.display()));
            }
            eprintln!("reo-app: wrote the default layout to {}", path.display());
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e).with_context(|| format!("creating {}", path.display())),
    }
    Ok(path)
}

/// Reads and parses the layout at `path`.
pub fn read_layout(path: &Path) -> Result<Layout> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    layout::parse(&text).with_context(|| format!("in {}", path.display()))
}
