use std::path::PathBuf;
use std::time::Instant;

use glyph_core::{Range, Rope, Selection};
use glyph_editor::{
    Axis, ClickKind, Editor, FileText, Measure, Mode, Place, ReadOnly, Unit, cursor_position,
};
use proptest::prelude::*;

use crate::common::{EditorBuilder, drawn, parse_trees, run};

const TOGGLE: &str = "toggle_markdown_view";

fn sized(editor: &mut Editor, columns: usize) {
    let view = editor.focused();
    editor
        .set_view_size(view, 40, columns)
        .unwrap_or_else(|err| panic!("{err}"));
    #[allow(clippy::cast_precision_loss)]
    let width = columns as f32 * 10.0 + 1.0;
    editor
        .set_view_width(view, width)
        .unwrap_or_else(|err| panic!("{err}"));
}

/// `text` as the file `notes.md`, its cursor on an empty line below it.
fn written(text: &str) -> Editor {
    let text = format!("{text}\n\n");
    let mut editor = EditorBuilder::new()
        .default_keymap()
        .path("/w/notes.md")
        .text(&text)
        .cursor(text.chars().count())
        .build();
    editor.set_measure(Measure::cells(10.0, 4));
    sized(&mut editor, 60);
    parse_trees(&mut editor);
    editor
}

fn rendered(text: &str) -> Editor {
    let mut editor = written(text);
    toggle(&mut editor);
    assert_eq!(editor.message(), Some("Markdown rendered"));
    editor
}

/// The same read-only, its cursor at the start.
fn read_only(text: &str) -> Editor {
    let mut editor = EditorBuilder::new().default_keymap().build();
    let file = FileText {
        read_only: Some(ReadOnly::InvalidUtf8),
        ..FileText::new(Rope::from_str(text))
    };
    let doc = editor.open_file(PathBuf::from("/w/notes.md"), file, Place::Focused);
    assert_eq!(editor.focused_view().document(), doc);
    editor.set_measure(Measure::cells(10.0, 4));
    sized(&mut editor, 60);
    parse_trees(&mut editor);
    toggle(&mut editor);
    editor
}

fn toggle(editor: &mut Editor) {
    run(editor, TOGGLE, 1, Instant::now());
}

fn command(editor: &mut Editor, name: &str) {
    run(editor, name, 1, Instant::now());
}

fn shown(editor: &Editor) -> Vec<String> {
    drawn(editor, editor.focused())
}

fn shows(text: &str) -> String {
    let editor = rendered(text);
    let mut lines = shown(&editor);
    lines.truncate(text.split('\n').count());
    lines.join("\n")
}

fn cursor(editor: &Editor) -> usize {
    let text = editor.focused_document().text().slice(..);
    cursor_position(text, editor.focused_view().selection().primary())
}

fn put(editor: &mut Editor, pos: usize) {
    let view = editor.focused();
    editor
        .set_selection(view, Selection::single(pos, pos + 1))
        .unwrap_or_else(|err| panic!("{err}"));
}

#[test]
fn each_element_shows_without_its_marks() {
    let rule = "─".repeat(59);
    for (source, drawn) in [
        ("## Why it fails", "Why it fails"),
        ("Head\n====", "Head\n────"),
        (
            "The **limit** is *in* ~~the~~ `send`",
            "The limit is in the send",
        ),
        ("see [the docs](https://a.b).", "see the docs."),
        ("[a](b \"Title\")", "a \"Title\""),
        ("![alt](a.png) <https://a.b>", "alt https://a.b"),
        ("- a\n* b\n+ c\n1. d", "• a\n• b\n• c\n1. d"),
        ("- [ ] a\n- [x] b\n1. [x] c", "□ a\n✓ b\n1. ✓ c"),
        ("> a\n> > b", "│ a\n│ │ b"),
        ("a\n\n---", &format!("a\n\n{rule}")),
        ("```rust\nlet **a**;\n```", "rust\nlet **a**;\n"),
        ("\\*a\\*", "*a*"),
        ("**a `b` c**", "a b c"),
        ("> - [x] **a**", "│ ✓ a"),
    ] {
        assert_eq!(shows(source), drawn, "{source}");
    }
}

#[test]
fn a_rule_after_a_quote_takes_the_room_left() {
    assert_eq!(shows("> ---"), format!("│ {}", "─".repeat(57)));
}

#[test]
fn a_name_is_a_link_only_with_its_definition() {
    assert_eq!(
        shows("[a][One], [one][] and [one]\n\n[one]: https://a.b"),
        "a, one and one\n\n[one]: https://a.b"
    );
    let source = "m[i][j], [0.1.0] and [y][]";
    assert_eq!(shows(source), source);
}

#[test]
fn a_new_definition_makes_links_of_the_names() {
    let mut editor = rendered("[a][one] b\n\nc");
    assert_eq!(shown(&editor)[0], "[a][one] b");
    let end = editor.focused_document().text().len_chars();
    editor.set_mode(Mode::Insert);
    let view = editor.focused();
    assert_eq!(editor.set_selection(view, Selection::point(end)), Ok(()));
    editor
        .insert_text("[one]: d\n\n", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    parse_trees(&mut editor);
    assert_eq!(shown(&editor)[0], "a b");
    command(&mut editor, "undo");
    parse_trees(&mut editor);
    assert_eq!(shown(&editor)[0], "[a][one] b");
}

#[test]
fn a_fence_opened_above_a_definition_makes_its_names_text() {
    let mut editor = rendered("[a][one] b\n\nc\n\n[one]: d");
    assert_eq!(shown(&editor)[0], "a b");
    let at = editor.focused_document().text().line_to_char(2);
    editor.set_mode(Mode::Insert);
    let view = editor.focused();
    assert_eq!(editor.set_selection(view, Selection::point(at)), Ok(()));
    editor
        .insert_text("```\n", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    parse_trees(&mut editor);
    assert_eq!(shown(&editor)[0], "[a][one] b");
}

#[test]
fn what_is_not_markup_stays() {
    for source in [
        "<!-- **a** -->",
        "a <b title=\"*\">c</b> &amp; d",
        "    **code**",
        "**open",
        "[](https://a.b)",
    ] {
        assert_eq!(shows(source), source);
    }
}

#[test]
fn files_open_as_written() {
    for path in ["/w/a.md", "/w/README.md", "/w/COMMIT_EDITMSG", "/w/a.rs"] {
        let mut editor = EditorBuilder::new().path(path).text("# **a**\n").build();
        parse_trees(&mut editor);
        let view = editor.focused();
        assert!(!editor.markdown_rendered(view), "{path}");
        assert_eq!(shown(&editor)[0], "# **a**");
        assert_eq!(editor.rendered_generation(view), 0);
    }
}

#[test]
fn the_key_switches_the_view_and_back() {
    let mut editor = written("# a");
    for (message, line) in [
        ("Markdown rendered", "a"),
        ("Markdown as written", "# a"),
        ("Markdown rendered", "a"),
    ] {
        toggle(&mut editor);
        assert_eq!(editor.message(), Some(message));
        assert_eq!(shown(&editor)[0], line);
    }
    editor.set_mode(Mode::Select);
    toggle(&mut editor);
    assert_eq!(shown(&editor)[0], "# a");
}

#[test]
fn another_language_has_no_rendered_view() {
    let mut editor = EditorBuilder::new()
        .path("/w/a.rs")
        .text("// # a\n")
        .build();
    parse_trees(&mut editor);
    toggle(&mut editor);
    assert_eq!(editor.message(), Some("not a Markdown document"));
    assert!(!editor.markdown_rendered(editor.focused()));
}

#[test]
fn each_view_has_its_own_and_a_split_copies_it() {
    let mut editor = rendered("# a");
    let first = editor.focused();
    let second = editor
        .split_view(Axis::Vertical)
        .unwrap_or_else(|err| panic!("{err}"));
    assert!(editor.markdown_rendered(second));
    toggle(&mut editor);
    assert!(editor.markdown_rendered(first));
    assert!(!editor.markdown_rendered(second));
    assert_eq!(drawn(&editor, first)[0], "a");
    assert_eq!(drawn(&editor, second)[0], "# a");
}

#[test]
fn the_view_keeps_it_while_it_shows_another_document() {
    let mut editor = rendered("# a");
    let doc = editor.focused_view().document();
    let other = editor.open_document(Rope::from_str("# b\n"), Some(PathBuf::from("/w/b.md")));
    let show = |editor: &mut Editor, doc| {
        editor
            .show_document(doc)
            .unwrap_or_else(|err| panic!("{err}"));
        parse_trees(editor);
    };
    show(&mut editor, other);
    assert!(!editor.markdown_rendered(editor.focused()));
    show(&mut editor, doc);
    assert!(editor.markdown_rendered(editor.focused()));
}

#[test]
fn lines_with_a_cursor_are_as_written_until_it_leaves() {
    let mut editor = rendered("# a\n\n**b** c\n\n*d*");
    put(&mut editor, 0);
    assert_eq!(shown(&editor)[..5], ["# a", "", "b c", "", "d"]);
    command(&mut editor, "move_line_down");
    command(&mut editor, "move_line_down");
    assert_eq!(shown(&editor)[..5], ["a", "", "**b** c", "", "d"]);
    let view = editor.focused();
    let ranges = vec![Range::new(0, 1), Range::new(14, 15)];
    let selection = Selection::new(ranges, 0).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.set_selection(view, selection), Ok(()));
    assert_eq!(shown(&editor)[..5], ["# a", "", "b c", "", "*d*"]);
    assert_eq!(
        editor.set_selection(view, Selection::single(1, 7)),
        Ok(()),
        "over three lines"
    );
    assert_eq!(shown(&editor)[..5], ["# a", "", "**b** c", "", "d"]);
    assert_eq!(editor.set_selection(view, Selection::single(0, 4)), Ok(()));
    assert_eq!(
        shown(&editor)[..3],
        ["# a", "", "b c"],
        "up to a line break"
    );
}

#[test]
fn a_gap_at_a_line_start_touches_that_line_only() {
    let mut editor = rendered("*a*\n*b*");
    editor.set_mode(Mode::Insert);
    let view = editor.focused();
    assert_eq!(editor.set_selection(view, Selection::point(4)), Ok(()));
    assert_eq!(shown(&editor)[..2], ["a", "*b*"]);
}

#[test]
fn typing_gives_the_text_it_gives_as_written() {
    let edit = |mut editor: Editor| {
        put(&mut editor, 2);
        let now = Instant::now();
        command(&mut editor, "insert_mode");
        editor
            .insert_text("**x** ", now)
            .unwrap_or_else(|err| panic!("{err}"));
        parse_trees(&mut editor);
        command(&mut editor, "normal_mode");
        for name in [
            "move_line_down",
            "extend_line_below",
            "yank",
            "paste_after",
            "undo",
        ] {
            command(&mut editor, name);
            parse_trees(&mut editor);
        }
        (
            editor.focused_document().text().to_string(),
            cursor(&editor),
        )
    };
    let source = "# a\n- [x] **b** c\n[d](e)";
    assert_eq!(edit(rendered(source)), edit(written(source)));
}

#[test]
fn copying_gives_the_source() {
    let mut editor = read_only("a **b** [c](d)\n");
    command(&mut editor, "extend_line_below");
    command(&mut editor, "yank");
    let copied = editor.registers().get('"').map(<[Rope]>::to_vec);
    assert_eq!(copied, Some(vec![Rope::from_str("a **b** [c](d)\n")]));
}

#[test]
fn read_only_lines_stay_rendered_and_h_and_l_step_over() {
    let mut editor = read_only("a **bc** [d](e) f\n- [x] **g**\n");
    let line = "a bc d f";
    let mut seen = vec![cursor(&editor)];
    for _ in 0..9 {
        assert_eq!(shown(&editor)[0], line);
        command(&mut editor, "move_char_right");
        seen.push(cursor(&editor));
    }
    assert_eq!(seen, [0, 1, 4, 5, 8, 10, 15, 16, 16, 16]);
    let mut back = vec![cursor(&editor)];
    for _ in 0..8 {
        command(&mut editor, "move_char_left");
        back.push(cursor(&editor));
    }
    assert_eq!(back, [16, 15, 10, 8, 5, 4, 1, 0, 0]);
    run(&mut editor, "move_char_right", 3, Instant::now());
    assert_eq!(cursor(&editor), 5);
    command(&mut editor, "move_line_down");
    assert_eq!(shown(&editor)[..2], [line, "✓ g"]);
    assert_eq!(
        cursor(&editor),
        18 + 8,
        "past the end, on the last char shown"
    );
    command(&mut editor, "goto_line_start");
    assert_eq!(cursor(&editor), 18);
}

#[test]
fn motions_never_stop_on_a_hidden_char() {
    let source = "# One **two** three\n\nsee [the docs](https://a.b), `x`\n\n---\n\n- [ ] **a**\n- b\n\n```rust\nlet a = 1;\n```\n\n| Key | What |\n|---|---|\n| `ret` | **Send** it |\n";
    for name in [
        "move_next_word_start",
        "move_next_word_end",
        "move_line_down",
        "goto_next_paragraph",
        "move_char_right",
    ] {
        let mut editor = read_only(source);
        let want = shown(&editor);
        let mut last = cursor(&editor);
        for _ in 0..60 {
            command(&mut editor, name);
            assert_eq!(shown(&editor), want, "{name} from {last}");
            let at = cursor(&editor);
            let line = |pos| editor.focused_document().text().char_to_line(pos);
            assert!(line(at) >= line(last), "{name} from {last} to {at}");
            last = at;
        }
        if name != "move_char_right" {
            let line = editor.focused_document().text().char_to_line(last);
            assert!(line >= 14, "{name} stopped on line {line}");
        }
    }
    for name in [
        "move_prev_word_start",
        "move_line_up",
        "goto_prev_paragraph",
    ] {
        let mut editor = read_only(source);
        let want = shown(&editor);
        command(&mut editor, "goto_last_line");
        for _ in 0..80 {
            command(&mut editor, name);
            assert_eq!(shown(&editor), want, "{name}");
        }
        assert_eq!(
            editor
                .focused_document()
                .text()
                .char_to_line(cursor(&editor)),
            0,
            "{name}"
        );
    }
}

#[test]
fn a_jump_onto_a_hidden_char_shows_the_line_as_written() {
    let mut editor = read_only("a [b](https://c.d) e\nf\n");
    put(&mut editor, 9);
    assert_eq!(shown(&editor)[0], "a [b](https://c.d) e");
    command(&mut editor, "move_line_down");
    assert_eq!(shown(&editor)[0], "a b e");
}

#[test]
fn a_click_past_a_line_end_lands_on_a_char_shown() {
    let mut editor = read_only("a **b**\nc\n");
    let view = editor.focused();
    assert_eq!(
        editor.click(view, 7, Unit::Grapheme, ClickKind::Replace),
        Ok(true)
    );
    assert_eq!(cursor(&editor), 4);
    assert_eq!(shown(&editor)[0], "a b");
}

#[test]
fn j_and_k_keep_the_column_drawn() {
    for wraps in [false, true] {
        let mut editor = read_only("abcdef\n**ab** [cd](x)ef\nabcdef\n");
        editor.set_soft_wrap(wraps);
        put(&mut editor, 4);
        command(&mut editor, "move_line_down");
        assert_eq!(cursor(&editor), 7 + 9, "the d of cd");
        command(&mut editor, "move_line_down");
        assert_eq!(cursor(&editor), 24 + 4, "wraps: {wraps}");
        command(&mut editor, "move_line_up");
        assert_eq!(cursor(&editor), 7 + 9);
    }
}

#[test]
fn tables_show_in_columns() {
    assert_eq!(
        shows("| Key | What |\n|---|--:|\n| `ret` | Send it |\n| 日本 | [x](y) |\n| z |"),
        "Key  │    What\n─────┼────────\nret  │ Send it\n日本 │       x\nz    │"
    );
    assert_eq!(
        shows("a | b\n--:|:-:\nccc | ddd"),
        "  a │  b\n────┼────\nccc │ ddd"
    );
    assert_eq!(shows("> | a |\n> |---|\n> | bb |"), "│ a\n│ ──\n│ bb");
}

#[test]
fn a_table_too_wide_shows_as_written() {
    let source = "| **a** | b |\n|---|---|\n| cccccccccccccccccccc | dddddddddddddddddddd |";
    let mut editor = rendered(source);
    assert_eq!(shown(&editor)[0], format!("a{} │ b", " ".repeat(19)));
    sized(&mut editor, 42);
    assert_eq!(
        shown(&editor)[..3],
        [
            "| a | b |",
            "|---|---|",
            "| cccccccccccccccccccc | dddddddddddddddddddd |"
        ]
    );
    sized(&mut editor, 45);
    assert_eq!(shown(&editor)[0], "| a | b |", "its box is narrower");
    sized(&mut editor, 46);
    assert_eq!(shown(&editor)[0], format!("a{} │ b", " ".repeat(19)));
    editor.set_code_blocks(false);
    sized(&mut editor, 44);
    assert_eq!(shown(&editor)[0], format!("a{} │ b", " ".repeat(19)));
}

#[test]
fn an_edit_in_a_table_measures_its_columns_again() {
    let mut editor = rendered("| a | b |\n|---|---|\n| c | d |");
    assert_eq!(shown(&editor)[0], "a │ b");
    put(&mut editor, 22);
    command(&mut editor, "insert_mode");
    editor
        .insert_text("long", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(shown(&editor)[0], "a     │ b");
    parse_trees(&mut editor);
    assert_eq!(
        shown(&editor)[..3],
        ["a     │ b", "──────┼──", "| longc | d |"]
    );
}

#[test]
fn changes_shown_draw_as_written() {
    let mut editor = rendered("# a");
    let view = editor.focused();
    assert_eq!(editor.toggle_changes(view), Ok(true));
    assert!(!editor.markdown_rendered(view));
    assert_eq!(shown(&editor)[0], "# a");
    assert_eq!(editor.toggle_changes(view), Ok(false));
    assert_eq!(shown(&editor)[0], "a");
}

#[test]
fn long_lines_show_as_written() {
    let long = format!("**{}**", "x".repeat(5000));
    let editor = rendered(&format!("{long}\n\n**a**"));
    assert_eq!(shown(&editor)[0], long);
    assert_eq!(shown(&editor)[2], "a");
}

#[test]
fn rendered_lines_wrap_by_what_they_show() {
    let mut editor = rendered("aaaa **bbbb** [cccc](https://a.long.url) dddd");
    editor.set_soft_wrap(true);
    sized(&mut editor, 21);
    let rows = editor
        .view_rows(editor.focused())
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(rows.parts(0), 1);
    sized(&mut editor, 14);
    let rows = editor
        .view_rows(editor.focused())
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(rows.parts(0), 2);
    assert_eq!(rows.span(0, 1).0, 14, "with the link's bracket");
}

#[test]
fn the_cursor_row_stays_where_it_was_when_the_view_switches() {
    let long = format!("[{}](https://{})\n\n", "a".repeat(30), "b".repeat(100));
    let mut editor = read_only(&format!("{}end\n", long.repeat(40)));
    editor.set_soft_wrap(true);
    command(&mut editor, "goto_last_line");
    let row = |editor: &Editor| {
        let view = editor.focused_view();
        let layout = editor
            .view_rows(editor.focused())
            .unwrap_or_else(|err| panic!("{err}"));
        layout.distance(view.anchor(), layout.row_of_pos(cursor(editor)), 1000)
    };
    let before = row(&editor);
    assert!(before.is_some_and(|row| row > 10));
    toggle(&mut editor);
    assert_eq!(row(&editor), before);
    toggle(&mut editor);
    assert_eq!(row(&editor), before);
}

const PIECES: &str = "([a-c日]|[ \\n]|[-*_`~#>|\\[\\]()!<:.]|\\]\\(|\\*\\*|- \\[x\\] |```|\\|---\\|---\\|\\n|\\| a \\| b \\|\\n|\\[a\\]\\[b\\]|\\n\\n\\[b\\]: c\\n)";

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn only_marks_and_targets_are_not_drawn(pieces in proptest::collection::vec(PIECES, 0..40)) {
        let text = pieces.concat();
        let editor = rendered(&text);
        let layout = editor.view_rows(editor.focused()).unwrap_or_else(|err| panic!("{err}"));
        for (n, line) in text.split('\n').enumerate() {
            let chars: Vec<char> = line.chars().collect();
            let mut end = 0;
            for stand_in in layout.stand_ins(n).iter() {
                prop_assert!(end <= stand_in.chars.start && stand_in.chars.end <= chars.len());
                end = stand_in.chars.end;
                let source: String = chars[stand_in.chars.clone()].iter().collect();
                let words: String = source.chars().filter(|c| c.is_alphanumeric()).collect();
                let kept = source.starts_with(']')
                    || source.ends_with(']')
                    || stand_in.text.ends_with(&words);
                prop_assert!(kept, "{:?} in place of {:?}", stand_in.text, source);
            }
        }
    }

    #[test]
    fn edits_leave_what_a_fresh_parse_shows(
        pieces in proptest::collection::vec(PIECES, 0..30),
        edits in proptest::collection::vec((any::<prop::sample::Index>(), PIECES, 0usize..4), 1..5),
    ) {
        let mut editor = rendered(&pieces.concat());
        shown(&editor);
        for (at, text, removed) in edits {
            let len = editor.focused_document().text().len_chars();
            let at = at.index(len + 1);
            let edit = glyph_core::Edit::replace(at, (at + removed).min(len), text);
            let changes = glyph_core::ChangeSet::from_edits(len, [edit])
                .unwrap_or_else(|err| panic!("{err}"));
            let view = editor.focused();
            editor
                .apply(view, &glyph_core::Transaction::new(changes), Instant::now())
                .unwrap_or_else(|err| panic!("{err}"));
            shown(&editor);
            parse_trees(&mut editor);
        }
        let end = editor.focused_document().text().len_chars();
        let view = editor.focused();
        prop_assert_eq!(editor.set_selection(view, Selection::point(end)), Ok(()));
        let source = editor.focused_document().text().to_string();
        let mut fresh = EditorBuilder::new()
            .path("/w/notes.md")
            .text(&source)
            .cursor(end)
            .build();
        fresh.set_measure(Measure::cells(10.0, 4));
        sized(&mut fresh, 60);
        parse_trees(&mut fresh);
        toggle(&mut fresh);
        prop_assert_eq!(shown(&editor), shown(&fresh));
    }
}
