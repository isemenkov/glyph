use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use crate::common::{EditorBuilder, keys};
use glyph_core::Rope;
use glyph_editor::{
    Axis, Editor, FileOpsOutcome, FileRequest, FileText, History, Picker, PickerKind, Place,
    ProjectAt, RecentProjects, Request, SESSION_VERSION, SavedLayout, SavedSelection, SavedView,
    SavedWindow, UiRequest, Workspace,
};

fn editor() -> Editor {
    EditorBuilder::new().default_keymap().dirs("/p").build()
}

fn open(editor: &mut Editor, path: &str) -> glyph_editor::DocumentId {
    editor.open_file(
        PathBuf::from(path),
        FileText::new(Rope::from_str("one\ntwo\nthree\n")),
        Place::Focused,
    )
}

fn register(editor: &Editor, name: char) -> Option<String> {
    editor
        .registers()
        .get(name)
        .map(|values| values.iter().map(ToString::to_string).collect())
}

fn saved_window(path: &str) -> SavedWindow {
    SavedWindow {
        layout: SavedLayout::View(SavedView {
            path: PathBuf::from(path),
            selection: SavedSelection {
                ranges: vec![[0, 1]],
                primary: 0,
            },
            top: 0,
            jumps: Vec::new(),
            jump_position: 0,
        }),
        focused: 0,
        docks: glyph_editor::SavedDocks::default(),
        focus_panel: None,
    }
}

#[test]
fn leaving_closes_the_project_and_keeps_the_window() {
    let mut editor = editor();
    let a = open(&mut editor, "/p/a.txt");
    keys(&mut editor, "j M a");
    editor
        .split_view(Axis::Vertical)
        .unwrap_or_else(|err| panic!("{err}"));
    open(&mut editor, "/p/b.txt");
    let other = editor.new_window();
    let kept = editor.active_window();
    editor.take_requests();
    editor.leave_project();
    assert_eq!(editor.windows(), [kept]);
    assert_eq!(editor.active_window(), kept);
    assert_eq!(editor.views().count(), 1);
    assert_eq!(editor.documents().count(), 1);
    let doc = editor.focused_document();
    assert!(doc.path().is_none());
    assert_eq!(doc.text().len_chars(), 0);
    assert!(editor.picker().is_none());
    assert!(editor.explorer().is_none());
    let requests = editor.take_requests();
    assert!(requests.contains(&Request::Ui(UiRequest::CloseWindow { window: other })));
    assert!(editor.document(a).is_err());
    let again = open(&mut editor, "/p/a.txt");
    assert_eq!(editor.marks_on(again, 0..3), []);
    assert_eq!(editor.focused_view().jumps().entries(), []);
}

#[test]
fn leaving_keeps_history_registers_theme_and_projects() {
    let mut editor = editor();
    editor.seed_history(History {
        version: SESSION_VERSION,
        commands: vec!["write".to_owned()],
        ..History::default()
    });
    editor.set_theme_name("Light");
    let mut projects = RecentProjects::default();
    projects.touch(ProjectAt::local(PathBuf::from("/q")), 1);
    editor.seed_projects(&projects, std::collections::BTreeSet::new());
    open(&mut editor, "/p/a.txt");
    keys(&mut editor, "x \" a y");
    let before = editor.history_state();
    let projects_before = editor.projects_state();
    editor.leave_project();
    assert_eq!(editor.history().collect::<Vec<_>>(), ["write"]);
    assert_eq!(register(&editor, 'a').as_deref(), Some("one\n"));
    assert_eq!(editor.theme_name(), "Light");
    assert_eq!(editor.projects_state(), projects_before);
    assert_eq!(editor.history_state(), before);
}

#[test]
fn ids_go_on_after_leaving() {
    let mut editor = editor();
    let a = open(&mut editor, "/p/a.txt");
    let view = editor.focused();
    editor.leave_project();
    assert!(editor.focused() > view);
    assert!(editor.focused_view().document() > a);
    let b = open(&mut editor, "/p/b.txt");
    assert!(b > a);
}

#[test]
fn a_restore_after_leaving_fills_the_kept_window_with_the_active_one() {
    let mut editor = editor();
    open(&mut editor, "/p/a.txt");
    let kept = editor.active_window();
    editor.leave_project();
    editor.set_directories(PathBuf::from("/q"), PathBuf::from("/q"));
    editor.take_requests();
    let workspace = Workspace {
        version: SESSION_VERSION,
        root: PathBuf::from("/q"),
        windows: vec![saved_window("/q/one.txt"), saved_window("/q/two.txt")],
        active: 1,
        marks: BTreeMap::new(),
        inlay_hints: None,
    };
    editor.restore_session(workspace.active_first());
    assert_eq!(editor.active_window(), kept);
    assert_eq!(editor.windows().len(), 2);
    let requests = editor.take_requests();
    let opens: Vec<&PathBuf> = requests
        .iter()
        .filter_map(|request| match request {
            Request::File(FileRequest::Open { path, .. }) => Some(path),
            _ => None,
        })
        .collect();
    assert_eq!(
        opens,
        [&PathBuf::from("/q/one.txt"), &PathBuf::from("/q/two.txt")]
    );
    let id = editor.open_file(
        PathBuf::from("/q/two.txt"),
        FileText::new(Rope::from_str("two\n")),
        Place::Restored,
    );
    assert_eq!(editor.focused_view().document(), id);
}

#[test]
fn the_active_window_comes_first() {
    let workspace = Workspace {
        version: SESSION_VERSION,
        root: PathBuf::from("/q"),
        windows: vec![
            saved_window("/q/1"),
            saved_window("/q/2"),
            saved_window("/q/3"),
        ],
        active: 1,
        marks: BTreeMap::new(),
        inlay_hints: None,
    };
    let first = workspace.clone().active_first();
    assert_eq!(first.active, 0);
    assert_eq!(
        first.windows,
        [
            saved_window("/q/2"),
            saved_window("/q/3"),
            saved_window("/q/1")
        ]
    );
    for active in [3, 7] {
        let odd = Workspace {
            active,
            ..workspace.clone()
        };
        assert_eq!(odd.clone().active_first(), odd);
    }
}

/// Starts `explorer-new <name>` and gives the batch's id.
fn new_file(editor: &mut Editor, name: &str) -> u64 {
    editor.take_requests();
    editor
        .run_typed(&format!("explorer-new {name}"), Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    let requests = editor.take_requests();
    requests
        .iter()
        .find_map(|request| match request {
            Request::File(FileRequest::FileOp { op, .. }) => Some(*op),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{requests:?}"))
}

#[test]
fn a_batch_running_when_leaving_does_not_answer_for_a_later_one() {
    let mut editor = editor();
    let old = new_file(&mut editor, "a.txt");
    assert!(editor.file_ops_running());
    editor.leave_project();
    assert!(!editor.file_ops_running());
    let new = new_file(&mut editor, "b.txt");
    assert!(new > old);
    editor.file_ops_done(old, FileOpsOutcome::default());
    assert!(editor.file_ops_running());
    editor.file_ops_done(new, FileOpsOutcome::default());
    assert!(!editor.file_ops_running());
}

#[test]
fn leaving_forgets_the_closed_picker_and_keeps_the_grep_options() {
    let mut editor = editor();
    keys(&mut editor, "space / A-r esc");
    editor.leave_project();
    keys(&mut editor, "space .");
    assert!(editor.picker().is_none());
    assert_eq!(editor.message(), Some("nothing to resume"));
    keys(&mut editor, "space /");
    let Some(PickerKind::Grep { options, .. }) = editor.picker().map(Picker::kind) else {
        panic!("no grep");
    };
    assert!(options.regex);
}

#[test]
fn restarted_asks_go_on_numbering_after_leaving() {
    let asked = |editor: &mut Editor| {
        let doc = open(editor, "/p/a.rs");
        editor
            .sync(doc, glyph_core::position::Encoding::Utf16)
            .unwrap_or_else(|err| panic!("{err}"));
        let features = glyph_editor::ServerFeatures {
            definition: true,
            ..glyph_editor::ServerFeatures::default()
        };
        editor
            .set_server_features(doc, features)
            .unwrap_or_else(|err| panic!("{err}"));
        keys(editor, "g d");
        editor
            .take_requests()
            .into_iter()
            .find_map(|request| match request {
                Request::Lsp(glyph_editor::LspRequest::Goto { seq, .. }) => Some(seq),
                _ => None,
            })
            .unwrap_or_else(|| panic!("nothing asked"))
    };
    let mut editor = editor();
    let before = asked(&mut editor);
    editor.leave_project();
    assert!(asked(&mut editor) > before);
    assert!(!editor.goto_result(before, Ok(Vec::new()), Instant::now()));
}
