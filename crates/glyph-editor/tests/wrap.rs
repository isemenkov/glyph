use std::time::Instant;

use crate::common::EditorBuilder;
use glyph_core::{Range, Selection};
use glyph_editor::{
    Affinity, Block, BlockSource, Editor, FollowX, Inlay, InlayContent, InlaySource, Invocation,
    Measure, Role, Top, ViewRow, VirtualRow, cursor_position,
};

const CELL: f32 = 10.0;

fn editor_with(text: &str, height: usize, cells: usize) -> Editor {
    let mut editor = EditorBuilder::new().text(text).build();
    let view = editor.focused();
    assert_eq!(editor.set_view_size(view, height, cells), Ok(()));
    #[allow(clippy::cast_precision_loss)]
    let width = cells as f32 * CELL + 1.0;
    assert_eq!(editor.set_view_width(view, width), Ok(()));
    editor.set_measure(Measure::cells(CELL, 4));
    editor.set_soft_wrap(true);
    editor
}

fn run(editor: &mut Editor, name: &str, times: usize) {
    for _ in 0..times {
        assert_eq!(
            editor.run(name, Invocation::new(Instant::now())),
            Ok(()),
            "{name}"
        );
    }
}

fn cursor(editor: &Editor) -> usize {
    let text = editor.focused_document().text().slice(..);
    cursor_position(text, editor.focused_view().selection().primary())
}

fn place(editor: &mut Editor, pos: usize) {
    let view = editor.focused();
    assert_eq!(
        editor.set_selection(view, Selection::single(pos, pos + 1)),
        Ok(())
    );
}

fn shown(editor: &Editor) -> Vec<ViewRow> {
    let view = editor.focused();
    let rows = editor.view_rows(view).unwrap_or_else(|err| panic!("{err}"));
    let v = editor.focused_view();
    rows.rows_from(v.anchor(), v.height())
}

/// Ten-cell rows: `aaaa bbbb ` / `cccc dddd ` / `eeee`.
const LONG: &str = "aaaa bbbb cccc dddd eeee\nshort\n";

#[test]
fn a_long_line_shows_on_several_rows() {
    let editor = editor_with(LONG, 10, 10);
    let rows = shown(&editor);
    assert_eq!(
        rows,
        [
            ViewRow::Line { line: 0, part: 0 },
            ViewRow::Line { line: 0, part: 1 },
            ViewRow::Line { line: 0, part: 2 },
            ViewRow::Line { line: 1, part: 0 },
            ViewRow::Line { line: 2, part: 0 },
        ]
    );
    let layout = editor
        .view_rows(editor.focused())
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(layout.span(0, 1), (10, 20));
    assert_eq!(layout.span(0, 2), (20, 24));
}

#[test]
fn line_moves_walk_rows_and_keep_their_x() {
    let mut editor = editor_with(LONG, 10, 10);
    place(&mut editor, 2);
    run(&mut editor, "move_line_down", 1);
    assert_eq!(cursor(&editor), 12);
    run(&mut editor, "move_line_down", 1);
    assert_eq!(cursor(&editor), 22);
    run(&mut editor, "move_line_down", 1);
    assert_eq!(cursor(&editor), 27);
    run(&mut editor, "move_line_up", 1);
    assert_eq!(cursor(&editor), 22);
    run(&mut editor, "move_line_up", 2);
    assert_eq!(cursor(&editor), 2);
}

#[test]
fn line_moves_find_the_row_of_a_cursor_past_the_first_line() {
    let mut editor = editor_with("abcdefghi\naaaa bbbb cccc dddd eeee\n", 10, 10);
    place(&mut editor, 12);
    run(&mut editor, "move_line_down", 1);
    assert_eq!(cursor(&editor), 22);
    run(&mut editor, "move_line_up", 1);
    assert_eq!(cursor(&editor), 12);
}

#[test]
fn a_short_row_keeps_the_wanted_x_for_the_next() {
    let mut editor = editor_with("aaaaaaaa x\nb\naaaaaaaaaa\n", 10, 10);
    place(&mut editor, 7);
    run(&mut editor, "move_line_down", 1);
    assert_eq!(cursor(&editor), 9);
    run(&mut editor, "move_line_down", 1);
    assert_eq!(cursor(&editor), 11);
    run(&mut editor, "move_line_down", 1);
    assert_eq!(cursor(&editor), 20);
}

#[test]
fn the_cursor_row_keeps_its_scroll_off_in_rows() {
    let text = "x ".repeat(100) + "\n" + &"y\n".repeat(20);
    let mut editor = editor_with(&text, 10, 10);
    for _ in 0..12 {
        run(&mut editor, "move_line_down", 1);
        let rows = shown(&editor);
        let at = editor
            .view_rows(editor.focused())
            .unwrap_or_else(|err| panic!("{err}"))
            .row_of_pos(cursor(&editor));
        let n = rows
            .iter()
            .position(|row| match *row {
                ViewRow::Line { line, part } => (line, part) == (at.line, at.skip),
                ViewRow::Virtual { .. } => false,
            })
            .unwrap_or_else(|| panic!("cursor row not shown"));
        assert!(n <= 6, "row {n}");
    }
    assert_eq!(editor.focused_view().anchor(), Top { line: 0, skip: 6 });
}

#[test]
fn the_wheel_scrolls_by_rows_inside_a_line() {
    let text = "x ".repeat(100) + "\n";
    let mut editor = editor_with(&text, 5, 10);
    let view = editor.focused();
    assert_eq!(editor.scroll_view(view, 3), Ok(true));
    assert_eq!(editor.focused_view().anchor(), Top { line: 0, skip: 3 });
    assert_eq!(cursor(&editor), 50);
    assert_eq!(editor.scroll_view(view, -2), Ok(true));
    assert_eq!(editor.focused_view().anchor(), Top { line: 0, skip: 1 });
}

#[test]
fn turning_wrap_off_and_on_keeps_the_cursor_on_screen() {
    let text = "x ".repeat(100) + "\n" + &"y\n".repeat(30);
    let mut editor = editor_with(&text, 5, 10);
    let pos = editor.focused_document().text().line_to_char(25);
    place(&mut editor, pos);
    run(&mut editor, "toggle_soft_wrap", 1);
    assert!(!editor.soft_wrap());
    assert_eq!(editor.message(), Some("soft wrap off"));
    let top = editor.focused_view().anchor().line;
    assert!((top..top + 5).contains(&25), "top {top}");
    place(&mut editor, 20);
    run(&mut editor, "toggle_soft_wrap", 1);
    assert_eq!(editor.message(), Some("soft wrap on"));
    let rows = shown(&editor);
    assert!(
        rows.contains(&ViewRow::Line { line: 0, part: 1 }),
        "{rows:?}"
    );
}

#[test]
fn blocks_above_a_wrapped_line_count_as_rows() {
    let mut editor = editor_with(LONG, 10, 10);
    let view = editor.focused();
    let block = Block {
        line: 1,
        rows: vec![VirtualRow::default(); 2].into(),
    };
    assert_eq!(
        editor.set_blocks(view, BlockSource::Test, vec![block]),
        Ok(())
    );
    assert_eq!(
        shown(&editor)[..6],
        [
            ViewRow::Line { line: 0, part: 0 },
            ViewRow::Line { line: 0, part: 1 },
            ViewRow::Line { line: 0, part: 2 },
            ViewRow::Virtual { line: 1, index: 0 },
            ViewRow::Virtual { line: 1, index: 1 },
            ViewRow::Line { line: 1, part: 0 },
        ]
    );
    place(&mut editor, 22);
    run(&mut editor, "move_line_down", 1);
    assert_eq!(cursor(&editor), 27);
}

#[test]
fn an_edit_above_the_top_keeps_the_top_on_a_row() {
    let text = "x ".repeat(100) + "\n" + &"y\n".repeat(30);
    let mut editor = editor_with(&text, 5, 10);
    let view = editor.focused();
    assert_eq!(editor.scroll_view(view, 15), Ok(true));
    assert_eq!(editor.focused_view().anchor(), Top { line: 0, skip: 15 });
    place(&mut editor, 0);
    run(&mut editor, "delete_selection", 150);
    let rows = editor.view_rows(view).unwrap_or_else(|err| panic!("{err}"));
    let top = rows.clamp(editor.focused_view().anchor());
    assert!(top.skip < rows.parts(0), "{top:?}");
}

#[test]
fn horizontal_scroll_stays_off_while_wrapping() {
    let mut editor = editor_with(LONG, 10, 10);
    let view = editor.focused();
    assert_eq!(editor.scroll_view_x(view, 50.0), Ok(false));
    assert!(editor.focused_view().left().abs() < f32::EPSILON);
    assert_eq!(editor.follow_x(view, FollowX::default()), Ok(false));
}

#[test]
fn pages_and_screen_motions_count_wrapped_rows() {
    let text = "aaaa bbbb cccc\n".repeat(30);
    let mut editor = editor_with(&text, 10, 10);
    let line = |n: usize| n * 15;
    place(&mut editor, line(5));
    assert_eq!(editor.focused_view().anchor(), Top::line(2));
    run(&mut editor, "page_cursor_half_down", 1);
    assert_eq!(editor.focused_view().anchor(), Top { line: 4, skip: 1 });
    assert_eq!(cursor(&editor), line(7) + 10);
    run(&mut editor, "goto_window_top", 1);
    assert_eq!(cursor(&editor), line(6));
    run(&mut editor, "goto_window_bottom", 1);
    assert_eq!(cursor(&editor), line(7) + 10);
    assert_eq!(editor.focused_view().anchor(), Top { line: 4, skip: 1 });
}

#[test]
fn a_page_over_a_short_row_keeps_the_wanted_x() {
    let mut text = vec!["aaaaaaaa"; 60];
    text[15] = "b";
    let mut editor = editor_with(&text.join("\n"), 10, 10);
    let start = |editor: &Editor, line| editor.focused_document().text().line_to_char(line);
    let from = start(&editor, 10) + 7;
    place(&mut editor, from);
    run(&mut editor, "page_cursor_half_down", 1);
    assert_eq!(cursor(&editor), start(&editor, 15));
    run(&mut editor, "page_cursor_half_down", 1);
    assert_eq!(cursor(&editor), start(&editor, 20) + 7);
}

#[test]
fn hints_take_room_on_the_rows_of_their_own_line() {
    let mut editor = editor_with("ab\ncd\nabcdefgh\nij", 10, 10);
    let doc = editor.focused_view().document();
    let breaks = |editor: &mut Editor, hints: &[(usize, Affinity, &str)]| {
        let inlays = hints
            .iter()
            .map(|&(pos, affinity, text)| Inlay {
                pos,
                affinity,
                content: InlayContent::Text {
                    text: text.to_owned(),
                    role: Role::Text,
                },
            })
            .collect();
        assert_eq!(editor.set_inlays(doc, InlaySource::Test, inlays), Ok(()));
        let rows = editor
            .view_rows(editor.focused())
            .unwrap_or_else(|err| panic!("{err}"));
        (0..4)
            .map(|line| rows.breaks(line).to_vec())
            .collect::<Vec<_>>()
    };
    let none = Vec::<usize>::new;
    assert_eq!(breaks(&mut editor, &[]), [none(), none(), none(), none()]);
    assert_eq!(
        breaks(&mut editor, &[(8, Affinity::After, "xxxx")]),
        [none(), none(), vec![6], none()]
    );
    assert_eq!(
        breaks(&mut editor, &[(14, Affinity::Before, "xxxx")]),
        [none(), none(), vec![7], none()]
    );
}

#[test]
fn the_view_keeps_its_text_width() {
    let mut editor = editor_with(LONG, 10, 10);
    assert_eq!(
        editor.focused_view().text_width().to_bits(),
        101f32.to_bits()
    );
    let view = editor.focused();
    assert_eq!(editor.set_view_width(view, 250.0), Ok(()));
    assert_eq!(
        editor.focused_view().text_width().to_bits(),
        250f32.to_bits()
    );
}

#[test]
fn scrolling_past_the_last_line_shows_its_first_row() {
    let text = "y\n".repeat(5) + &"x ".repeat(50);
    let mut editor = editor_with(&text, 5, 10);
    let view = editor.focused();
    assert_eq!(editor.scroll_view_to(view, 1000), Ok(true));
    assert_eq!(editor.focused_view().anchor(), Top::line(5));
}

#[test]
fn every_new_measure_wraps_again() {
    let mut editor = editor_with(LONG, 10, 10);
    for (cell, rows) in [(20.0, 5), (10.0, 3), (20.0, 5), (10.0, 3)] {
        editor.set_measure(Measure::cells(cell, 4));
        let first = shown(&editor)
            .iter()
            .filter(|row| matches!(row, ViewRow::Line { line: 0, .. }))
            .count();
        assert_eq!(first, rows, "{cell}");
    }
}

#[test]
fn a_view_wraps_only_with_wrapping_on_and_a_width() {
    let mut editor = editor_with(LONG, 10, 10);
    let view = editor.focused();
    assert!(editor.wraps(view));
    editor.set_soft_wrap(false);
    assert!(!editor.wraps(view));
    editor.set_soft_wrap(true);
    assert_eq!(editor.set_view_width(view, 0.0), Ok(()));
    assert!(!editor.wraps(view));
}

#[test]
fn cursors_that_met_forget_the_x_they_wanted() {
    let mut editor = editor_with("ab\nab\nabcdef\nabcdef\n", 10, 10);
    let view = editor.focused();
    let two = Selection::new(vec![Range::new(11, 12), Range::new(18, 19)], 0)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.set_selection(view, two), Ok(()));
    run(&mut editor, "move_line_up", 3);
    assert_eq!(editor.focused_view().selection().len(), 1);
    assert_eq!(cursor(&editor), 1);
    run(&mut editor, "move_line_down", 2);
    assert_eq!(cursor(&editor), 7);
}

#[test]
fn a_new_measure_and_turning_wrap_on_show_the_cursor_and_the_left_edge() {
    let mut editor = editor_with(&"aaaa bbbb cccc dddd\n".repeat(30), 6, 20);
    let view = editor.focused();
    let pos = editor.focused_document().text().line_to_char(10);
    place(&mut editor, pos);
    editor.set_measure(Measure::cells(CELL * 4.0, 4));
    let rows = shown(&editor);
    assert!(
        rows.contains(&ViewRow::Line { line: 10, part: 0 }),
        "{rows:?}"
    );
    editor.set_soft_wrap(false);
    let measured = FollowX {
        cursor: None,
        width: 200.0,
        widest: 900.0,
        cell: CELL,
        inset: 0.0,
    };
    assert_eq!(editor.follow_x(view, measured), Ok(false));
    assert_eq!(editor.scroll_view_x(view, 50.0), Ok(true));
    assert!(editor.focused_view().left() > 0.0);
    editor.set_soft_wrap(true);
    assert!(editor.focused_view().left().abs() < f32::EPSILON);
}

#[test]
fn a_top_inside_a_line_stays_on_its_row_when_the_block_above_changes() {
    let mut editor = editor_with(&"x ".repeat(100), 5, 10);
    let view = editor.focused();
    let mut set = |rows: usize| {
        let block = Block {
            line: 0,
            rows: vec![VirtualRow::default(); rows].into(),
        };
        assert_eq!(
            editor.set_blocks(view, BlockSource::Test, vec![block]),
            Ok(())
        );
        if rows == 2 {
            assert_eq!(editor.scroll_view(view, 6), Ok(true));
        }
        editor.focused_view().anchor()
    };
    assert_eq!(set(2), Top { line: 0, skip: 6 });
    assert_eq!(set(5), Top { line: 0, skip: 9 });
    assert_eq!(set(1), Top { line: 0, skip: 5 });
}

/// A block whose second line is indented, wrapped: depth 1, so a line has
/// 20 - 1 - 0.5 cells and its rows are `    aaaa bbbb `, `    cccc dddd `
/// and `    eeee`.
const BOXED: &str = "head\n    aaaa bbbb cccc dddd eeee\n    last\nout\n";

#[test]
fn rows_in_a_box_are_moved_in_and_motions_go_by_what_is_seen() {
    let mut editor = editor_with(BOXED, 10, 20);
    let view = editor.focused();
    let rows = editor.view_rows(view).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        (0..4).map(|line| rows.depth(line)).collect::<Vec<_>>(),
        [1, 1, 1, 0]
    );
    assert_eq!((&*rows.breaks(1), rows.indent(1, 1)), (&[14, 24][..], 4));
    let start = 5;
    assert_eq!(rows.x_of(start + 14), Some(40.0));
    assert_eq!(rows.pos_at_x(1, 1, 0.0), Some(start + 14));
    assert_eq!(rows.pos_at_x(1, 1, 45.0), Some(start + 14));
    assert_eq!(rows.pos_at_x(1, 1, 55.0), Some(start + 15));
    place(&mut editor, start + 6);
    run(&mut editor, "move_line_down", 1);
    assert_eq!(cursor(&editor), start + 16);
    run(&mut editor, "move_line_down", 1);
    assert_eq!(cursor(&editor), start + 26);
    run(&mut editor, "move_line_down", 1);
    assert_eq!(cursor(&editor), start + 29 + 6);
    run(&mut editor, "move_line_up", 3);
    assert_eq!(cursor(&editor), start + 6);
}

#[test]
fn turning_code_blocks_off_and_on_wraps_again_and_keeps_the_cursors_row() {
    let text = format!("{}{BOXED}", BOXED.repeat(12));
    let mut editor = editor_with(&text, 8, 20);
    let pos = editor.focused_document().text().line_to_char(25) + 20;
    place(&mut editor, pos);
    let parts = |editor: &Editor| {
        let rows = editor
            .view_rows(editor.focused())
            .unwrap_or_else(|err| panic!("{err}"));
        (rows.parts(25), rows.indent(25, 1))
    };
    let on = parts(&editor);
    for blocks in [false, true] {
        editor.set_code_blocks(blocks);
        let rows = shown(&editor);
        assert!(
            rows.iter()
                .any(|row| matches!(row, ViewRow::Line { line: 25, .. })),
            "{rows:?}"
        );
        assert_eq!(parts(&editor) == on, blocks);
    }
}

#[test]
fn a_first_tree_keeps_the_cursors_row_where_it_is() {
    let body = "    if a {\n        call(\"aaaa bbbb cccc dddd eeee ffff\");\n    }\n";
    let text = format!("fn f() {{\n{}}}\n", body.repeat(12));
    let mut editor = EditorBuilder::new().build();
    let doc = editor.open_document(glyph_core::Rope::from_str(&text), Some("/p/a.rs".into()));
    let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.set_view_size(view, 12, 24), Ok(()));
    assert_eq!(editor.set_view_width(view, 241.0), Ok(()));
    editor.set_measure(Measure::cells(CELL, 4));
    editor.set_soft_wrap(true);
    let pos = editor.focused_document().text().line_to_char(20) + 30;
    place(&mut editor, pos);
    let above = |editor: &Editor| {
        let rows = editor.view_rows(view).unwrap_or_else(|err| panic!("{err}"));
        let top = editor.focused_view().anchor();
        (
            rows.depth(20),
            rows.units_between(top, rows.row_of_pos(pos)),
        )
    };
    let (none, before) = above(&editor);
    crate::common::parse_trees(&mut editor);
    let (depth, after) = above(&editor);
    assert_eq!((none, depth), (0, 2));
    assert!(after <= before && after + 8 > before, "{before} {after}");
}
