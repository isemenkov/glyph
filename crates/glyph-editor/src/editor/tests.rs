use std::num::NonZeroUsize;
use std::time::Duration;

use glyph_config::Languages;
use glyph_core::{ChangeSet, Edit, HistoryError, Range, Revision, Rope, Selection, Transaction};
use glyph_syntax::{Grammar, HIGHLIGHT_LINE_LIMIT, Syntax, Tree};

use super::serials::Serials;
use super::views::{Scroll, scrolled_top};
use super::*;
use crate::command::{Context, Invocation, Scope};
use crate::document::FileText;
use crate::layout::{Axis, Direction};
use crate::lsp::inlays::InlaySource;
use crate::request::{FileRequest, Place, SyntaxRequest, UiRequest};
use crate::rows::{Block, BlockSource, RowMap, ViewRows, VirtualRow};
use crate::wrap::Measure;

const STEP: Duration = Duration::from_millis(10);

fn insert(len: usize, at: usize, text: &str) -> Transaction {
    let changes = ChangeSet::from_edits(len, [Edit::insert(at, text)]);
    Transaction::new(changes.unwrap_or_else(|err| panic!("{err}")))
}

fn two_views(text: &str) -> (Editor, DocumentId, ViewId, ViewId) {
    let mut editor = Editor::new();
    let doc = editor.open_document(Rope::from_str(text), None);
    let a = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    let b = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.focus(a), Ok(()));
    (editor, doc, a, b)
}

fn text(editor: &Editor, doc: DocumentId) -> String {
    editor
        .document(doc)
        .map_or_default(|d| d.text().to_string())
}

fn selection(editor: &Editor, view: ViewId) -> Selection {
    editor
        .view(view)
        .map_or_else(|err| panic!("{err}"), |v| v.selection().clone())
}

fn version(editor: &Editor, doc: DocumentId) -> u64 {
    editor.document(doc).map_or(u64::MAX, Document::version)
}

fn revisions(editor: &Editor, doc: DocumentId) -> usize {
    editor
        .document(doc)
        .map_or(0, |d| d.history().revision_count())
}

fn type_x(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let tx = Transaction::change_by_selection(ctx.text().len_chars(), ctx.selection(), |r| {
        Edit::insert(r.head, "x")
    })?;
    ctx.apply(&tx)
}

#[allow(clippy::unnecessary_wraps)]
fn leave_insert(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.set_mode(Mode::Normal);
    Ok(())
}

fn fail(_: &mut Context<'_>) -> Result<(), EditorError> {
    Err(EditorError::LastView)
}

#[allow(clippy::unnecessary_wraps)]
fn record(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let count = ctx.count();
    let register = ctx.register().unwrap_or('-');
    let now = ctx.now();
    ctx.request(Request::File(FileRequest::Open {
        path: PathBuf::from(format!("{count}{register}{now:?}")),
        place: Place::Focused,
    }));
    Ok(())
}

#[allow(clippy::unnecessary_wraps)]
fn save(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let request = Request::File(FileRequest::Save {
        document: ctx.view().document(),
        version: ctx.document().version(),
        revision: ctx.document().history().current(),
        path: PathBuf::from("out.txt"),
        text: ctx.text().clone(),
        force: false,
        rename: false,
    });
    ctx.request(request);
    ctx.request(Request::Ui(UiRequest::Quit { force: false }));
    Ok(())
}

fn editor_with_commands() -> Editor {
    let mut editor = Editor::new();
    for (name, run) in [
        ("type_x", type_x as fn(&mut Context<'_>) -> _),
        ("leave_insert", leave_insert),
        ("fail", fail),
        ("record", record),
        ("save", save),
    ] {
        let command = Command {
            name,
            doc: "Test command.",
            run,
            scope: Scope::Text,
        };
        assert_eq!(editor.register(command), Ok(()));
    }
    editor
}

#[test]
fn starts_with_a_focused_scratch_view() {
    let mut editor = Editor::default();
    assert_eq!(editor.documents().count(), 1);
    assert_eq!(editor.views().count(), 1);
    let doc = editor.focused_document();
    assert_eq!(doc.text().len_chars(), 0);
    assert!(doc.path().is_none());
    assert_eq!(editor.focused_view().selection(), &Selection::point(0));
    assert_eq!(editor.mode(), Mode::Normal);
    assert!(editor.registry().is_empty());
    assert_eq!(editor.take_requests(), Vec::new());
}

#[test]
fn ids_are_not_reused() {
    let mut editor = Editor::new();
    let first = editor.open_document(Rope::new(), None);
    let view = editor
        .open_view(first)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.close_document(first), Ok(()));
    let second = editor.open_document(Rope::new(), None);
    let other = editor
        .open_view(second)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_ne!(first, second);
    assert_ne!(view, other);
    assert!(second > first && other > view);
}

#[test]
fn open_view_focuses_it_with_a_cursor_at_zero() {
    let mut editor = Editor::new();
    let doc = editor.open_document(Rope::from_str("abc"), Some(PathBuf::from("a")));
    let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.focused(), view);
    assert_eq!(editor.focused_view().document(), doc);
    assert_eq!(selection(&editor, view), Selection::point(0));
    assert!(editor.focused_document().whole_file_features());
}

#[test]
fn closing_the_focused_view_focuses_the_one_taking_its_space() {
    let (mut editor, doc, a, b) = two_views("abc");
    assert_eq!(editor.close_view(a), Ok(()));
    assert_eq!(editor.focused(), ViewId(0));
    assert_eq!(editor.layout().leaves(), [ViewId(0), b]);
    assert!(editor.view(a).is_err());
    assert!(editor.document(doc).is_ok());
}

#[test]
#[allow(clippy::many_single_char_names)]
fn never_focused_neighbors_go_by_overlap_then_topmost() {
    let mut editor = Editor::new();
    let a = editor.focused();
    let split = |editor: &mut Editor, axis| {
        editor
            .split_view(axis)
            .unwrap_or_else(|err| panic!("{err}"))
    };
    let x = split(&mut editor, Axis::Vertical);
    let y = split(&mut editor, Axis::Horizontal);
    let z = split(&mut editor, Axis::Horizontal);
    assert_eq!(editor.focus(a), Ok(()));
    let b = split(&mut editor, Axis::Horizontal);
    assert_eq!(editor.layout().leaves(), [a, b, x, y, z]);
    let forget = |editor: &mut Editor| {
        for id in [x, y, z] {
            if let Some(view) = editor.views.get_mut(&id) {
                view.focused_at = 0;
            }
        }
    };
    forget(&mut editor);
    assert_eq!(editor.focus(a), Ok(()));
    editor.focus_direction(Direction::Right);
    assert_eq!(editor.focused(), x);
    forget(&mut editor);
    assert_eq!(editor.focus(b), Ok(()));
    editor.focus_direction(Direction::Right);
    assert_eq!(editor.focused(), z);
    assert_eq!(editor.close_view(y), Ok(()));
    assert_eq!(editor.close_view(b), Ok(()));
    forget(&mut editor);
    assert_eq!(editor.focus(a), Ok(()));
    editor.focus_direction(Direction::Right);
    assert_eq!(editor.focused(), x);
}

#[test]
fn closing_another_view_keeps_focus() {
    let (mut editor, _, a, b) = two_views("abc");
    assert_eq!(editor.close_view(b), Ok(()));
    assert_eq!(editor.focused(), a);
}

#[test]
fn the_last_view_cannot_be_closed() {
    let mut editor = Editor::new();
    let view = editor.focused();
    let doc = editor.focused_view().document();
    assert_eq!(editor.close_view(view), Err(EditorError::LastView));
    assert_eq!(editor.close_document(doc), Err(EditorError::LastView));
    assert_eq!(editor.views().count(), 1);
    assert_eq!(editor.documents().count(), 1);
    assert_eq!(editor.focused(), view);
}

#[test]
fn close_document_removes_its_views() {
    let (mut editor, doc, a, b) = two_views("abc");
    let scratch = ViewId(0);
    assert_eq!(editor.close_document(doc), Ok(()));
    assert!(editor.document(doc).is_err());
    assert!(editor.view(a).is_err() && editor.view(b).is_err());
    assert_eq!(editor.focused(), scratch);
}

#[test]
fn a_document_without_views_stays_open() {
    let mut editor = Editor::new();
    let doc = editor.open_document(Rope::from_str("abc"), None);
    assert_eq!(editor.document(doc).map(Document::version), Ok(0));
    let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.close_view(view), Ok(()));
    assert!(editor.document(doc).is_ok());
    assert_eq!(editor.documents().count(), 2);
}

#[test]
fn unknown_ids_are_errors() {
    let mut editor = Editor::new();
    let doc = DocumentId(7);
    let view = ViewId(7);
    let now = Instant::now();
    let unknown_doc = Err(EditorError::UnknownDocument(doc));
    let unknown_view = EditorError::UnknownView(view);
    assert_eq!(editor.document(doc).map(|_| ()), unknown_doc);
    assert_eq!(editor.open_view(doc).map(|_| ()), unknown_doc);
    assert_eq!(editor.close_document(doc), unknown_doc);
    assert_eq!(editor.view(view).map(|_| ()), Err(unknown_view.clone()));
    assert_eq!(editor.close_view(view), Err(unknown_view.clone()));
    assert_eq!(editor.focus(view), Err(unknown_view.clone()));
    assert_eq!(
        editor.apply(view, &insert(0, 0, "a"), now),
        Err(unknown_view.clone())
    );
    assert_eq!(editor.undo(view), Err(unknown_view.clone()));
    assert_eq!(editor.redo(view), Err(unknown_view.clone()));
    assert_eq!(
        editor.set_selection(view, Selection::point(0)),
        Err(unknown_view)
    );
}

#[test]
fn apply_maps_other_views() {
    let (mut editor, doc, a, b) = two_views("abcd");
    assert_eq!(editor.set_selection(b, Selection::point(3)), Ok(()));
    assert_eq!(editor.set_selection(a, Selection::point(1)), Ok(()));
    assert_eq!(editor.apply(a, &insert(4, 0, "xy"), Instant::now()), Ok(()));
    assert_eq!(text(&editor, doc), "xyabcd");
    assert_eq!(selection(&editor, a), Selection::point(3));
    assert_eq!(selection(&editor, b), Selection::point(5));
    assert_eq!(version(&editor, doc), 1);
}

#[test]
fn apply_uses_the_transaction_selection() {
    let (mut editor, doc, a, b) = two_views("abcd");
    assert_eq!(editor.set_selection(b, Selection::point(4)), Ok(()));
    let tx = insert(4, 2, "x").with_selection(Selection::single(0, 5));
    assert_eq!(editor.apply(a, &tx, Instant::now()), Ok(()));
    assert_eq!(text(&editor, doc), "abxcd");
    assert_eq!(selection(&editor, a), Selection::single(0, 5));
    assert_eq!(selection(&editor, b), Selection::point(5));
}

#[test]
fn identity_change_keeps_the_version() {
    let (mut editor, doc, a, _) = two_views("abcd");
    let tx = Transaction::new(ChangeSet::identity(4)).with_selection(Selection::point(2));
    assert_eq!(editor.apply(a, &tx, Instant::now()), Ok(()));
    assert_eq!(version(&editor, doc), 0);
    assert_eq!(selection(&editor, a), Selection::point(2));
    assert_eq!(revisions(&editor, doc), 1);
}

#[test]
fn failed_apply_changes_nothing() {
    let (mut editor, doc, a, _) = two_views("abcd");
    let tx = insert(4, 0, "x").with_selection(Selection::point(9));
    assert!(matches!(
        editor.apply(a, &tx, Instant::now()),
        Err(EditorError::History(HistoryError::Change(_)))
    ));
    assert_eq!(text(&editor, doc), "abcd");
    assert_eq!(version(&editor, doc), 0);
    assert_eq!(selection(&editor, a), Selection::point(0));
}

#[test]
fn undo_and_redo_restore_and_map() {
    let (mut editor, doc, a, b) = two_views("abcd");
    let now = Instant::now();
    assert_eq!(editor.set_selection(a, Selection::point(2)), Ok(()));
    assert_eq!(editor.set_selection(b, Selection::point(4)), Ok(()));
    let tx = insert(4, 2, "xyz").with_selection(Selection::point(5));
    assert_eq!(editor.apply(a, &tx, now), Ok(()));
    assert_eq!(selection(&editor, b), Selection::point(7));

    assert_eq!(editor.undo(a), Ok(true));
    assert_eq!(text(&editor, doc), "abcd");
    assert_eq!(selection(&editor, a), Selection::point(2));
    assert_eq!(selection(&editor, b), Selection::point(4));
    assert_eq!(version(&editor, doc), 2);
    assert_eq!(editor.undo(a), Ok(false));
    assert_eq!(version(&editor, doc), 2);

    assert_eq!(editor.redo(a), Ok(true));
    assert_eq!(text(&editor, doc), "abxyzcd");
    assert_eq!(selection(&editor, a), Selection::point(5));
    assert_eq!(selection(&editor, b), Selection::point(7));
    assert_eq!(version(&editor, doc), 3);
    assert_eq!(editor.redo(a), Ok(false));
    assert_eq!(version(&editor, doc), 3);
}

#[test]
fn undo_from_another_view_moves_that_view() {
    let (mut editor, doc, a, b) = two_views("ab");
    let tx = insert(2, 0, "x").with_selection(Selection::point(1));
    assert_eq!(editor.apply(a, &tx, Instant::now()), Ok(()));
    assert_eq!(editor.set_selection(b, Selection::point(3)), Ok(()));
    assert_eq!(editor.undo(b), Ok(true));
    assert_eq!(text(&editor, doc), "ab");
    assert_eq!(selection(&editor, b), Selection::point(0));
    assert_eq!(selection(&editor, a), Selection::point(0));
}

#[test]
fn set_selection_checks_bounds_and_records_nothing() {
    let (mut editor, doc, a, _) = two_views("ab");
    assert_eq!(
        editor.set_selection(a, Selection::point(3)),
        Err(EditorError::SelectionOutOfBounds { len: 2 })
    );
    assert_eq!(selection(&editor, a), Selection::point(0));
    let now = Instant::now();
    let tx = insert(2, 0, "x").with_selection(Selection::point(1));
    assert_eq!(editor.apply(a, &tx, now), Ok(()));
    assert_eq!(editor.set_selection(a, Selection::point(3)), Ok(()));
    assert_eq!(revisions(&editor, doc), 2);
    assert_eq!(editor.apply(a, &insert(3, 3, "y"), now + STEP), Ok(()));
    assert_eq!(revisions(&editor, doc), 3);
}

#[test]
fn mode_change_seals() {
    let (mut editor, doc, a, _) = two_views("");
    let now = Instant::now();
    let tx = insert(0, 0, "x").with_selection(Selection::point(1));
    assert_eq!(editor.apply(a, &tx, now), Ok(()));
    editor.set_mode(Mode::Insert);
    assert_eq!(editor.mode(), Mode::Insert);
    assert_eq!(editor.apply(a, &insert(1, 1, "y"), now + STEP), Ok(()));
    assert_eq!(revisions(&editor, doc), 3);
}

#[test]
fn same_mode_does_not_seal() {
    let (mut editor, doc, a, _) = two_views("");
    let now = Instant::now();
    let tx = insert(0, 0, "x").with_selection(Selection::point(1));
    assert_eq!(editor.apply(a, &tx, now), Ok(()));
    editor.set_mode(Mode::Normal);
    assert_eq!(editor.apply(a, &insert(1, 1, "y"), now + STEP), Ok(()));
    assert_eq!(revisions(&editor, doc), 2);
}

#[test]
fn focus_change_seals_the_document_losing_focus() {
    let (mut editor, doc, a, b) = two_views("");
    let now = Instant::now();
    let tx = insert(0, 0, "x").with_selection(Selection::point(1));
    assert_eq!(editor.apply(a, &tx, now), Ok(()));
    assert_eq!(editor.focus(a), Ok(()));
    assert_eq!(editor.apply(a, &insert(1, 1, "y"), now + STEP), Ok(()));
    assert_eq!(revisions(&editor, doc), 2);
    assert_eq!(editor.focus(b), Ok(()));
    assert_eq!(editor.focus(a), Ok(()));
    assert_eq!(editor.apply(a, &insert(2, 2, "z"), now + STEP * 2), Ok(()));
    assert_eq!(revisions(&editor, doc), 3);
}

#[test]
fn closing_the_focused_view_seals() {
    let (mut editor, doc, a, b) = two_views("");
    let now = Instant::now();
    let tx = insert(0, 0, "x").with_selection(Selection::point(1));
    assert_eq!(editor.apply(a, &tx, now), Ok(()));
    assert_eq!(editor.close_view(a), Ok(()));
    assert_eq!(editor.set_selection(b, Selection::point(1)), Ok(()));
    assert_eq!(editor.apply(b, &insert(1, 1, "y"), now + STEP), Ok(()));
    assert_eq!(revisions(&editor, doc), 3);
}

#[test]
fn unknown_command_is_an_error() {
    let mut editor = Editor::new();
    assert_eq!(
        editor.run("nope", Invocation::new(Instant::now())),
        Err(EditorError::UnknownCommand("nope".into()))
    );
}

#[test]
fn normal_mode_commands_are_sealed_after() {
    let mut editor = editor_with_commands();
    let doc = editor.focused_view().document();
    let now = Instant::now();
    assert_eq!(editor.run("type_x", Invocation::new(now)), Ok(()));
    assert_eq!(editor.run("type_x", Invocation::new(now + STEP)), Ok(()));
    assert_eq!(text(&editor, doc), "xx");
    assert_eq!(revisions(&editor, doc), 3);
}

#[test]
fn insert_mode_commands_merge() {
    let mut editor = editor_with_commands();
    let doc = editor.focused_view().document();
    let now = Instant::now();
    editor.set_mode(Mode::Insert);
    assert_eq!(editor.run("type_x", Invocation::new(now)), Ok(()));
    assert_eq!(editor.run("type_x", Invocation::new(now + STEP)), Ok(()));
    assert_eq!(revisions(&editor, doc), 2);
    assert_eq!(editor.run("leave_insert", Invocation::new(now)), Ok(()));
    assert_eq!(editor.mode(), Mode::Normal);
    editor.set_mode(Mode::Insert);
    assert_eq!(
        editor.run("type_x", Invocation::new(now + STEP * 2)),
        Ok(())
    );
    assert_eq!(text(&editor, doc), "xxx");
    assert_eq!(revisions(&editor, doc), 3);
}

#[test]
fn leaving_insert_mode_seals() {
    let mut editor = editor_with_commands();
    let doc = editor.focused_view().document();
    let now = Instant::now();
    editor.window.mode = Mode::Insert;
    assert_eq!(editor.run("type_x", Invocation::new(now)), Ok(()));
    assert_eq!(editor.run("leave_insert", Invocation::new(now)), Ok(()));
    editor.window.mode = Mode::Insert;
    assert_eq!(editor.run("type_x", Invocation::new(now + STEP)), Ok(()));
    assert_eq!(revisions(&editor, doc), 3);
}

#[test]
fn a_failing_command_is_sealed_and_returns_its_error() {
    let mut editor = editor_with_commands();
    let doc = editor.focused_view().document();
    let now = Instant::now();
    editor.window.mode = Mode::Insert;
    assert_eq!(editor.run("type_x", Invocation::new(now)), Ok(()));
    editor.window.mode = Mode::Normal;
    assert_eq!(
        editor.run("fail", Invocation::new(now)),
        Err(EditorError::LastView)
    );
    let view = editor.focused();
    assert_eq!(editor.set_selection(view, Selection::point(1)), Ok(()));
    assert_eq!(editor.apply(view, &insert(1, 1, "y"), now + STEP), Ok(()));
    assert_eq!(revisions(&editor, doc), 3);
}

#[test]
fn context_carries_the_invocation() {
    let mut editor = editor_with_commands();
    let then = Instant::now() + Duration::from_secs(5);
    assert_eq!(editor.run("record", Invocation::new(then)), Ok(()));
    let invocation = Invocation {
        count: NonZeroUsize::new(3),
        register: Some('a'),
        char: None,
        second_char: None,
        now: then,
    };
    assert_eq!(editor.run("record", invocation), Ok(()));
    let paths: Vec<_> = editor
        .take_requests()
        .into_iter()
        .filter_map(|r| match r {
            Request::File(FileRequest::Open { path, .. }) => path.to_str().map(str::to_owned),
            _ => None,
        })
        .collect();
    assert_eq!(paths, [format!("1-{then:?}"), format!("3a{then:?}")]);
}

#[test]
fn context_reads_the_focused_view() {
    fn check(ctx: &mut Context<'_>) -> Result<(), EditorError> {
        assert_eq!(ctx.view_id(), ctx.editor().focused());
        assert_eq!(ctx.mode(), Mode::Normal);
        assert_eq!(ctx.count_given(), None);
        assert_eq!(ctx.text(), "ab");
        assert_eq!(ctx.selection(), &Selection::point(0));
        ctx.set_selection(Selection::single(0, 2))?;
        assert!(ctx.set_selection(Selection::point(5)).is_err());
        assert!(!ctx.undo()?);
        assert!(!ctx.redo()?);
        Ok(())
    }
    let mut editor = Editor::new();
    let doc = editor.open_document(Rope::from_str("ab"), None);
    let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    let command = Command {
        name: "check",
        doc: "Checks the context.",
        run: check,
        scope: Scope::Text,
    };
    assert_eq!(editor.register(command), Ok(()));
    assert_eq!(editor.run("check", Invocation::new(Instant::now())), Ok(()));
    assert_eq!(selection(&editor, view), Selection::single(0, 2));
}

#[test]
fn context_undo_and_redo_act_on_the_focused_view() {
    fn undo(ctx: &mut Context<'_>) -> Result<(), EditorError> {
        assert!(ctx.undo()?);
        Ok(())
    }
    fn redo(ctx: &mut Context<'_>) -> Result<(), EditorError> {
        assert!(ctx.redo()?);
        Ok(())
    }
    let mut editor = editor_with_commands();
    for (name, run) in [("undo", undo as fn(&mut Context<'_>) -> _), ("redo", redo)] {
        let command = Command {
            name,
            doc: "Test command.",
            run,
            scope: Scope::Text,
        };
        assert_eq!(editor.register(command), Ok(()));
    }
    let doc = editor.focused_view().document();
    let now = Instant::now();
    assert_eq!(editor.run("type_x", Invocation::new(now)), Ok(()));
    assert_eq!(editor.run("undo", Invocation::new(now)), Ok(()));
    assert_eq!(text(&editor, doc), "");
    assert_eq!(editor.run("redo", Invocation::new(now)), Ok(()));
    assert_eq!(text(&editor, doc), "x");
}

#[test]
fn requests_are_taken_in_order() {
    let mut editor = editor_with_commands();
    let doc = editor.focused_view().document();
    let now = Instant::now();
    assert_eq!(editor.run("type_x", Invocation::new(now)), Ok(()));
    assert_eq!(editor.run("save", Invocation::new(now)), Ok(()));
    let requests = editor.take_requests();
    assert_eq!(
        requests,
        [
            Request::File(FileRequest::Save {
                document: doc,
                version: 1,
                revision: Revision::new(1),
                path: PathBuf::from("out.txt"),
                text: Rope::from_str("x"),
                force: false,
                rename: false,
            }),
            Request::Ui(UiRequest::Quit { force: false }),
        ]
    );
    assert_eq!(editor.take_requests(), Vec::new());
}

#[test]
fn multi_range_edit_maps_other_views() {
    let (mut editor, doc, a, b) = two_views("abcd");
    let sel = Selection::new(vec![Range::point(1), Range::point(3)], 0)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.set_selection(a, sel), Ok(()));
    assert_eq!(editor.set_selection(b, Selection::single(2, 4)), Ok(()));
    let tx =
        Transaction::change_by_selection(4, &selection(&editor, a), |r| Edit::insert(r.head, "é"))
            .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.apply(a, &tx, Instant::now()), Ok(()));
    assert_eq!(text(&editor, doc), "aébcéd");
    assert_eq!(selection(&editor, b), Selection::single(3, 6));
}

fn lines(n: usize) -> Rope {
    let mut text = "x\n".repeat(n - 1);
    text.push('x');
    Rope::from_str(&text)
}

fn top_for(n: usize, line: usize, top: usize, height: usize) -> usize {
    let at = Scroll {
        top: Top::line(top),
        height,
        block: true,
    };
    scrolled_with(n, line, &RowMap::default(), at).line
}

fn scrolled_with(n: usize, line: usize, rows: &RowMap, at: Scroll) -> Top {
    let rope = lines(n);
    let text = rope.slice(..);
    let pos = text.line_to_char(line);
    let layout = ViewRows::new(rows, text, None);
    scrolled_top(text, &Selection::single(pos, pos + 1), &layout, at)
}

fn block_rows(blocks: &[(usize, usize)]) -> RowMap {
    let blocks = blocks
        .iter()
        .map(|&(line, n)| Block {
            line,
            rows: vec![crate::rows::VirtualRow::default(); n].into(),
        })
        .collect();
    RowMap::default().with(BlockSource::Test, blocks, 1)
}

fn row_for(rows: &RowMap, line: usize, top: usize, height: usize, block: bool) -> usize {
    let at = Scroll {
        top: rows.top_at(top, 100),
        height,
        block,
    };
    rows.top_row(scrolled_with(100, line, rows, at), 100)
}

#[test]
fn blocks_count_as_rows_of_the_scroll_off() {
    let rows = block_rows(&[(10, 4)]);
    assert_eq!(rows.row_of(10, 100), 14);
    assert_eq!(row_for(&rows, 9, 0, 20, true), 0);
    assert_eq!(row_for(&rows, 30, 0, 20, true), 18);
    assert_eq!(row_for(&rows, 11, 14, 20, false), 12);
    assert_eq!(row_for(&rows, 11, 30, 20, true), 12);
}

#[test]
fn the_block_above_the_cursor_line_shows_with_it() {
    let rows = block_rows(&[(10, 4)]);
    assert_eq!(row_for(&rows, 10, 20, 20, true), 10);
    assert_eq!(row_for(&rows, 10, 20, 20, false), 11);
    assert_eq!(row_for(&rows, 10, 0, 20, true), 0);
    let tall = block_rows(&[(10, 30)]);
    assert_eq!(row_for(&tall, 10, 50, 20, true), 37);
    assert_eq!(row_for(&tall, 10, 0, 20, true), 24);
}

#[test]
fn a_top_inside_a_block_keeps_its_place() {
    let rows = block_rows(&[(10, 4)]);
    let at = Scroll {
        top: Top { line: 10, skip: 2 },
        height: 20,
        block: true,
    };
    assert_eq!(scrolled_with(100, 15, &rows, at), Top { line: 10, skip: 2 });
}

#[test]
fn cursor_inside_keeps_the_top() {
    assert_eq!(top_for(100, 10, 5, 20), 5);
    assert_eq!(top_for(100, 8, 5, 20), 5);
    assert_eq!(top_for(100, 21, 5, 20), 5);
}

#[test]
fn cursor_below_scrolls_down_with_scroll_off() {
    assert_eq!(top_for(100, 22, 5, 20), 6);
    assert_eq!(top_for(100, 50, 5, 20), 34);
}

#[test]
fn cursor_above_scrolls_up_with_scroll_off() {
    assert_eq!(top_for(100, 7, 5, 20), 4);
    assert_eq!(top_for(100, 0, 5, 20), 0);
    assert_eq!(top_for(100, 2, 50, 20), 0);
}

#[test]
fn last_line_needs_no_scroll_off_below() {
    assert_eq!(top_for(100, 99, 0, 20), 80);
    assert_eq!(top_for(100, 98, 0, 20), 80);
    assert_eq!(top_for(100, 96, 0, 20), 80);
    assert_eq!(top_for(100, 95, 0, 20), 79);
}

#[test]
fn short_views_shrink_the_scroll_off() {
    assert_eq!(top_for(100, 10, 0, 1), 10);
    assert_eq!(top_for(100, 10, 20, 1), 10);
    assert_eq!(top_for(100, 10, 0, 2), 9);
    assert_eq!(top_for(100, 10, 9, 2), 9);
    assert_eq!(top_for(100, 10, 0, 3), 9);
    assert_eq!(top_for(100, 10, 0, 7), 7);
    assert_eq!(top_for(100, 10, 10, 7), 7);
    assert_eq!(top_for(100, 10, 0, 4), 8);
}

#[test]
fn zero_height_only_clamps_the_top() {
    assert_eq!(top_for(100, 50, 3, 0), 3);
    assert_eq!(top_for(10, 0, 30, 0), 9);
}

#[test]
fn set_view_size_scrolls_and_rejects_unknown_views() {
    let mut editor = Editor::new();
    let doc = editor.open_document(lines(100), None);
    let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.focused_view().height(), 0);
    let at = editor.focused_document().text().line_to_char(50);
    assert_eq!(editor.set_selection(view, Selection::point(at)), Ok(()));
    assert_eq!(editor.focused_view().top(), 0);
    assert_eq!(editor.set_view_size(view, 20, 0), Ok(()));
    assert_eq!(editor.focused_view().height(), 20);
    assert_eq!(editor.focused_view().top(), 34);
    assert_eq!(
        editor.set_view_size(ViewId(9), 5, 0),
        Err(EditorError::UnknownView(ViewId(9)))
    );
}

#[test]
fn edits_scroll_their_view_and_clamp_the_others() {
    let (mut editor, doc, a, b) = two_views(&lines(100).to_string());
    for view in [a, b] {
        assert_eq!(editor.set_view_size(view, 10, 0), Ok(()));
    }
    let end = editor.focused_document().text().len_chars();
    assert_eq!(editor.set_selection(b, Selection::point(end)), Ok(()));
    assert_eq!(editor.view(b).map(View::top), Ok(90));
    let start = editor.document(doc).map_or(0, |d| d.text().line_to_char(5));
    let changes = ChangeSet::from_edits(end, [Edit::delete(start, end)]);
    let tx = Transaction::new(changes.unwrap_or_else(|err| panic!("{err}")))
        .with_selection(Selection::point(start));
    assert_eq!(editor.apply(a, &tx, Instant::now()), Ok(()));
    assert_eq!(editor.view(a).map(View::top), Ok(0));
    assert_eq!(editor.view(b).map(View::top), Ok(5));
}

#[test]
fn a_fresh_document_is_current_at_version_zero() {
    let mut editor = Editor::new();
    let doc = editor.open_document(Rope::from_str("abc"), None);
    assert!(editor.is_current(doc, 0));
    assert!(!editor.is_current(doc, 1));
}

#[test]
fn an_edit_makes_the_old_version_stale() {
    let (mut editor, doc, a, _) = two_views("abc");
    assert_eq!(editor.apply(a, &insert(3, 0, "x"), Instant::now()), Ok(()));
    let new = version(&editor, doc);
    assert_ne!(new, 0);
    assert!(!editor.is_current(doc, 0));
    assert!(editor.is_current(doc, new));
}

#[test]
fn undo_moves_the_version_on() {
    let (mut editor, doc, a, _) = two_views("abc");
    assert_eq!(editor.apply(a, &insert(3, 0, "x"), Instant::now()), Ok(()));
    let edited = version(&editor, doc);
    assert_eq!(editor.undo(a), Ok(true));
    let undone = version(&editor, doc);
    assert!(!editor.is_current(doc, edited));
    assert!(editor.is_current(doc, undone));
}

#[test]
fn a_closed_document_is_never_current() {
    let (mut editor, doc, _, _) = two_views("abc");
    assert_eq!(editor.close_document(doc), Ok(()));
    assert!(!editor.is_current(doc, 0));
}

#[test]
fn undo_scrolls_back_to_the_change() {
    let (mut editor, doc, a, _) = two_views(&lines(100).to_string());
    assert_eq!(editor.set_view_size(a, 10, 0), Ok(()));
    let len = editor.document(doc).map_or(0, |d| d.text().len_chars());
    assert_eq!(editor.set_selection(a, Selection::point(len)), Ok(()));
    assert_eq!(
        editor.apply(a, &insert(len, len, "y"), Instant::now()),
        Ok(())
    );
    assert_eq!(editor.set_selection(a, Selection::point(0)), Ok(()));
    assert_eq!(editor.view(a).map(View::top), Ok(0));
    assert_eq!(editor.undo(a), Ok(true));
    assert_eq!(editor.view(a).map(View::top), Ok(90));
}

fn parses(editor: &mut Editor) -> Vec<(DocumentId, u64, Grammar, Rope, Option<Tree>)> {
    editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Syntax(SyntaxRequest::Parse {
                document,
                version,
                grammar,
                text,
                old,
            }) => Some((document, version, grammar, text, old)),
            _ => None,
        })
        .collect()
}

/// Runs the one parse asked for and gives the editor the answer.
fn parse_now(editor: &mut Editor) -> bool {
    let asked = parses(editor);
    let [(document, version, grammar, text, old)] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    let tree = glyph_syntax::parse(*grammar, text, old.as_ref());
    let tree = tree.unwrap_or_else(|| panic!("no tree"));
    let changed = old
        .as_ref()
        .map(|old| glyph_syntax::Changed::between(old, &tree, text));
    editor
        .parse_result(*document, *version, tree, changed)
        .is_ok()
}

fn grammar(editor: &Editor, doc: DocumentId) -> Option<Grammar> {
    editor
        .document(doc)
        .ok()
        .and_then(Document::syntax)
        .map(Syntax::grammar)
}

fn needs_parse(editor: &Editor, doc: DocumentId) -> bool {
    editor
        .document(doc)
        .ok()
        .and_then(Document::syntax)
        .is_some_and(Syntax::needs_parse)
}

fn rust_view(text: &str) -> (Editor, DocumentId, ViewId) {
    let mut editor = Editor::new();
    let doc = editor.open_document(Rope::from_str(text), Some(PathBuf::from("/a/main.rs")));
    let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    (editor, doc, view)
}

#[test]
fn documents_take_a_grammar_from_their_path() {
    let mut editor = Editor::new();
    let rust = editor.open_document(Rope::new(), Some(PathBuf::from("a.rs")));
    let text = editor.open_document(Rope::new(), Some(PathBuf::from("a.txt")));
    let scratch = editor.open_document(Rope::new(), None);
    assert_eq!(grammar(&editor, rust), Some(Grammar::Rust));
    assert_eq!(grammar(&editor, text), None);
    assert_eq!(grammar(&editor, scratch), None);
    let file = editor.open_file(
        PathBuf::from("/x/Cargo.lock"),
        FileText::new(Rope::new()),
        Place::Focused,
    );
    assert_eq!(grammar(&editor, file), Some(Grammar::Toml));
    assert_eq!(editor.set_path(text, PathBuf::from("b.json")), Ok(()));
    assert_eq!(grammar(&editor, text), Some(Grammar::Json));
    editor.set_languages(Languages::default());
    assert_eq!(grammar(&editor, rust), None);
    editor.set_languages(Languages::builtin());
    assert_eq!(grammar(&editor, rust), Some(Grammar::Rust));
}

#[test]
fn every_builtin_language_has_a_compiled_in_grammar() {
    let mut grammars: Vec<Option<Grammar>> = Languages::builtin()
        .iter()
        .map(|language| Grammar::from_name(&language.grammar))
        .collect();
    grammars.sort_unstable();
    grammars.dedup();
    let files: Vec<Option<Grammar>> = glyph_syntax::GRAMMARS
        .into_iter()
        .filter(|grammar| !grammar.injected_only())
        .map(Some)
        .collect();
    assert_eq!(grammars, files);
}

#[test]
fn one_parse_per_version_and_stale_answers_are_dropped() {
    let (mut editor, doc, view) = rust_view("fn a() {}\n");
    let asked = parses(&mut editor);
    assert_eq!(asked.len(), 1);
    assert_eq!(
        (asked[0].0, asked[0].1, asked[0].2),
        (doc, 0, Grammar::Rust)
    );
    assert!(asked[0].4.is_none());
    assert_eq!(parses(&mut editor).len(), 0);
    let tree = glyph_syntax::parse(Grammar::Rust, &asked[0].3, None);
    let tree = tree.unwrap_or_else(|| panic!("no tree"));
    assert_eq!(
        editor.apply(view, &insert(10, 0, "x"), Instant::now()),
        Ok(())
    );
    assert!(editor.parse_result(doc, 0, tree, None).is_err());
    assert!(needs_parse(&editor, doc));
    assert!(parse_now(&mut editor));
    assert!(!needs_parse(&editor, doc));
    assert_eq!(parses(&mut editor).len(), 0);
}

#[test]
fn edits_move_the_tree_and_the_next_parse_reuses_it() {
    let (mut editor, doc, view) = rust_view("fn a() {}\n");
    assert!(parse_now(&mut editor));
    let parsed = editor
        .document(doc)
        .ok()
        .and_then(Document::syntax)
        .and_then(|syntax| syntax.tree().cloned());
    assert_eq!(
        editor.apply(view, &insert(10, 9, "fn b() {}\n"), Instant::now()),
        Ok(())
    );
    let asked = parses(&mut editor);
    let [(_, 1, _, text, Some(old))] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_ne!(Some(old), parsed.as_ref());
    let reused = glyph_syntax::parse(Grammar::Rust, text, Some(old)).map(|tree| tree.to_sexp());
    let fresh = glyph_syntax::parse(Grammar::Rust, text, None).map(|tree| tree.to_sexp());
    assert_eq!(reused, fresh);
}

#[test]
fn undo_and_redo_edit_the_tree() {
    let (mut editor, doc, view) = rust_view("fn a() {}\n");
    assert!(parse_now(&mut editor));
    assert_eq!(
        editor.apply(view, &insert(10, 3, "bc"), Instant::now()),
        Ok(())
    );
    assert!(parse_now(&mut editor));
    assert_eq!(editor.undo(view), Ok(true));
    assert!(needs_parse(&editor, doc));
    assert!(parse_now(&mut editor));
    assert_eq!(editor.redo(view), Ok(true));
    assert!(needs_parse(&editor, doc));
    assert!(parse_now(&mut editor));
    let names: Vec<&str> = editor
        .highlights(view, 0..1)
        .iter()
        .map(|span| span.highlight.name())
        .collect();
    assert_eq!(
        names,
        [
            "keyword",
            "function",
            "punctuation.bracket",
            "punctuation.bracket"
        ]
    );
    assert_eq!(text(&editor, doc), "fn bca() {}\n");
}

#[test]
fn highlights_are_kept_until_text_tree_or_lines_change() {
    let (mut editor, _, view) = rust_view("fn a() {}\nfn b() {}\n");
    let unparsed = editor.highlights(view, 0..2);
    assert_eq!(unparsed.len(), 0);
    assert!(parse_now(&mut editor));
    let first = editor.highlights(view, 0..2);
    assert_ne!(first.len(), 0);
    assert!(Arc::ptr_eq(&first, &editor.highlights(view, 0..2)));
    let one_line = editor.highlights(view, 0..1);
    assert!(!Arc::ptr_eq(&first, &one_line));
    assert!(one_line.len() < first.len());
    assert_eq!(
        editor.apply(view, &insert(20, 0, "x"), Instant::now()),
        Ok(())
    );
    let edited = editor.highlights(view, 0..1);
    assert!(!Arc::ptr_eq(&one_line, &edited));
    assert_eq!(edited[0].bytes, 1..3);
    assert!(parse_now(&mut editor));
    let reparsed = editor.highlights(view, 0..1);
    assert!(!Arc::ptr_eq(&edited, &reparsed));
    assert_eq!(reparsed[0].highlight.name(), "function.call");
}

#[test]
fn each_view_keeps_its_own_highlights_until_it_closes() {
    let (mut editor, _, first) = rust_view("fn a() {}\nfn b() {}\nfn c() {}\n");
    assert!(parse_now(&mut editor));
    let second = editor
        .split_view(Axis::Vertical)
        .unwrap_or_else(|err| panic!("{err}"));
    let top = editor.highlights(first, 0..1);
    let below = editor.highlights(second, 1..3);
    assert!(Arc::ptr_eq(&top, &editor.highlights(first, 0..1)));
    assert!(Arc::ptr_eq(&below, &editor.highlights(second, 1..3)));
    assert_eq!(editor.close_view(second), Ok(()));
    assert!(editor.caches.highlighted().borrow().contains_key(&second));
    let again = editor.highlights(first, 0..2);
    assert!(!Arc::ptr_eq(&top, &again));
    let kept = editor.caches.highlighted().borrow();
    assert_eq!(kept.keys().collect::<Vec<_>>(), [&first]);
}

fn edit(editor: &Editor, doc: DocumentId, edit: Edit) -> Transaction {
    let len = editor.document(doc).map_or(0, |doc| doc.text().len_chars());
    let changes = ChangeSet::from_edits(len, [edit]);
    Transaction::new(changes.unwrap_or_else(|err| panic!("{err}")))
}

fn line_start(editor: &Editor, doc: DocumentId, line: usize) -> usize {
    editor
        .document(doc)
        .map_or(0, |doc| doc.text().line_to_char(line))
}

fn queried(editor: &Editor, doc: DocumentId) -> usize {
    editor.documents[&doc].line_spans.borrow().queried
}

fn cached(editor: &Editor, doc: DocumentId) -> Vec<usize> {
    editor.documents[&doc].line_spans.borrow().cached()
}

type Step = (&'static str, Box<dyn Fn(&Editor) -> Edit>);

fn numbered_fns(count: usize) -> String {
    (0..count)
        .map(|n| format!("fn a{n}() {{}}\n"))
        .collect::<Vec<_>>()
        .concat()
}

fn assert_fresh(editor: &Editor, doc: DocumentId, view: ViewId, step: &str) {
    let document = &editor.documents[&doc];
    let Some(syntax) = document.syntax() else {
        panic!("no syntax");
    };
    let expected = highlight_lines(syntax, document.text(), 0..40);
    assert_eq!(&*editor.highlights(view, 0..40), &expected[..], "{step}");
}

#[test]
fn kept_line_highlights_match_a_fresh_query_through_edits_and_parses() {
    let source = "/// Doc.\nfn a() {\n    let s = \"x\ny\";\n    /* c */ 1\n}\n\n#[derive(Debug)]\nstruct S { x: i32 }\n";
    let (mut editor, doc, view) = rust_view(source);
    assert!(parse_now(&mut editor));
    assert_fresh(&editor, doc, view, "parsed");
    let steps: Vec<Step> = vec![
        (
            "typed char",
            Box::new(move |e| Edit::insert(line_start(e, doc, 1) + 4, "b")),
        ),
        (
            "new line",
            Box::new(move |e| Edit::insert(line_start(e, doc, 2), "\n")),
        ),
        (
            "joined lines",
            Box::new(move |e| Edit::delete(line_start(e, doc, 3) - 1, line_start(e, doc, 3))),
        ),
        (
            "multi-line delete",
            Box::new(move |e| Edit::delete(line_start(e, doc, 4) + 2, line_start(e, doc, 7) + 3)),
        ),
        (
            "opened comment",
            Box::new(move |e| Edit::insert(line_start(e, doc, 1), "/*")),
        ),
        (
            "opened string",
            Box::new(move |e| Edit::insert(line_start(e, doc, 0), "\"")),
        ),
    ];
    for (step, make) in &steps {
        let tx = edit(&editor, doc, make(&editor));
        assert_eq!(editor.apply(view, &tx, Instant::now()), Ok(()), "{step}");
        assert_fresh(&editor, doc, view, step);
        assert!(parse_now(&mut editor), "{step}");
        assert_fresh(&editor, doc, view, &format!("{step}, parsed"));
    }
    while editor.undo(view) == Ok(true) {
        assert_fresh(&editor, doc, view, "undo");
        assert!(parse_now(&mut editor));
        assert_fresh(&editor, doc, view, "undo, parsed");
    }
    assert_eq!(text(&editor, doc), source);
    while editor.redo(view) == Ok(true) {
        assert_fresh(&editor, doc, view, "redo");
    }
    assert!(parse_now(&mut editor));
    assert_fresh(&editor, doc, view, "redo, parsed");
}

#[test]
fn kept_line_highlights_match_a_fresh_query_with_injected_layers() {
    let source = "<p>\n<?php echo 1; ?>\n<script>\nlet a = \"x\";\nf(a);\n</script>\n<style>\n.b { c: d; }\n</style>\n</p>\n";
    let mut editor = Editor::new();
    let doc = editor.open_document(Rope::from_str(source), Some(PathBuf::from("/a/page.php")));
    let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    assert!(parse_now(&mut editor));
    assert_fresh(&editor, doc, view, "parsed");
    let script = source.find("<script>").unwrap_or_default();
    let steps: Vec<Step> = vec![
        (
            "typed in the script",
            Box::new(move |e| Edit::insert(line_start(e, doc, 3) + 9, "y")),
        ),
        (
            "opened a string in the script",
            Box::new(move |e| Edit::insert(line_start(e, doc, 4), "\"")),
        ),
        (
            "typed before the script",
            Box::new(move |e| Edit::insert(line_start(e, doc, 1), "<b>")),
        ),
        (
            "removed the script tag",
            Box::new(move |_| Edit::delete(script + 3, script + 3 + "<script>".len())),
        ),
        (
            "typed in the style",
            Box::new(move |e| Edit::insert(line_start(e, doc, 7) + 3, "x")),
        ),
    ];
    for (step, make) in &steps {
        let tx = edit(&editor, doc, make(&editor));
        assert_eq!(editor.apply(view, &tx, Instant::now()), Ok(()), "{step}");
        assert!(parse_now(&mut editor), "{step}");
        assert_fresh(&editor, doc, view, &format!("{step}, parsed"));
    }
    while editor.undo(view) == Ok(true) {
        assert!(parse_now(&mut editor));
        assert_fresh(&editor, doc, view, "undo, parsed");
    }
    assert_eq!(text(&editor, doc), source);
}

#[test]
fn a_comment_turned_into_a_doc_comment_and_back_changes_on_all_its_lines() {
    for (path, source, typed, names) in [
        (
            "/a/main.rs",
            "/* a\n b\n*/\nfn a() {}\n",
            2,
            ["comment", "comment.documentation"],
        ),
        (
            "/a/main.rs",
            "/** a\n b\n*/\nfn a() {}\n",
            2,
            ["comment.documentation", "comment"],
        ),
        (
            "/a/notes.md",
            "text\n\n```rust\n/* a\n b\n*/\nfn a() {}\n```\n",
            "text\n\n```rust\n/*".len(),
            ["comment", "comment.documentation"],
        ),
    ] {
        let mut editor = Editor::new();
        let doc = editor.open_document(Rope::from_str(source), Some(PathBuf::from(path)));
        let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
        let body = source.find(" b\n").unwrap_or_default();
        let line = source[..body].lines().count();
        let name = |editor: &Editor| {
            let spans = editor.highlights(view, line..line + 1);
            spans.first().map(|span| span.highlight.name())
        };
        assert!(parse_now(&mut editor));
        assert_eq!(name(&editor), Some(names[0]), "{source}");
        let tx = edit(&editor, doc, Edit::insert(typed, "*"));
        assert_eq!(editor.apply(view, &tx, Instant::now()), Ok(()));
        assert_fresh(&editor, doc, view, source);
        assert!(parse_now(&mut editor));
        assert_eq!(name(&editor), Some(names[1]), "{source}");
        assert_fresh(&editor, doc, view, source);
        assert_eq!(editor.undo(view), Ok(true));
        let _ = editor.highlights(view, 0..40);
        assert!(parse_now(&mut editor));
        assert_eq!(name(&editor), Some(names[0]), "{source}");
        assert_fresh(&editor, doc, view, source);
    }
}

#[test]
fn injected_languages_resolve_through_the_language_table() {
    let mut editor = Editor::new();
    let names = editor.language_names();
    assert_eq!(names.grammar("javascript"), Some(Grammar::Javascript));
    assert_eq!(names.grammar("htm"), Some(Grammar::Html));
    assert_eq!(names.grammar("typescriptreact"), Some(Grammar::Tsx));
    let user = Languages::parse(
        "[[language]]\nname = \"css\"\ngrammar = \"scss\"\nfile-types = [\"css\"]\n",
        std::path::Path::new("languages.toml"),
        &glyph_syntax::GRAMMARS.map(Grammar::name),
    )
    .unwrap_or_else(|errors| panic!("{errors:?}"));
    editor.set_languages(Languages::builtin().merged(&user));
    assert_eq!(editor.language_names().grammar("css"), Some(Grammar::Scss));
}

#[test]
fn a_typed_char_queries_its_line_only() {
    let source = numbered_fns(50);
    let (mut editor, doc, view) = rust_view(&source);
    assert!(parse_now(&mut editor));
    let _ = editor.highlights(view, 0..50);
    let before = queried(&editor, doc);
    let tx = edit(
        &editor,
        doc,
        Edit::insert(line_start(&editor, doc, 10) + 4, "x"),
    );
    assert_eq!(editor.apply(view, &tx, Instant::now()), Ok(()));
    let _ = editor.highlights(view, 0..50);
    assert_eq!(queried(&editor, doc), before + 1);
    assert!(parse_now(&mut editor));
    assert_fresh(&editor, doc, view, "parsed");
    assert!(queried(&editor, doc) <= before + 2);
}

#[test]
fn split_views_far_apart_keep_their_lines() {
    let source = numbered_fns(300);
    let (mut editor, doc, first) = rust_view(&source);
    assert!(parse_now(&mut editor));
    let second = editor
        .split_view(Axis::Vertical)
        .unwrap_or_else(|err| panic!("{err}"));
    let _ = editor.highlights(first, 0..20);
    let _ = editor.highlights(second, 250..270);
    let before = queried(&editor, doc);
    assert_eq!(before, 40);
    let tx = edit(
        &editor,
        doc,
        Edit::insert(line_start(&editor, doc, 5) + 4, "x"),
    );
    assert_eq!(editor.apply(first, &tx, Instant::now()), Ok(()));
    let _ = editor.highlights(first, 0..20);
    let _ = editor.highlights(second, 250..270);
    assert_eq!(queried(&editor, doc), before + 1);
    let _ = editor.highlights(first, 100..120);
    let kept = cached(&editor, doc);
    assert!(
        kept.iter()
            .all(|line| (80..140).contains(line) || (230..290).contains(line)),
        "{kept:?}"
    );
    assert!(kept.contains(&250) && kept.contains(&100));
}

#[test]
fn a_grammar_change_starts_the_highlights_over() {
    let (mut editor, doc, view) = rust_view("a = 1\n");
    assert!(parse_now(&mut editor));
    let _ = editor.highlights(view, 0..2);
    assert_ne!(cached(&editor, doc), Vec::<usize>::new());
    assert_eq!(editor.set_path(doc, PathBuf::from("/a/x.toml")), Ok(()));
    assert_eq!(cached(&editor, doc), Vec::<usize>::new());
}

#[test]
fn writing_to_a_new_path_switches_the_grammar() {
    let (mut editor, doc, _) = rust_view("a = 1\n");
    assert!(parse_now(&mut editor));
    assert_eq!(editor.set_path(doc, PathBuf::from("/a/x.toml")), Ok(()));
    assert_eq!(grammar(&editor, doc), Some(Grammar::Toml));
    let asked = parses(&mut editor);
    let [(_, 0, Grammar::Toml, _, None)] = asked.as_slice() else {
        panic!("{asked:?}");
    };
}

#[test]
fn highlights_skip_long_lines_and_lines_past_the_end() {
    let long = format!("// {}\n", "x".repeat(HIGHLIGHT_LINE_LIMIT));
    let (mut editor, _, view) = rust_view(&format!("fn a() {{}}\n{long}// c\n"));
    assert_eq!(editor.highlights(view, 0..3).len(), 0);
    assert!(parse_now(&mut editor));
    let spans: Vec<(usize, &str)> = editor
        .highlights(view, 0..9)
        .iter()
        .map(|span| (span.bytes.start, span.highlight.name()))
        .collect();
    let third = 10 + long.len();
    assert_eq!(
        spans,
        [
            (0, "keyword"),
            (3, "function"),
            (4, "punctuation.bracket"),
            (7, "punctuation.bracket"),
            (third, "comment"),
        ]
    );
    assert_eq!(editor.highlights(ViewId(99), 0..3).len(), 0);
}

fn named(root: &str, home: Option<&str>) -> Option<String> {
    let mut editor = Editor::new();
    editor.set_home(home.map(PathBuf::from));
    editor.set_directories(PathBuf::from(root), PathBuf::from(root));
    editor.project_name()
}

#[test]
fn project_name_is_the_last_component_of_the_root() {
    assert_eq!(named("/p/glyph", Some("/home/u")), Some("glyph".to_owned()));
    assert_eq!(
        named("/home/u/code/glyph/", Some("/home/u")),
        Some("glyph".to_owned())
    );
    assert_eq!(named("/p/glyph", None), Some("glyph".to_owned()));
}

#[test]
fn project_name_is_none_for_no_project() {
    assert_eq!(named("", Some("/home/u")), None);
    assert_eq!(named("/", Some("/home/u")), None);
    assert_eq!(named("/home/u", Some("/home/u")), None);
    assert_eq!(named("/home/u/", Some("/home/u")), None);
    assert_eq!(named("/", None), None);
    assert_eq!(named("/home/u", None), Some("u".to_owned()));
}

#[test]
fn project_name_is_lossy_utf8() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let mut editor = Editor::new();
    let root = Path::new("/p").join(OsStr::from_bytes(b"gl\xffph"));
    editor.set_directories(root.clone(), root);
    assert_eq!(editor.project_name(), Some("gl\u{fffd}ph".to_owned()));
}

#[test]
fn project_name_of_a_remote_glyph_leaves_out_the_hosts_home() {
    let target = glyph_remote::Target::parse(b"ssh://host/~").unwrap_or_else(|err| panic!("{err}"));
    let mut editor = Editor::new();
    editor.set_home(Some(PathBuf::from("/home/local")));
    editor.set_remote(Some(&target));
    editor.set_remote_home(Some(PathBuf::from("/home/far")));
    editor.set_directories(PathBuf::from("/home/far"), PathBuf::from("/home/far"));
    assert_eq!(editor.project_name(), None);
    editor.set_directories(PathBuf::from("/home/local"), PathBuf::from("/home/local"));
    assert_eq!(editor.project_name(), Some("local".to_owned()));
}

#[test]
fn serials_rise_by_one_and_views_get_no_number_twice() {
    let mut serials = Serials::default();
    assert_eq!([0; 3].map(|_| serials.next_hits()), [1, 2, 3]);
    assert_eq!([0; 3].map(|_| serials.next_hints()), [1, 2, 3]);
    assert_eq!(serials.peek_view(), 1);
    assert_eq!(serials.next_view(), ViewId(1));
    assert_eq!(serials.peek_view(), 2);
    serials.skip_views_to(7);
    assert_eq!(serials.next_view(), ViewId(7));
    serials.skip_views_to(3);
    assert_eq!(serials.next_view(), ViewId(8));
}

#[test]
fn a_cleared_message_is_gone() {
    let mut editor = Editor::new();
    editor.set_message("saved");
    editor.clear_message();
    assert_eq!(editor.message(), None);
}

#[test]
fn a_selection_is_offered_again_once_the_caches_are_forgotten() {
    let (mut editor, doc, _, _) = two_views("ab");
    let offered = (doc, 0, Range::new(0, 2));
    assert!(editor.histories.offer(offered));
    assert!(!editor.histories.offer(offered));
    editor.forget_view_caches();
    assert!(editor.histories.offer(offered));
}

#[test]
fn a_short_line_far_into_a_text_is_highlighted() {
    let (mut editor, doc, _) = rust_view(&"// a\n".repeat(2000));
    assert!(parse_now(&mut editor));
    let document = &editor.documents[&doc];
    let syntax = document
        .syntax
        .as_ref()
        .unwrap_or_else(|| panic!("no syntax"));
    let spans = highlight_lines(syntax, &document.rope, 1900..1901);
    assert_eq!(spans.len(), 1);
}

#[test]
fn only_lines_over_the_limit_are_not_highlighted() {
    for (bytes, spans) in [(4096, 1), (4097, 0), (6000, 0)] {
        let line = format!("//{}\n", "x".repeat(bytes - 3));
        let (mut editor, doc, _) = rust_view(&line);
        assert!(parse_now(&mut editor));
        let document = &editor.documents[&doc];
        let syntax = document
            .syntax
            .as_ref()
            .unwrap_or_else(|| panic!("no syntax"));
        let found = highlight_lines(syntax, &document.rope, 0..1);
        assert_eq!(found.len(), spans, "{bytes} bytes");
    }
}

/// 100 lines in a view of 10 rows from `top`, the cursor on `cursor`.
fn placed(top: usize, cursor: usize) -> (Editor, ViewId) {
    let (mut editor, doc, view, _) = two_views(&lines(100).to_string());
    assert_eq!(editor.set_view_size(view, 10, 80), Ok(()));
    let at = editor.documents[&doc].rope.line_to_char(cursor);
    let v = editor
        .views
        .get_mut(&view)
        .unwrap_or_else(|| panic!("no view"));
    v.selection = Selection::point(at);
    v.top = Top::line(top);
    (editor, view)
}

#[test]
fn inlays_scroll_only_a_wrapped_view_that_shows_its_cursor() {
    for (wrap, cursor, scrolled) in [(false, 20, 20), (true, 50, 20), (true, 20, 17)] {
        let (mut editor, view) = placed(20, cursor);
        assert_eq!(editor.set_view_width(view, 800.0), Ok(()));
        editor.set_measure(Measure::cells(10.0, 4));
        editor.set_soft_wrap(wrap);
        let doc = {
            let v = editor
                .views
                .get_mut(&view)
                .unwrap_or_else(|| panic!("no view"));
            v.top = Top::line(20);
            v.document
        };
        assert_eq!(editor.wraps(view), wrap);
        assert_eq!(
            editor.set_inlays(doc, InlaySource::Test, Vec::new()),
            Ok(())
        );
        assert_eq!(
            editor.view(view).map(View::anchor),
            Ok(Top::line(scrolled)),
            "{wrap} {cursor}"
        );
    }
}

#[test]
fn blocks_holding_the_cursor_scroll_only_from_the_start_to_a_cursor_shown() {
    for (top, cursor) in [(0, 50), (20, 20)] {
        let (mut editor, view) = placed(top, cursor);
        let blocks = vec![Block {
            line: 90,
            rows: [VirtualRow::default()].into(),
        }];
        assert_eq!(
            editor.set_blocks_holding_cursor(view, BlockSource::Test, blocks),
            Ok(())
        );
        assert_eq!(
            editor.view(view).map(View::anchor),
            Ok(Top::line(top)),
            "{top} {cursor}"
        );
    }
}

#[test]
fn nothing_drawn_is_kept_once_the_caches_are_forgotten() {
    let (mut editor, _, view) = rust_view("fn a() {}\n");
    assert!(parse_now(&mut editor));
    assert_ne!(editor.highlights(view, 0..1).len(), 0);
    assert!(editor.caches.highlighted().borrow().contains_key(&view));
    editor.forget_view_caches();
    assert!(editor.caches.highlighted().borrow().is_empty());
}

#[test]
fn a_view_without_rows_shows_no_cursor() {
    let (mut editor, _, view, _) = two_views("a\nb\n");
    for (rows, shown) in [(0, false), (1, true)] {
        assert_eq!(editor.set_view_size(view, rows, 80), Ok(()));
        assert_eq!(editor.cursor_line_shown(&editor.views[&view]), shown);
    }
}
