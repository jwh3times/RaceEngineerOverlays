//! Noticing that a settings file changed: each file's stamp, polled.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// When a file was last written, and its length: a save changes one or both.
/// `None` while the file can't be read.
pub type Stamp = Option<(SystemTime, u64)>;

/// `path`'s stamp now.
pub fn stamp(path: &Path) -> Stamp {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// Notices when files change, by polling their stamps. A change is reported
/// once the file has stayed the same for a poll, so a save made in several
/// writes is read once it is whole.
pub struct Changes {
    files: Vec<Watched>,
}

struct Watched {
    path: PathBuf,
    /// The stamp last reported, or seen at the start.
    seen: Stamp,
    /// A new stamp, waiting to stay the same for one more poll.
    settling: Option<Stamp>,
}

impl Changes {
    pub fn new(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        let files = paths
            .into_iter()
            .map(|path| Watched {
                seen: stamp(&path),
                settling: None,
                path,
            })
            .collect();
        Self { files }
    }

    /// Whether any file has changed and settled since the last poll that
    /// said so, or since the start.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        for f in &mut self.files {
            let now = stamp(&f.path);
            if now == f.seen {
                f.settling = None;
            } else if f.settling == Some(now) {
                f.seen = now;
                f.settling = None;
                changed = true;
            } else {
                f.settling = Some(now);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("reo-app-changes-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_change_is_reported_once_the_file_has_settled() {
        let dir = scratch("settled");
        let a = dir.join("a.toml");
        let b = dir.join("b.toml");
        fs::write(&a, "1").unwrap();
        fs::write(&b, "1").unwrap();
        let mut changes = Changes::new([a.clone(), b.clone()]);
        assert!(!changes.poll(), "nothing changed");

        fs::write(&a, "22").unwrap();
        assert!(!changes.poll(), "just written: settling");
        assert!(changes.poll(), "unchanged for a poll: reported");
        assert!(!changes.poll(), "reported once");

        // A save in two writes, a poll between them.
        fs::write(&b, "333").unwrap();
        assert!(!changes.poll());
        fs::write(&b, "4444").unwrap();
        assert!(!changes.poll(), "still being written");
        assert!(changes.poll());

        fs::remove_file(&a).unwrap();
        assert!(!changes.poll());
        assert!(changes.poll(), "a file going is a change");
        fs::write(&a, "1").unwrap();
        assert!(!changes.poll());
        assert!(changes.poll(), "and so is one coming back");
    }

    #[test]
    fn a_change_and_back_before_it_settles_is_no_change() {
        let dir = scratch("back");
        let a = dir.join("a.toml");
        fs::write(&a, "1").unwrap();
        let mut changes = Changes::new([a.clone()]);
        let before = stamp(&a);
        fs::write(&a, "22").unwrap();
        assert!(!changes.poll());
        // Put the stamp back as it was, as an editor's undo-and-save can.
        let (modified, _) = before.unwrap();
        fs::write(&a, "1").unwrap();
        fs::File::options()
            .write(true)
            .open(&a)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert!(!changes.poll(), "the file is as it was");
        assert!(!changes.poll());
    }
}
