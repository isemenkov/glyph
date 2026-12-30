//! The comments not sent yet, a JSON file per project in the state dir.
//! The last ones given for a project are written, whatever order the
//! workers run in, and once more by the quit when none did.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use glyph_editor::SavedComment;
use log::warn;
use serde::{Deserialize, Serialize};

use crate::session::{key_in, write_atomic};

const VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Kept {
    version: u32,
    #[serde(with = "glyph_editor::path_text::serde")]
    root: PathBuf,
    comments: Vec<SavedComment>,
}

#[derive(Debug, Default)]
struct Latest {
    comments: Vec<SavedComment>,
    written: bool,
}

#[derive(Debug, Clone, Default)]
pub(super) struct CommentStore {
    dir: Option<PathBuf>,
    latest: Arc<Mutex<BTreeMap<PathBuf, Latest>>>,
}

impl CommentStore {
    pub(super) fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            latest: Arc::default(),
        }
    }

    /// Those kept for the project at `root`; ones given in this run and
    /// not written yet count.
    pub(super) fn read(&self, root: &Path) -> Result<Vec<SavedComment>, String> {
        let latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(latest) = latest.get(root) {
            return Ok(latest.comments.clone());
        }
        let Some(file) = self.file(root) else {
            return Ok(Vec::new());
        };
        let bytes = match fs::read(&file) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(format!("{}: {err}", file.display())),
        };
        let kept: Kept =
            serde_json::from_slice(&bytes).map_err(|err| format!("{}: {err}", file.display()))?;
        if kept.version != VERSION || kept.root != root {
            return Err(format!(
                "{} is of another version or project",
                file.display()
            ));
        }
        Ok(kept.comments)
    }

    /// Notes what `write` is to write.
    pub(super) fn keep(&self, root: PathBuf, comments: Vec<SavedComment>) {
        let mut latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        latest.insert(
            root,
            Latest {
                comments,
                written: false,
            },
        );
    }

    /// Writes the comments kept last for `root`, if they are not yet.
    pub(super) fn write(&self, root: &Path) -> Result<(), String> {
        let mut latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(latest) = latest.get_mut(root).filter(|latest| !latest.written) else {
            return Ok(());
        };
        let file = self
            .file(root)
            .ok_or_else(|| "there is no state directory".to_owned())?;
        let done = if latest.comments.is_empty() {
            match fs::remove_file(&file) {
                Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
                _ => Ok(()),
            }
        } else {
            let kept = Kept {
                version: VERSION,
                root: root.to_path_buf(),
                comments: latest.comments.clone(),
            };
            let bytes = serde_json::to_vec_pretty(&kept).map_err(|err| err.to_string())?;
            write_atomic(&file, &bytes)
        };
        done.map_err(|err| format!("{}: {err}", file.display()))?;
        latest.written = true;
        Ok(())
    }

    /// Writes what no worker wrote.
    pub(super) fn finish(&self) {
        let roots: Vec<PathBuf> = {
            let latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
            latest.keys().cloned().collect()
        };
        for root in roots {
            if let Err(message) = self.write(&root) {
                warn!("cannot keep the comments: {message}");
            }
        }
    }

    fn file(&self, root: &Path) -> Option<PathBuf> {
        let name = format!("{}.json", key_in(None, root));
        self.dir.as_ref().map(|dir| dir.join(name))
    }
}

#[cfg(test)]
mod tests {
    use glyph_editor::{CommentKind, CommentOn, SavedPlace};

    use super::*;
    use crate::test_dir::TestDir;

    fn comment(text: &str) -> SavedComment {
        SavedComment {
            kind: CommentKind::Question,
            on: CommentOn::Lines,
            path: Some(PathBuf::from("/w/a\u{e9}.rs")),
            text: text.to_owned(),
            quote: "let a = 1;".to_owned(),
            lines: 3..4,
            place: Some(SavedPlace {
                lines: 3..4,
                text: "let a = 2;".to_owned(),
                around: None,
            }),
        }
    }

    fn store(dir: &TestDir) -> CommentStore {
        CommentStore::new(Some(dir.path().join("comments")))
    }

    #[test]
    fn comments_come_back_in_the_next_run() {
        let dir = TestDir::new("comments");
        let (root, other) = (Path::new("/w"), Path::new("/v"));
        let comments = vec![comment("one\ntwo"), comment("three")];
        let first = store(&dir);
        assert_eq!(first.read(root), Ok(Vec::new()));
        first.keep(root.to_path_buf(), comments.clone());
        assert_eq!(first.read(root), Ok(comments.clone()));
        assert_eq!(store(&dir).read(root), Ok(Vec::new()));
        assert_eq!(first.write(root), Ok(()));
        assert_eq!(store(&dir).read(root), Ok(comments));
        assert_eq!(store(&dir).read(other), Ok(Vec::new()));
    }

    #[test]
    fn the_last_ones_given_are_written_and_none_leave_no_file() {
        let dir = TestDir::new("comments-last");
        let root = Path::new("/w");
        let first = store(&dir);
        first.keep(root.to_path_buf(), vec![comment("old")]);
        first.keep(root.to_path_buf(), vec![comment("new")]);
        first.finish();
        assert_eq!(store(&dir).read(root), Ok(vec![comment("new")]));
        first.keep(root.to_path_buf(), Vec::new());
        first.finish();
        let left = fs::read_dir(dir.path().join("comments")).map(Iterator::count);
        assert_eq!(left.ok(), Some(0));
    }

    #[test]
    fn a_broken_file_is_told_and_stays() {
        let dir = TestDir::new("comments-broken");
        let root = Path::new("/w");
        let store = store(&dir);
        let file = store.file(root).unwrap_or_default();
        fs::create_dir_all(dir.path().join("comments")).unwrap_or_else(|err| panic!("{err}"));
        fs::write(&file, "nonsense").unwrap_or_else(|err| panic!("{err}"));
        assert!(store.read(root).is_err());
        assert_eq!(store.write(root), Ok(()));
        assert_eq!(fs::read_to_string(&file).unwrap_or_default(), "nonsense");
    }

    #[test]
    fn without_a_state_dir_nothing_is_kept_and_it_is_told() {
        let store = CommentStore::default();
        let root = Path::new("/w");
        assert_eq!(store.read(root), Ok(Vec::new()));
        store.keep(root.to_path_buf(), vec![comment("a")]);
        assert!(store.write(root).is_err());
    }
}
