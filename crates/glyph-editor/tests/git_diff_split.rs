use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use glyph_core::{Edit, Rope, Selection};
use glyph_editor::{
    Axis, ChangesBase, DiffMark, Direction, DocumentId, Editor, EditorError, FileText, Measure,
    Mode, Place, ReadOnly, Role, Top, ViewId, ViewRow, cursor_position,
};
use glyph_git::{EntryKind, Status};

use crate::common::{keys, run, try_keys};
use crate::git_hunks::{base, diffed, git_on, hunk_editor};
use crate::git_status::{entry, open_asked, opened, picker_select};

const HEAD: &str = "a\nb\nc\nd\ne\nf\ng\n";

fn split(editor: &mut Editor) {
    run(editor, "git_diff_split", 1, Instant::now());
    let _ = editor.take_requests();
}

/// The base view and the document's view, after the only pair opened.
fn pair(editor: &Editor) -> (ViewId, ViewId) {
    let leaves = editor.layout().leaves();
    let base = leaves
        .iter()
        .position(|&view| document(editor, view).name().contains(" @ "))
        .unwrap_or_else(|| panic!("no base view"));
    (leaves[base], leaves[base + 1])
}

fn document(editor: &Editor, view: ViewId) -> &glyph_editor::Document {
    editor
        .view(view)
        .and_then(|v| editor.document(v.document()))
        .unwrap_or_else(|err| panic!("{err}"))
}

/// `text` against `head`, unstaged, its base beside it.
fn beside(head: &str, text: &str) -> (Editor, ViewId, ViewId) {
    let mut editor = hunk_editor(
        Mode::Normal,
        head,
        head,
        &format!("#[{}|]#{}", &text[..1], &text[1..]),
    );
    split(&mut editor);
    let (base, view) = pair(&editor);
    (editor, base, view)
}

/// Every row of the view: a line's text, `~` for a filler row.
fn rows(editor: &Editor, view: ViewId) -> Vec<String> {
    let rows = editor.view_rows(view).unwrap_or_else(|err| panic!("{err}"));
    rows.rows_from(Top::default(), 1000)
        .into_iter()
        .map(|row| match row {
            ViewRow::Line { line, part: 0 } => {
                rows.text().line(line).to_string().trim_end().to_owned()
            }
            ViewRow::Line { .. } => "…".to_owned(),
            ViewRow::Virtual { line, index } => {
                let row = rows
                    .map()
                    .virtual_row(line, index, rows.lines())
                    .unwrap_or_else(|| panic!("no row"));
                assert_eq!(
                    row.background,
                    Some(Role::Diff {
                        mark: DiffMark::Filler,
                        staged: false
                    })
                );
                "~".to_owned()
            }
        })
        .collect()
}

fn lines(count: usize) -> String {
    (0..count).fold(String::new(), |mut text, n| {
        let _ = writeln!(text, "line {n}");
        text
    })
}

fn sized(editor: &mut Editor, views: [ViewId; 2], height: usize) {
    for view in views {
        assert_eq!(editor.set_view_size(view, height, 40), Ok(()));
    }
    let _ = editor.take_requests();
}

fn top(editor: &Editor, view: ViewId) -> usize {
    let v = editor.view(view).unwrap_or_else(|err| panic!("{err}"));
    v.top_row(document(editor, view).text().len_lines())
}

fn cursor_line(editor: &Editor, view: ViewId) -> usize {
    let v = editor.view(view).unwrap_or_else(|err| panic!("{err}"));
    let text = document(editor, view).text().slice(..);
    text.char_to_line(cursor_position(text, v.selection().primary()))
}

fn insert(editor: &mut Editor, at: usize, text: &str) {
    let tx = glyph_core::Transaction::new(
        glyph_core::ChangeSet::from_edits(
            editor.focused_document().text().len_chars(),
            [Edit::insert(at, text)],
        )
        .unwrap_or_else(|err| panic!("{err}")),
    );
    let view = editor.focused();
    editor
        .apply(view, &tx, Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
}

fn documents_named(editor: &Editor, part: &str) -> usize {
    editor
        .documents()
        .filter(|(_, doc)| doc.name().contains(part))
        .count()
}

#[test]
fn the_base_opens_left_of_the_document_which_keeps_the_focus() {
    let (editor, base, view) = beside(HEAD, "a\nB\nc\nd\nf\ng\nx\n");
    assert_eq!(editor.focused(), view);
    let doc = document(&editor, base);
    assert_eq!(doc.name(), "/r/a.rs @ HEAD");
    assert_eq!(doc.text(), HEAD);
    assert_eq!(doc.read_only(), Some(ReadOnly::Generated));
    assert_eq!(doc.language(), document(&editor, view).language());
}

#[test]
fn the_base_opens_as_high_and_wide_as_the_document() {
    let mut editor = hunk_editor(Mode::Normal, HEAD, HEAD, "#[a|]#\n");
    let view = editor.focused();
    assert_eq!(editor.set_view_size(view, 20, 80), Ok(()));
    split(&mut editor);
    let (base, _) = pair(&editor);
    let size = editor.view(base).map(|v| (v.height(), v.width()));
    assert_eq!(size, Ok((20, 80)));
}

#[test]
fn filler_rows_keep_equal_lines_side_by_side() {
    let (editor, base, view) = beside(HEAD, "a\nB\nX\nc\nd\nf\ng\nx\n");
    assert_eq!(
        rows(&editor, base),
        ["a", "b", "~", "c", "d", "e", "f", "g", "~", ""]
    );
    assert_eq!(
        rows(&editor, view),
        ["a", "B", "X", "c", "d", "~", "f", "g", "x", ""]
    );
}

#[test]
fn each_side_draws_its_own_changed_lines_and_words() {
    let (editor, base, view) = beside("let a = one;\nb\n", "let a = two;\nb\nc\n");
    let old = editor.shown_changes(base, &(0..3));
    assert_eq!(old.len(), 1);
    assert_eq!(
        (old[0].line_mark, old[0].word_mark),
        (DiffMark::Old, DiffMark::OldWord)
    );
    assert_eq!(old[0].lines, 0..1);
    assert_eq!(old[0].words.map(<[_]>::len), Some(1));
    let new = editor.shown_changes(view, &(0..4));
    let marks: Vec<_> = new.iter().map(|c| (c.lines.clone(), c.line_mark)).collect();
    assert_eq!(marks, [(0..1, DiffMark::New), (2..3, DiffMark::New)]);
}

#[test]
fn an_edit_moves_the_fillers_and_a_new_base_changes_the_text() {
    let (mut editor, base_view, view) = beside(HEAD, "a\nb\nc\nd\ne\nf\ng\n");
    insert(&mut editor, 2, "new\n");
    let _ = editor.take_requests();
    let expected = ["a", "~", "b", "c", "d", "e", "f", "g", ""];
    assert_eq!(rows(&editor, base_view), expected, "before the diff");
    diffed(&mut editor, HEAD, HEAD);
    let _ = editor.take_requests();
    assert_eq!(rows(&editor, base_view), expected);
    let text = editor.focused_document().text().to_string();
    let id = editor.focused_view().document();
    assert!(editor.set_git_base(id, 2, Some(base(&text, &text))));
    let _ = editor.take_requests();
    assert_eq!(document(&editor, base_view).text(), HEAD, "until its diff");
    diffed(&mut editor, &text, &text);
    let _ = editor.take_requests();
    assert_eq!(document(&editor, base_view).text(), &Rope::from_str(&text));
    assert_eq!(
        document(&editor, base_view).read_only(),
        Some(ReadOnly::Generated)
    );
    assert_eq!(rows(&editor, base_view), rows(&editor, view));
}

#[test]
fn either_view_scrolls_the_other() {
    let head = lines(100);
    let text = head.replacen("line 10\n", "line 10\nx\ny\nz\n", 1);
    let (mut editor, base, view) = beside(&head, &text);
    sized(&mut editor, [base, view], 10);
    assert_eq!(editor.scroll_view(view, 30), Ok(true));
    let _ = editor.take_requests();
    assert_eq!((top(&editor, view), top(&editor, base)), (30, 30));
    assert_eq!(editor.view(base).map(glyph_editor::View::top), Ok(27));
    assert_eq!(editor.scroll_view(base, -18), Ok(true));
    let _ = editor.take_requests();
    assert_eq!((top(&editor, view), top(&editor, base)), (12, 12));
    assert_eq!(editor.focused(), view);
    let row = cursor_line(&editor, view);
    assert!((12..22).contains(&row), "the cursor stays in view: {row}");
}

#[test]
fn the_cursor_takes_the_other_views_cursor_to_the_line_beside() {
    let head = lines(100);
    let text = head.replacen("line 10\n", "line 10\nx\ny\nz\n", 1);
    let (mut editor, base, view) = beside(&head, &text);
    sized(&mut editor, [base, view], 10);
    run(&mut editor, "move_line_down", 50, Instant::now());
    let _ = editor.take_requests();
    assert_eq!(
        (cursor_line(&editor, view), cursor_line(&editor, base)),
        (50, 47)
    );
    assert_eq!(top(&editor, view), top(&editor, base));
    editor.focus_direction(Direction::Left);
    assert_eq!(editor.focused(), base);
    run(&mut editor, "move_line_up", 40, Instant::now());
    let _ = editor.take_requests();
    assert_eq!(
        (cursor_line(&editor, view), cursor_line(&editor, base)),
        (7, 7)
    );
    assert_eq!(top(&editor, view), top(&editor, base));
}

#[test]
fn hunk_motions_work_in_the_base_text() {
    let (mut editor, base, view) = beside(HEAD, "a\nB\nc\nd\nf\ng\nx\n");
    assert_eq!(editor.focus(base), Ok(()));
    let mut seen = Vec::new();
    for _ in 0..3 {
        run(&mut editor, "goto_next_change", 1, Instant::now());
        let _ = editor.take_requests();
        seen.push((cursor_line(&editor, base), cursor_line(&editor, view)));
    }
    assert_eq!(seen, [(1, 1), (4, 3), (6, 5)]);
    run(&mut editor, "goto_prev_change", 2, Instant::now());
    assert_eq!(cursor_line(&editor, base), 1);
}

#[test]
fn the_command_again_or_closing_either_view_ends_the_pair() {
    let text = "a\nB\nX\nc\nd\ne\nf\ng\n";
    let after = |act: &dyn Fn(&mut Editor, ViewId, ViewId)| {
        let (mut editor, base, view) = beside(HEAD, text);
        act(&mut editor, base, view);
        let _ = editor.take_requests();
        assert_eq!(documents_named(&editor, " @ "), 0, "the base text goes");
        let left = editor.layout().leaves().contains(&view);
        assert!(!editor.layout().leaves().contains(&base));
        (editor, left, view)
    };
    let (editor, left, view) = after(&|editor, _, _| split(editor));
    assert!(left && editor.focused() == view);
    assert_eq!(editor.view(view).map(|v| v.rows().is_empty()), Ok(true));
    let (editor, left, view) = after(&|editor, base, _| {
        assert_eq!(editor.focus(base), Ok(()));
        split(editor);
    });
    assert!(left && editor.focused() == view);
    let (_, left, _) = after(&|editor, base, _| assert_eq!(editor.close_view(base), Ok(())));
    assert!(left);
    let (_, left, _) = after(&|editor, _, view| assert_eq!(editor.close_view(view), Ok(())));
    assert!(!left);
}

#[test]
fn the_last_view_left_of_a_pair_shows_the_document() {
    let (mut editor, base, view) = beside(HEAD, "a\nB\nc\nd\ne\nf\ng\n");
    let id = document_of(&editor, view);
    assert_eq!(editor.focus(base), Ok(()));
    editor.close_other_views();
    let _ = editor.take_requests();
    assert_eq!(editor.layout().leaves(), [base]);
    assert_eq!(editor.focused_view().document(), id);
    assert_eq!(documents_named(&editor, " @ "), 0);
}

fn document_of(editor: &Editor, view: ViewId) -> DocumentId {
    editor
        .view(view)
        .map_or_else(|err| panic!("{err}"), glyph_editor::View::document)
}

#[test]
fn another_file_in_the_documents_view_ends_the_pair() {
    let (mut editor, base, view) = beside(HEAD, "a\nB\nc\nd\ne\nf\ng\n");
    editor.open_file(
        PathBuf::from("/r/other.rs"),
        FileText::new(Rope::from_str("x\n")),
        Place::Focused,
    );
    let _ = editor.take_requests();
    assert!(!editor.layout().leaves().contains(&base));
    assert_eq!(editor.focused(), view);
}

#[test]
fn closing_the_base_buffer_ends_the_pair_and_it_is_in_no_list() {
    let (mut editor, base, view) = beside(HEAD, "a\nB\nc\nd\ne\nf\ng\n");
    let id = document_of(&editor, base);
    assert!(!editor.tabs().contains(&id));
    assert_eq!(editor.focus(base), Ok(()));
    run(&mut editor, "buffer_close", 1, Instant::now());
    let _ = editor.take_requests();
    assert!(!editor.layout().leaves().contains(&base));
    assert_eq!(editor.focused(), view);
    assert_eq!(documents_named(&editor, " @ "), 0);
}

#[test]
fn a_split_off_a_side_has_no_fillers() {
    let (mut editor, _, _) = beside(HEAD, "a\nc\nd\ne\nf\ng\n");
    let other = editor
        .split_view(Axis::Horizontal)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.view(other).map(|v| v.rows().is_empty()), Ok(true));
}

#[test]
fn the_base_text_refuses_edits() {
    let (mut editor, base, _) = beside(HEAD, "a\nB\nc\nd\ne\nf\ng\n");
    assert_eq!(editor.focus(base), Ok(()));
    let invocation = glyph_editor::Invocation::new(Instant::now());
    assert_eq!(
        editor.run("delete_selection", invocation),
        Err(EditorError::ReadOnly(ReadOnly::Generated))
    );
    assert_eq!(document(&editor, base).text(), HEAD);
}

#[test]
fn the_inline_toggle_turns_the_pair_into_inline_changes() {
    let (mut editor, base, view) = beside(HEAD, "a\nB\nc\nd\ne\nf\ng\n");
    assert!(!editor.focused_view().changes_shown());
    run(&mut editor, "git_diff_toggle", 1, Instant::now());
    let _ = editor.take_requests();
    assert!(!editor.layout().leaves().contains(&base));
    assert_eq!(editor.focused(), view);
    assert_eq!(
        editor.focused_view().changes_base(),
        Some(ChangesBase::Head)
    );
    split(&mut editor);
    let (_, view) = pair(&editor);
    assert_eq!(rows(&editor, view).len(), 8, "no inline rows in a pair");
}

#[test]
fn a_file_without_changes_known_and_a_narrow_view_are_refused() {
    let mut editor = git_on();
    split(&mut editor);
    assert_eq!(editor.message(), Some("not a git file"));
    let mut editor = hunk_editor(Mode::Normal, HEAD, HEAD, "#[a|]#\n");
    let view = editor.focused();
    assert_eq!(editor.set_view_size(view, 20, 12), Ok(()));
    let count = editor.layout().leaves().len();
    assert_eq!(editor.toggle_diff_split(view), Err(EditorError::NoRoom));
    assert_eq!(editor.layout().leaves().len(), count);
}

#[test]
fn wrapped_lines_stay_beside_each_other_at_the_narrower_width() {
    let head = "aaaa bbbb cccc\nx\nend\n";
    let text = "aaaa bbbb cccc\nxxxx yyyy zzzz\nend\n";
    let (mut editor, base, view) = beside(head, text);
    editor.set_measure(Measure::cells(10.0, 4));
    editor.set_soft_wrap(true);
    assert_eq!(editor.set_view_width(base, 101.0), Ok(()));
    assert_eq!(editor.set_view_width(view, 201.0), Ok(()));
    assert_eq!(
        rows(&editor, base),
        ["aaaa bbbb cccc", "…", "x", "~", "end", ""]
    );
    assert_eq!(
        rows(&editor, view),
        ["aaaa bbbb cccc", "…", "xxxx yyyy zzzz", "…", "end", ""]
    );
}

fn picked(index: &str, status: EntryKind) -> Editor {
    let mut editor = crate::picker::editor();
    let letters = if status == EntryKind::Untracked {
        "??"
    } else {
        "MM"
    };
    let status = Status {
        head: true,
        entries: vec![entry(status, letters, "a.rs")],
    };
    opened(&mut editor, status);
    let last = editor.picker().map_or(0, glyph_editor::picker::Picker::len) - 1;
    picker_select(&mut editor, last);
    keys(&mut editor, "C-v");
    open_asked(&mut editor, Some("a\n"), index, "c\n");
    let _ = editor.take_requests();
    editor
}

#[test]
fn the_status_picker_opens_a_file_beside_the_base_of_its_row() {
    let editor = picked("b\n", EntryKind::Changed);
    let (base, view) = pair(&editor);
    assert_eq!(editor.layout().leaves(), [base, view]);
    assert_eq!(editor.focused(), view);
    assert_eq!(document(&editor, base).name(), "a.rs @ index");
    assert_eq!(document(&editor, base).text(), "b\n");
}

#[test]
fn only_a_file_not_compared_yet_needs_room_beside_it() {
    let again = |editor: &mut Editor| {
        let view = editor.focused();
        assert_eq!(editor.set_view_size(view, 20, 12), Ok(()));
        let status = Status {
            head: true,
            entries: vec![entry(EntryKind::Changed, "MM", "a.rs")],
        };
        opened(editor, status);
        let last = editor.picker().map_or(0, glyph_editor::picker::Picker::len) - 1;
        picker_select(editor, last);
        try_keys(editor, "C-v")
    };
    let mut editor = picked("b\n", EntryKind::Changed);
    let both = pair(&editor);
    assert_eq!(again(&mut editor), Ok(()));
    assert_eq!(pair(&editor), both);
    split(&mut editor);
    assert_eq!(documents_named(&editor, " @ "), 0);
    assert_eq!(again(&mut editor), Err(EditorError::NoRoom));
}

#[test]
fn an_untracked_file_opens_in_a_plain_split() {
    let editor = picked("c\n", EntryKind::Untracked);
    assert_eq!(documents_named(&editor, " @ "), 0);
    assert_eq!(editor.layout().leaves().len(), 2);
}

#[test]
fn the_other_views_selection_fits_its_text_after_a_shorter_base() {
    let (mut editor, base_view, _) = beside(HEAD, "a\n");
    assert_eq!(
        editor.set_selection(base_view, Selection::single(12, 13)),
        Ok(())
    );
    let id = editor.focused_view().document();
    assert!(editor.set_git_base(id, 2, Some(base("a\n", "a\n"))));
    diffed(&mut editor, "a\n", "a\n");
    let _ = editor.take_requests();
    let selection = editor.view(base_view).map(|v| v.selection().is_within(2));
    assert_eq!(selection, Ok(true));
}

#[test]
fn scrolling_sideways_moves_both_sides() {
    let (mut editor, base, view) = beside("a\nb\n", "a\nB\n");
    let measured = glyph_editor::FollowX {
        cursor: None,
        width: 100.0,
        widest: 900.0,
        cell: 10.0,
        inset: 0.0,
    };
    for id in [base, view] {
        assert_eq!(editor.follow_x(id, measured), Ok(false));
    }
    assert_eq!(editor.scroll_view_x_to(view, 50.0), Ok(true));
    let left = |id| editor.view(id).map(glyph_editor::View::left);
    assert_eq!((left(base), left(view)), (Ok(50.0), Ok(50.0)));
}

#[test]
fn a_change_below_the_lines_asked_for_is_not_shown() {
    let (editor, base, view) = beside(HEAD, "a\nB\nc\nd\ne\nf\ng\n");
    for id in [base, view] {
        assert_eq!(editor.shown_changes(id, &(0..1)), []);
        assert_eq!(editor.shown_changes(id, &(0..2)).len(), 1);
        assert_eq!(editor.shown_changes(id, &(2..7)), []);
    }
}

#[test]
fn staged_and_unstaged_changes_are_told_apart() {
    let mut editor = hunk_editor(
        Mode::Normal,
        "a\nb\nc\nd\n",
        "a\nB\nc\nd\n",
        "#[a|]#\nB\nc\nD\n",
    );
    split(&mut editor);
    let (base, view) = pair(&editor);
    for id in [base, view] {
        let staged: Vec<_> = editor
            .shown_changes(id, &(0..4))
            .into_iter()
            .map(|change| (change.lines, change.staged))
            .collect();
        assert_eq!(staged, [(1..2, true), (3..4, false)]);
    }
}

#[test]
fn closing_the_pair_from_a_third_view_keeps_the_focus_there() {
    let (mut editor, base, view) = beside(HEAD, "a\nB\nc\nd\ne\nf\ng\n");
    let third = editor
        .split_view(Axis::Horizontal)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.focused(), third);
    assert_eq!(editor.toggle_diff_split(view), Ok(Some(false)));
    assert!(!editor.layout().leaves().contains(&base));
    assert_eq!(editor.focused(), third);
}

#[test]
fn a_view_scrolled_before_the_base_text_is_replaced_stays_in_the_old_text() {
    let text = lines(10);
    let (mut editor, base_view, view) = beside("x\n", &text);
    sized(&mut editor, [base_view, view], 5);
    let head = text
        .replace("line 7\n", "line seven\n")
        .replace("line 8\n", "line eight\n");
    let id = document_of(&editor, view);
    assert!(editor.set_git_base(id, 2, Some(base(&head, &head))));
    diffed(&mut editor, &head, &head);
    let at = text.find("line 8").unwrap_or_default();
    assert_eq!(
        editor.set_selection(view, Selection::single(at, at + 1)),
        Ok(())
    );
    assert_eq!(editor.scroll_view(view, 1), Ok(true));
    assert_eq!(document(&editor, base_view).text(), "x\n");
    assert_eq!(cursor_line(&editor, base_view), 1);
    let _ = editor.take_requests();
    assert_eq!(document(&editor, base_view).text(), &Rope::from_str(&head));
}

#[test]
fn the_cursor_beside_a_line_past_the_old_base_goes_to_the_start_of_its_last_line() {
    let text = lines(10);
    let (mut editor, base_view, view) = beside("x\nyy", &text);
    sized(&mut editor, [base_view, view], 5);
    let head = text.replace("line 8\n", "line eight\n");
    let id = document_of(&editor, view);
    assert!(editor.set_git_base(id, 2, Some(base(&head, &head))));
    diffed(&mut editor, &head, &head);
    let at = text.find("line 8").unwrap_or_default();
    assert_eq!(
        editor.set_selection(view, Selection::single(at, at + 1)),
        Ok(())
    );
    assert_eq!(editor.scroll_view(view, 1), Ok(true));
    assert_eq!(document(&editor, base_view).text(), "x\nyy");
    let cursor = editor
        .view(base_view)
        .map(|v| v.selection().primary().from());
    assert_eq!(cursor, Ok(2));
}
