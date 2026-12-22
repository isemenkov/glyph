use std::fmt::Debug;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use glyph_core::{ChangeSet, Edit, History, Rope};
use glyph_editor::{
    Editor, Encoding, FileRequest, FileText, Mode, Place, Request, UndoSnapshot, decode_undo,
};

use crate::common::{file_editor, keys};

const N: Mode = Mode::Normal;
const PATH: &str = "/a/notes.txt";

fn ok<T, E: Debug>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|err| panic!("{err:?}"))
}

fn some<T>(option: Option<T>) -> T {
    option.unwrap_or_else(|| panic!("nothing there"))
}

fn text(editor: &Editor) -> String {
    editor.focused_document().text().to_string()
}

fn save(editor: &mut Editor) {
    let id = editor.focused_view().document();
    let revision = editor.focused_document().history().current();
    ok(editor.mark_saved(id, revision));
}

fn take(editor: &mut Editor) -> Option<UndoSnapshot> {
    editor.take_undo(editor.focused_view().document())
}

/// What closing documents asked to keep.
fn asked(editor: &mut Editor) -> Vec<UndoSnapshot> {
    editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::File(FileRequest::KeepUndo(undo)) => Some(*undo),
            _ => None,
        })
        .collect()
}

fn history(undo: &UndoSnapshot, text: &str) -> Option<History> {
    let bytes = ok(undo.encode(SystemTime::now()))?;
    decode_undo(&bytes, &Rope::from_str(text))
}

fn kept(text: &str, history: Option<History>) -> FileText {
    FileText {
        history,
        ..FileText::new(Rope::from_str(text))
    }
}

/// `abcd` with `a`, then `b` deleted and saved.
fn edited() -> (Editor, FileText) {
    let mut e = file_editor(N, "#[a|]#bcd", PATH);
    keys(&mut e, "d d");
    save(&mut e);
    let undo = some(take(&mut e));
    let file = kept("cd", history(&undo, "cd"));
    assert!(file.history.is_some());
    (e, file)
}

#[test]
fn a_history_is_taken_once_per_state() {
    let mut e = file_editor(N, "#[a|]#bcd", PATH);
    assert_eq!(take(&mut e), None);
    keys(&mut e, "d");
    assert_eq!(some(take(&mut e)).path, PathBuf::from(PATH));
    assert_eq!(take(&mut e), None);
    save(&mut e);
    assert!(take(&mut e).is_some());
    keys(&mut e, "u");
    assert!(take(&mut e).is_some());
    let id = e.focused_view().document();
    ok(e.set_path(id, "/a/other.txt".into()));
    assert!(take(&mut e).is_some());
    ok(e.mark_unsaved(id));
    assert_eq!(take(&mut e), None);
}

#[test]
fn closing_asks_to_keep_what_is_new() {
    let mut e = file_editor(N, "#[a|]#bcd", PATH);
    keys(&mut e, "d");
    save(&mut e);
    let copy = some(take(&mut e));
    ok(e.run_typed("buffer-close", Instant::now()));
    assert_eq!(asked(&mut e), []);
    let history = history(&copy, "bcd");
    e.open_file(PATH.into(), kept("bcd", history), Place::Focused);
    e.take_requests();
    assert_eq!(take(&mut e), None);
    keys(&mut e, "d");
    ok(e.run_typed("buffer-close!", Instant::now()));
    let [undo] = &asked(&mut e)[..] else {
        panic!("one history");
    };
    assert_eq!(undo.path, PathBuf::from(PATH));
}

#[test]
fn off_keeps_nothing() {
    let mut e = file_editor(N, "#[a|]#bcd", PATH);
    e.set_undo_history(false);
    keys(&mut e, "d");
    save(&mut e);
    assert_eq!(take(&mut e), None);
    ok(e.run_typed("buffer-close", Instant::now()));
    assert_eq!(asked(&mut e), []);
}

#[test]
fn an_opened_file_goes_on_with_its_history() {
    let (_, file) = edited();
    let mut e = file_editor(N, "#[x|]#", "/a/x.txt");
    e.open_file(PATH.into(), file, Place::Focused);
    assert!(!e.focused_document().is_modified());
    keys(&mut e, "d");
    assert_eq!(text(&e), "d");
    keys(&mut e, "u u u");
    assert_eq!(text(&e), "abcd");
    keys(&mut e, "U U");
    assert_eq!(text(&e), "cd");
    assert!(!e.focused_document().is_modified());
    keys(&mut e, "U");
    assert_eq!(text(&e), "d");
}

#[test]
fn a_time_back_reaches_an_earlier_run() {
    let (_, file) = edited();
    let mut e = file_editor(N, "#[x|]#", "/a/x.txt");
    e.open_file(PATH.into(), file, Place::Focused);
    let hour = Duration::from_hours(1);
    let now = Instant::now() + hour;
    ok(e.run_typed("earlier 10m", now));
    assert_eq!(e.message(), Some("no change in that time"));
    ok(e.run_typed("earlier 2h", now));
    assert_eq!(text(&e), "abcd");
}

#[test]
fn a_recovered_text_is_a_step_after_the_history() {
    let (_, file) = edited();
    let mut e = file_editor(N, "#[x|]#", "/a/x.txt");
    let changes = ok(ChangeSet::from_edits(2, [Edit::insert(2, "!")]));
    ok(e.restore(Some(PATH.into()), file, &changes, Encoding::Utf8));
    assert_eq!(text(&e), "cd!");
    assert!(e.focused_document().is_modified());
    keys(&mut e, "u");
    assert!(!e.focused_document().is_modified());
    keys(&mut e, "u u");
    assert_eq!(text(&e), "abcd");
}

#[test]
fn a_file_read_again_keeps_and_takes_its_history() {
    let mut e = file_editor(N, "#[a|]#bcd", PATH);
    keys(&mut e, "d");
    save(&mut e);
    e.take_requests();
    let id = e.focused_view().document();
    let version = e.focused_document().version();
    let dump = FileText {
        read_only: Some(glyph_editor::ReadOnly::Hex),
        ..FileText::new(glyph_editor::hex::dump(b"bcd"))
    };
    assert_eq!(e.replace_file(id, version, dump), Ok(true));
    let undo = asked(&mut e).remove(0);
    let version = e.focused_document().version();
    let file = kept("bcd", history(&undo, "bcd"));
    assert_eq!(e.replace_file(id, version, file), Ok(true));
    assert_eq!(asked(&mut e), []);
    assert_eq!(take(&mut e), None);
    keys(&mut e, "u");
    assert_eq!(text(&e), "abcd");
}
