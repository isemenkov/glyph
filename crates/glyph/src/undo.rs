//! Undo histories kept between runs: one file per document in the state
//! dir's `undo/`, named by its path.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use glyph_editor::{FileText, UNDO_AGE, UNDO_BYTES, UNDO_HEADER, UndoSnapshot, decode_undo};
use log::{debug, warn};

use crate::session::{key_in, write_atomic};

#[derive(Debug, Default)]
struct Queue {
    waiting: Vec<UndoSnapshot>,
    /// The path of the one being written.
    running: Option<PathBuf>,
}

/// The kept histories. The UI thread queues what to keep and workers
/// write it; reading one still queued or being written waits for it, so a
/// file closed and opened again at once gets its own.
#[derive(Debug)]
pub(crate) struct UndoFiles {
    dir: PathBuf,
    /// The `ssh://` authority the files of a remote Glyph are on.
    target: Option<String>,
    queue: Mutex<Queue>,
    writing: Mutex<()>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl UndoFiles {
    pub(crate) fn new(dir: PathBuf, target: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            dir,
            target,
            queue: Mutex::default(),
            writing: Mutex::default(),
        })
    }

    /// Queues `undo` for the next `write`, in place of an older one of the
    /// same file.
    pub(crate) fn keep(&self, undo: UndoSnapshot) {
        let mut queue = locked(&self.queue);
        queue.waiting.retain(|other| other.path != undo.path);
        queue.waiting.push(undo);
    }

    /// Writes what is queued, after a write that runs.
    ///
    /// # Errors
    ///
    /// The first failure; the rest is still written.
    pub(crate) fn write(&self) -> io::Result<()> {
        let _writing = locked(&self.writing);
        let mut first = Ok(());
        loop {
            let undo = {
                let mut queue = locked(&self.queue);
                queue.running = None;
                if queue.waiting.is_empty() {
                    return first;
                }
                let undo = queue.waiting.remove(0);
                queue.running = Some(undo.path.clone());
                undo
            };
            first = first.and(self.write_one(&undo));
        }
    }

    fn write_one(&self, undo: &UndoSnapshot) -> io::Result<()> {
        let file = match self.file(&undo.path) {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err),
        };
        match undo.encode(SystemTime::now()).map_err(io::Error::other)? {
            Some(bytes) => write_atomic(&file, &bytes),
            None => match fs::remove_file(&file) {
                Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
                _ => Ok(()),
            },
        }
    }

    /// Gives `text`, just read from `path`, the history kept for it; one
    /// kept for another text, or unreadable, is left alone.
    pub(crate) fn load(&self, path: &Path, text: &mut FileText) {
        if text.read_only.is_some() {
            return;
        }
        let queued = {
            let queue = locked(&self.queue);
            queue.running.as_deref() == Some(path) || queue.waiting.iter().any(|u| u.path == path)
        };
        if queued && let Err(err) = self.write() {
            warn!("cannot keep an undo history: {err}");
        }
        match self.read(path) {
            Ok(Some(bytes)) => {
                text.history = decode_undo(&bytes, &text.text);
                if text.history.is_none() {
                    debug!("the undo history of {} is not of its text", path.display());
                }
            }
            Ok(None) => {}
            Err(err) => warn!("cannot read the undo history of {}: {err}", path.display()),
        }
    }

    fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        let read = self.file(path).and_then(|file| {
            if fs::metadata(&file)?.len() > (UNDO_HEADER + UNDO_BYTES) as u64 {
                return Ok(None);
            }
            fs::read(&file).map(Some)
        });
        match read {
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            read => read,
        }
    }

    /// Links to a local file share its history; a remote path is taken as
    /// it is, since its host may be gone when the history is written.
    fn file(&self, path: &Path) -> io::Result<PathBuf> {
        let key = match &self.target {
            None => key_in(None, &fs::canonicalize(path)?),
            Some(target) => key_in(Some(target), path),
        };
        Ok(self.dir.join(key))
    }

    /// Removes the files not written for as long as a revision is kept.
    pub(crate) fn sweep(&self, now: SystemTime) {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return,
            Err(err) => {
                warn!("cannot read {}: {err}", self.dir.display());
                return;
            }
        };
        for entry in entries.filter_map(Result::ok) {
            let old = entry
                .metadata()
                .ok()
                .filter(fs::Metadata::is_file)
                .and_then(|meta| meta.modified().ok())
                .and_then(|at| now.duration_since(at).ok())
                .is_some_and(|age| age > UNDO_AGE);
            if old && let Err(err) = fs::remove_file(entry.path()) {
                warn!("cannot remove {}: {err}", entry.path().display());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::time::{Duration, Instant};

    use glyph_editor::{Editor, Invocation, Mode, Place};

    use super::*;
    use crate::files::file::{self, ReadAs};
    use crate::test_dir::TestDir;

    struct Setup {
        dir: TestDir,
        undo: Arc<UndoFiles>,
    }

    impl Setup {
        fn new() -> Self {
            let dir = TestDir::new("undo");
            fs::write(dir.path().join("a.txt"), "a\n").unwrap();
            let undo = UndoFiles::new(dir.path().join("undo"), None);
            Self { dir, undo }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }

        fn read(&self, name: &str) -> FileText {
            let path = self.path(name);
            let mut text = file::read(&path, ReadAs::Text).unwrap().file;
            self.undo.load(&path, &mut text);
            text
        }

        fn open(&self, name: &str) -> Editor {
            let mut editor = Editor::with_builtin_commands();
            editor.open_file(self.path(name), self.read(name), Place::Focused);
            editor
        }

        fn queue(&self, editor: &mut Editor) {
            let id = editor.focused_view().document();
            self.undo.keep(editor.take_undo(id).unwrap());
        }

        fn kept(&self) -> Vec<PathBuf> {
            fs::read_dir(self.path("undo"))
                .map_or_default(|entries| entries.map(|entry| entry.unwrap().path()).collect())
        }
    }

    /// Types `text` before the document's and saves it.
    fn save(editor: &mut Editor, text: &str) {
        type_text(editor, text);
        let id = editor.focused_view().document();
        let doc = editor.focused_document();
        let revision = doc.history().current();
        fs::write(doc.path().unwrap(), doc.text().to_string()).unwrap();
        editor.mark_saved(id, revision).unwrap();
    }

    fn type_text(editor: &mut Editor, text: &str) {
        editor.set_mode(Mode::Insert);
        editor.insert_text(text, Instant::now()).unwrap();
        editor.set_mode(Mode::Normal);
    }

    fn run(editor: &mut Editor, command: &str) -> String {
        editor
            .run(command, Invocation::new(Instant::now()))
            .unwrap();
        editor.focused_document().text().to_string()
    }

    #[test]
    fn undo_reaches_the_edits_of_an_earlier_run() {
        let s = Setup::new();
        let mut editor = s.open("a.txt");
        save(&mut editor, "x");
        save(&mut editor, "y");
        s.queue(&mut editor);
        s.undo.write().unwrap();
        let mut editor = s.open("a.txt");
        assert_eq!(editor.focused_document().text(), "xya\n");
        assert!(!editor.focused_document().is_modified());
        assert_eq!(run(&mut editor, "undo"), "xa\n");
        assert!(editor.focused_document().is_modified());
        assert_eq!(run(&mut editor, "undo"), "a\n");
        assert_eq!(run(&mut editor, "redo"), "xa\n");
        assert_eq!(run(&mut editor, "redo"), "xya\n");
        assert!(!editor.focused_document().is_modified());
    }

    #[test]
    fn edits_not_saved_are_a_redo_away() {
        let s = Setup::new();
        let mut editor = s.open("a.txt");
        save(&mut editor, "x");
        type_text(&mut editor, "lost");
        s.queue(&mut editor);
        s.undo.write().unwrap();
        let mut editor = s.open("a.txt");
        assert_eq!(editor.focused_document().text(), "xa\n");
        assert_eq!(run(&mut editor, "redo"), "xlosta\n");
    }

    #[test]
    fn a_file_changed_since_has_no_history() {
        let s = Setup::new();
        let mut editor = s.open("a.txt");
        save(&mut editor, "x");
        s.queue(&mut editor);
        s.undo.write().unwrap();
        fs::write(s.path("a.txt"), "xb\n").unwrap();
        assert_eq!(s.read("a.txt").history, None);
        fs::write(s.path("a.txt"), "xa\n").unwrap();
        assert!(s.read("a.txt").history.is_some());
    }

    #[test]
    fn a_damaged_file_is_ignored_and_replaced() {
        let s = Setup::new();
        let mut editor = s.open("a.txt");
        save(&mut editor, "x");
        s.queue(&mut editor);
        s.undo.write().unwrap();
        let [file] = &s.kept()[..] else {
            panic!("one file");
        };
        let good = fs::read(file).unwrap();
        for bad in [&b""[..], b"glyph-undo 2\nx", &good[..good.len() - 1]] {
            fs::write(file, bad).unwrap();
            assert_eq!(s.read("a.txt").history, None);
        }
        save(&mut editor, "y");
        s.queue(&mut editor);
        s.undo.write().unwrap();
        assert!(s.read("a.txt").history.is_some());
    }

    #[test]
    fn reading_waits_for_what_is_queued() {
        let s = Setup::new();
        let mut editor = s.open("a.txt");
        save(&mut editor, "x");
        s.queue(&mut editor);
        save(&mut editor, "y");
        s.queue(&mut editor);
        assert_eq!(s.kept(), Vec::<PathBuf>::new());
        let history = s.read("a.txt").history.unwrap();
        assert_eq!(history.revision_count(), 3);
        assert_eq!(s.kept().len(), 1);
    }

    #[test]
    fn links_share_a_history_and_the_file_is_private() {
        let s = Setup::new();
        symlink(s.path("a.txt"), s.path("link.txt")).unwrap();
        let mut editor = s.open("link.txt");
        save(&mut editor, "x");
        s.queue(&mut editor);
        s.undo.write().unwrap();
        assert!(s.read("a.txt").history.is_some());
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&s.path("undo")), 0o700);
        assert_eq!(mode(&s.kept()[0]), 0o600);
    }

    #[test]
    fn a_remote_history_is_kept_under_its_host() {
        let s = Setup::new();
        let on = |host: &str| UndoFiles::new(s.path("undo"), Some(format!("ssh://{host}")));
        let mut editor = s.open("a.txt");
        save(&mut editor, "x");
        let id = editor.focused_view().document();
        let undo = editor.take_undo(id).unwrap();
        fs::remove_file(s.path("a.txt")).unwrap();
        let one = on("one");
        one.keep(undo);
        one.write().unwrap();
        let loads = |files: &UndoFiles| {
            let mut text = FileText::new("xa\n".into());
            files.load(&s.path("a.txt"), &mut text);
            text.history.is_some()
        };
        assert!(loads(&one));
        assert!(!loads(&on("two")));
        assert!(!loads(&s.undo));
    }

    #[test]
    fn a_file_that_is_gone_keeps_nothing() {
        let s = Setup::new();
        let mut editor = s.open("a.txt");
        save(&mut editor, "x");
        s.queue(&mut editor);
        fs::remove_file(s.path("a.txt")).unwrap();
        s.undo.write().unwrap();
        assert_eq!(s.kept(), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_failed_write_is_told_and_the_rest_written() {
        let s = Setup::new();
        fs::write(s.path("undo"), "in the way").unwrap();
        let mut editor = s.open("a.txt");
        save(&mut editor, "x");
        s.queue(&mut editor);
        assert!(s.undo.write().is_err());
        assert!(s.undo.write().is_ok());
    }

    #[test]
    fn files_not_written_for_long_are_removed() {
        let s = Setup::new();
        s.undo.sweep(SystemTime::now());
        let mut editor = s.open("a.txt");
        save(&mut editor, "x");
        s.queue(&mut editor);
        s.undo.write().unwrap();
        let day = Duration::from_hours(24);
        s.undo.sweep(SystemTime::now() + UNDO_AGE - day);
        assert_eq!(s.kept().len(), 1);
        s.undo.sweep(SystemTime::now() + UNDO_AGE + day);
        assert_eq!(s.kept(), Vec::<PathBuf>::new());
    }
}
