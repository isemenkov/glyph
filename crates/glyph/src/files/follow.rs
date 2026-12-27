//! The files behind the open documents, watched so a change by another
//! program is seen while Glyph has the focus.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use glyph_editor::Editor;
use log::warn;

use crate::files::disk::Scope;
use crate::files::watch::{Changed, Dir, Filter, Spec, Watcher};

/// Symlinks followed from one file, as many as Linux follows.
const MAX_LINKS: usize = 40;

/// An open file, the key it is watched by.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FileKey(PathBuf);

// The watcher names a key it cannot watch by its `Debug` form.
impl fmt::Debug for FileKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the open file {}", self.0.display())
    }
}

/// The watches on the folders of the open files.
#[derive(Debug, Default)]
pub(crate) struct Followed {
    /// The path of each document that has one, in document order.
    open: Vec<PathBuf>,
    watcher: Option<Watcher<FileKey>>,
    tried: bool,
}

impl Followed {
    /// Watches the files opened and lets go of those closed or moved since
    /// the last call; `start` makes the watcher the first time one is
    /// needed.
    pub(crate) fn sync(
        &mut self,
        editor: &Editor,
        start: impl FnOnce() -> Option<Watcher<FileKey>>,
    ) {
        let paths = || editor.documents().filter_map(|(_, doc)| doc.path());
        if paths().eq(self.open.iter().map(PathBuf::as_path)) {
            return;
        }
        if !self.tried {
            self.tried = true;
            self.watcher = start();
        }
        let open: Vec<PathBuf> = paths().map(Path::to_path_buf).collect();
        let before = std::mem::replace(&mut self.open, open);
        let Some(watcher) = &self.watcher else {
            return;
        };
        let before: BTreeSet<&PathBuf> = before.iter().collect();
        let now: BTreeSet<&PathBuf> = self.open.iter().collect();
        for path in before.difference(&now) {
            watcher.unwatch(FileKey((*path).clone()));
        }
        for path in now.difference(&before) {
            follow(watcher, path);
        }
    }

    /// What to compare with the disk now. A change first renews the watch,
    /// since a folder or a symlink on the way may be another one now, and
    /// the file is compared once the new watch is there, so nothing written
    /// in between is missed.
    pub(crate) fn changed(&mut self, changed: Changed<FileKey>) -> Option<Scope> {
        match changed {
            Changed::Paths(FileKey(path), paths) => {
                if paths.is_empty() {
                    return Some(Scope::Paths(BTreeSet::from([path])));
                }
                if let Some(watcher) = &self.watcher
                    && self.open.contains(&path)
                {
                    follow(watcher, &path);
                }
            }
            Changed::Overflow => {
                if let Some(watcher) = &self.watcher {
                    for path in &self.open {
                        follow(watcher, path);
                    }
                }
            }
            Changed::Stopped => {
                if self.watcher.take().is_some() {
                    warn!("open files are no longer watched, changes on disk show on focus");
                }
            }
        }
        None
    }
}

/// Watches a file, and has it compared once the watch is there: it may have
/// changed since it was read.
fn follow(watcher: &Watcher<FileKey>, path: &Path) {
    let key = FileKey(path.to_path_buf());
    let file = path.to_path_buf();
    watcher.watch_made(key.clone(), move || spec(&file));
    watcher.announce(key);
}

/// The folder of `file`, and of each file it leads to when it is a symlink.
/// For a folder that is gone, the nearest one above it that is there, for
/// the name that brings it back.
fn spec(file: &Path) -> Spec {
    let mut dirs: Vec<Dir> = Vec::new();
    let mut names = BTreeSet::new();
    let mut file = file.to_path_buf();
    for _ in 0..=MAX_LINKS {
        let Some((dir, name)) = nearest(&file) else {
            break;
        };
        if !names.insert(name) {
            break;
        }
        if dirs.iter().all(|known| known.path != dir) {
            dirs.push(Dir {
                path: dir,
                recursive: false,
            });
        }
        let Ok(target) = fs::read_link(&file) else {
            break;
        };
        file = file.parent().map_or(target.clone(), |dir| dir.join(target));
    }
    Spec {
        dirs,
        filter: Filter::Only(names),
    }
}

/// The nearest folder above `file` that is there, its symlinks resolved,
/// and the path in it that leads to `file`.
fn nearest(file: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut below = file;
    while let Some(dir) = below.parent() {
        if let Ok(real) = fs::canonicalize(dir)
            && real.is_dir()
        {
            let path = real.join(below.file_name()?);
            return Some((real, path));
        }
        below = dir;
    }
    None
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::sync::{Arc, Mutex, mpsc};
    use std::thread;
    use std::time::{Duration, Instant};

    use glyph_core::Selection;
    use glyph_editor::{Invocation, Mode, Place, Request};

    use super::*;
    use crate::files::disk::{self, Disk};
    use crate::files::file::{self, ReadAs};
    use crate::files::watch::{DEBOUNCE, Sink};
    use crate::test_dir::TestDir;

    const WAIT: Duration = Duration::from_secs(3);

    /// An editor whose open files are followed, without the event loop.
    struct Setup {
        dir: TestDir,
        editor: Editor,
        disk: Disk,
        followed: Followed,
        received: mpsc::Receiver<Changed<FileKey>>,
    }

    impl Setup {
        fn new(contents: &str) -> Self {
            let dir = TestDir::new("follow");
            write(&dir.path().join("a.txt"), contents);
            Self::open(dir, "a.txt")
        }

        fn open(dir: TestDir, name: &str) -> Self {
            let (sender, received) = mpsc::channel();
            let sender = Mutex::new(sender);
            let sink: Sink<FileKey> = Arc::new(move |changed| {
                if let Ok(sender) = sender.lock() {
                    sender.send(changed).ok();
                }
            });
            let mut setup = Self {
                editor: Editor::with_builtin_commands(),
                disk: Disk::default(),
                followed: Followed::default(),
                received,
                dir,
            };
            setup.show(name);
            let (watcher, task) = Watcher::start(sink).unwrap_or_else(|err| panic!("{err}"));
            thread::spawn(move || smol::block_on(task));
            setup.followed.sync(&setup.editor, || Some(watcher));
            assert!(setup.compared());
            setup
        }

        fn path(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }

        fn show(&mut self, name: &str) {
            let path = self.path(name);
            let read = file::read(&path, ReadAs::Text);
            self.disk
                .opened(&mut self.editor, path, Place::Focused, read);
            self.editor.set_message("");
        }

        fn sync(&mut self) {
            self.followed.sync(&self.editor, || None);
        }

        /// Carries out what the watcher says until files were compared;
        /// false when nothing came.
        fn compared(&mut self) -> bool {
            while let Ok(changed) = self.received.recv_timeout(WAIT) {
                if let Some(scope) = self.followed.changed(changed) {
                    self.compare(&scope);
                    return true;
                }
            }
            false
        }

        fn compare(&mut self, scope: &Scope) {
            let results = disk::check(self.disk.checks_of(&self.editor, scope));
            let again = self.disk.checked(&mut self.editor, results);
            assert_eq!(again, Vec::<PathBuf>::new());
        }

        fn quiet(&self) -> bool {
            self.received.recv_timeout(DEBOUNCE * 3).is_err()
        }

        fn text(&self) -> String {
            self.editor.focused_document().text().to_string()
        }

        fn message(&self) -> &str {
            self.editor.message().unwrap_or_default()
        }
    }

    fn write(path: &Path, text: &str) {
        fs::write(path, text).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    }

    fn done<T>(result: std::io::Result<T>) -> T {
        result.unwrap_or_else(|err| panic!("{err}"))
    }

    #[test]
    fn a_file_written_in_place_or_renamed_over_shows() {
        let mut s = Setup::new("one\n");
        write(&s.path("a.txt"), "two\n");
        assert!(s.compared());
        assert_eq!(s.text(), "two\n");
        assert_eq!(s.message(), "a.txt reloaded");
        write(&s.path("new"), "three\n");
        done(fs::rename(s.path("new"), s.path("a.txt")));
        assert!(s.compared());
        assert_eq!(s.text(), "three\n");
        assert!(s.quiet());
    }

    #[test]
    fn a_file_deleted_and_made_again_shows() {
        let mut s = Setup::new("one\n");
        done(fs::remove_file(s.path("a.txt")));
        assert!(s.compared());
        assert_eq!(s.message(), "a.txt was deleted on disk");
        assert!(s.editor.focused_document().is_modified());
        write(&s.path("a.txt"), "two\n");
        assert!(s.compared());
        assert_eq!(s.text(), "two\n");
        assert!(!s.editor.focused_document().is_modified());
    }

    #[test]
    fn a_file_whose_folders_go_and_come_back_shows() {
        let dir = TestDir::new("follow");
        let inner = dir.path().join("x/y");
        done(fs::create_dir_all(&inner));
        write(&inner.join("a.txt"), "one\n");
        let mut s = Setup::open(dir, "x/y/a.txt");
        done(fs::remove_dir_all(s.path("x")));
        while s.message() != "a.txt was deleted on disk" {
            assert!(s.compared());
        }
        done(fs::create_dir_all(&inner));
        write(&inner.join("a.txt"), "two\n");
        while s.text() != "two\n" {
            assert!(s.compared());
        }
        while !s.quiet() {}
        write(&inner.join("a.txt"), "three\n");
        assert!(s.compared());
        assert_eq!(s.text(), "three\n");
    }

    #[test]
    fn a_file_behind_symlinks_shows() {
        let dir = TestDir::new("follow");
        for name in ["real", "other"] {
            done(fs::create_dir(dir.path().join(name)));
            write(&dir.path().join(name).join("f"), name);
        }
        done(symlink("real", dir.path().join("folder")));
        done(symlink("folder/f", dir.path().join("a.txt")));
        let mut s = Setup::open(dir, "a.txt");
        assert_eq!(s.text(), "real");
        write(&s.path("real/f"), "changed");
        assert!(s.compared());
        assert_eq!(s.text(), "changed");
        done(symlink("other/f", s.path("link")));
        done(fs::rename(s.path("link"), s.path("a.txt")));
        assert!(s.compared());
        assert_eq!(s.text(), "other");
        write(&s.path("other/f"), "again");
        assert!(s.compared());
        assert_eq!(s.text(), "again");
    }

    #[test]
    fn symlinks_in_a_circle_end() {
        let dir = TestDir::new("follow");
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        done(symlink(&b, &a));
        done(symlink(&a, &b));
        let real = done(fs::canonicalize(dir.path()));
        let spec = spec(&a);
        assert_eq!(spec.dirs.len(), 1);
        let Filter::Only(names) = spec.filter else {
            panic!("not by name");
        };
        assert_eq!(names, BTreeSet::from([real.join("a"), real.join("b")]));
    }

    #[test]
    fn unsaved_text_stays_and_is_told_once_per_change() {
        let mut s = Setup::new("one\n");
        s.editor.set_mode(Mode::Insert);
        assert_eq!(s.editor.insert_text("x", Instant::now()), Ok(true));
        s.editor.set_mode(Mode::Normal);
        write(&s.path("a.txt"), "two\n");
        assert!(s.compared());
        assert_eq!(s.text(), "xone\n");
        assert_eq!(s.message(), "a.txt changed on disk");
        s.editor.set_message("");
        s.compare(&Scope::All);
        assert_eq!(s.message(), "");
        write(&s.path("a.txt"), "three\n");
        assert!(s.compared());
        assert_eq!(s.message(), "a.txt changed on disk");
        assert_eq!(s.text(), "xone\n");
    }

    #[test]
    fn a_save_by_glyph_reloads_nothing() {
        let mut s = Setup::new("one\n");
        s.editor.set_mode(Mode::Insert);
        assert_eq!(s.editor.insert_text("x", Instant::now()), Ok(true));
        s.editor.set_mode(Mode::Normal);
        s.editor.take_requests();
        let ran = s.editor.run("write", Invocation::new(Instant::now()));
        assert_eq!(ran, Ok(()));
        let job = s
            .editor
            .take_requests()
            .into_iter()
            .find_map(|request| match request {
                Request::File(request) => s.disk.save(&mut s.editor, request, None),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no save"));
        assert!(s.disk.saved(&mut s.editor, job.run()).is_none());
        let version = s.editor.focused_document().version();
        assert!(s.compared());
        assert_eq!(s.message(), "a.txt saved");
        assert_eq!(s.editor.focused_document().version(), version);
        assert!(s.quiet());
    }

    #[test]
    fn other_files_of_the_folder_and_closed_ones_start_nothing() {
        let mut s = Setup::new("one\n");
        write(&s.path("b.txt"), "b\n");
        assert!(s.quiet());
        s.show("b.txt");
        s.sync();
        assert!(s.compared());
        write(&s.path("b.txt"), "c\n");
        assert!(s.compared());
        assert_eq!(s.text(), "c\n");
        assert_eq!(s.editor.run_typed("buffer-close", Instant::now()), Ok(()));
        assert_eq!(s.editor.document_at(&s.path("b.txt")), None);
        s.sync();
        write(&s.path("b.txt"), "d\n");
        assert!(s.quiet());
        write(&s.path("a.txt"), "two\n");
        assert!(s.compared());
    }

    #[test]
    fn a_cursor_between_two_changed_places_stays_on_its_text() {
        let mut s = Setup::new("one\nkeep\ntwo\n");
        let view = s.editor.focused();
        let set = s.editor.set_selection(view, Selection::point(6));
        assert_eq!(set, Ok(()));
        let from = |s: &Setup| s.editor.focused_view().selection().primary().from();
        let before = from(&s);
        write(&s.path("a.txt"), "one\nmore\nkeep\n2\nend\n");
        assert!(s.compared());
        assert_eq!(s.text(), "one\nmore\nkeep\n2\nend\n");
        assert_eq!(from(&s), before + "more\n".len());
        let undone = s.editor.run("undo", Invocation::new(Instant::now()));
        assert_eq!(undone, Ok(()));
        assert_eq!(s.text(), "one\nkeep\ntwo\n");
    }

    #[test]
    fn dropped_events_have_every_file_compared() {
        let mut s = Setup::new("one\n");
        assert!(s.followed.changed(Changed::Overflow).is_none());
        assert!(s.compared());
        assert!(s.followed.changed(Changed::Stopped).is_none());
        assert!(s.followed.watcher.is_none());
    }
}
