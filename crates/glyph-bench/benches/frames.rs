//! 4K compositor frames of highlighted Rust as a cursor blink redraws
//! them: one view against two side by side at different lines, one
//! cursor against 10 000 spread over the document or kept off screen,
//! a 4 KiB first line drawn from its start against scrolled 2000 px
//! into it, one wheel notch over a 100 000-line file of long lines
//! with soft wrap off against on, and a Rust file nested six deep with
//! code blocks off against on, drawn as is and after a typed key in the
//! middle of 100 000 lines. Then code block edges across one edit (a
//! char typed, a backspace, a line break, 10 lines pasted) in that Rust
//! and in the same blocks as plain text, at 1 000, 20 000 and 200 000
//! lines: the editor's key, the key with a frame, and with a tree the
//! key with its new tree and a frame. Then plain text of 1 MB and
//! 10 MB blocked by indentation with lines at indent zero against the
//! same text indented throughout: a typed key and a one-line scroll,
//! each with a 4K frame. Then this repository's changelog as written
//! against rendered: a screen as it is, one line scrolled down then up,
//! and a char typed then deleted. Then a conversation with an agent of
//! many calls: a screen of it at its end and at its start, and a piece of
//! an answer that comes in at its end, each with a 4K frame.

#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::time::Instant;

use divan::{Bencher, black_box};
use glyph_agent::{
    Action, ChangedFile, ChangedLine, Changes, Event, Fate, Part, Piece, Text, ToolCall, ToolResult,
};
use glyph_core::{ChangeSet, Edit, Range, Rope, Selection, Transaction};
use glyph_editor::{
    ActivityId, Axis, Editor, Invocation, LOADER_SECONDS, Measure, Mode, Request, SyntaxRequest,
};
use glyph_render::{TextSettings, TextSystem};
use glyph_syntax::{Changed, Tree};
use glyph_ui::{Compositor, FrameInput, Minibuffer, Panes, TabBar, Theme, Viewport};

const CHANGELOG: &str = include_str!("../fixtures/CHANGELOG.md");
const SOURCE: &str = include_str!("../fixtures/editor.rs");
const DOCUMENT_LINES: usize = 20_000;
const SECOND_TOP: usize = 2_000;
const OFF_SCREEN: usize = 1_000;
const LONG_LINE: usize = 4096;
const SCROLLED: f32 = 2000.0;
const WRAPPED_LINES: usize = 100_000;
const WRAPPED_LINE: &str = "lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore magna aliqua ut enim ad minim veniam quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur";
const NOTCH: isize = 3;
const NESTED_LINES: usize = 100_000;
const NESTED_HEAD: &str = "    impl S {\n        fn f(&self) {\n            if self.a {\n                match self.b {\n                    _ => {\n";
const NESTED_LINE: &str = "                        call(1, 2);\n";
const NESTED_TAIL: &str =
    "                    }\n                }\n            }\n        }\n    }\n";
const NESTED_BODY: usize = 30;

fn main() {
    divan::main();
}

fn document() -> String {
    let mut text = String::new();
    while text.lines().count() < DOCUMENT_LINES {
        text.push_str(SOURCE);
    }
    text
}

/// A Rust document open and parsed in the only view.
fn editor() -> Editor {
    editor_of(&document())
}

fn editor_of(text: &str) -> Editor {
    editor_at(text, "/p/src/editor.rs")
}

fn editor_at(text: &str, path: &str) -> Editor {
    let mut editor = Editor::with_builtin_commands();
    let empty = editor.focused_view().document();
    let document = editor.open_document(Rope::from_str(text), Some(PathBuf::from(path)));
    editor.open_view(document).expect("a view");
    editor.close_document(empty).expect("closed scratch");
    parse_trees(&mut editor);
    editor
}

fn parse_trees(editor: &mut Editor) {
    for request in editor.take_requests() {
        if let Request::Syntax(SyntaxRequest::Parse {
            document,
            version,
            grammar,
            text,
            old,
        }) = request
        {
            let tree = glyph_syntax::parse(grammar, &text, old.as_ref()).expect("a tree");
            let changed = old.as_ref().map(|old| Changed::between(old, &tree, &text));
            assert!(
                editor
                    .parse_result(document, version, tree, changed)
                    .is_ok(),
                "parse taken"
            );
        }
    }
}

fn text_system() -> TextSystem {
    TextSystem::bundled_only(TextSettings {
        family: "JetBrains Mono".to_owned(),
        font_size: 14.0,
        line_height: 20.0,
        tab_width: 4,
        ligatures: true,
    })
}

fn compositor() -> Compositor {
    let mut compositor = Compositor::new(Theme::default());
    compositor.push(Box::new(TabBar::new()));
    compositor.push(Box::new(Panes::new()));
    compositor.push(Box::new(Minibuffer::new()));
    compositor
}

const INPUT: FrameInput = FrameInput {
    size: (3840.0, 2160.0),
    cursor_visible: true,
    spinner: 0,
    scale: 1.0,
};

fn bench_frames(bencher: Bencher, mut editor: Editor) {
    let mut text = text_system();
    let mut compositor = compositor();
    bencher.bench_local(|| {
        for Viewport {
            view,
            rows,
            columns,
            width,
        } in compositor.viewports(&editor, &text, INPUT)
        {
            editor
                .set_view_size(view, rows, columns)
                .expect("view size");
            editor.set_view_width(view, width).expect("view width");
        }
        black_box(compositor.frame(&editor, &mut text, INPUT))
    });
}

/// One view, then two side by side, the second at another line.
#[divan::bench(args = [1, 2])]
fn split_4k(bencher: Bencher, views: usize) {
    let mut editor = editor();
    if views == 2 {
        let second = editor.split_view(Axis::Vertical).expect("a split");
        editor.scroll_view_to(second, SECOND_TOP).expect("scrolled");
    }
    bench_frames(bencher, editor);
}

/// One view without and with the loader in the minibuffer.
#[divan::bench(args = [false, true])]
fn loader_4k(bencher: Bencher, shown: bool) {
    let mut editor = editor();
    if shown {
        let start = Instant::now();
        editor
            .activities_mut()
            .start(ActivityId(1), "opening main.rs on box".to_owned(), start);
        editor.tick_activities(start + LOADER_SECONDS);
    }
    bench_frames(bencher, editor);
}

/// One cursor on the first line, then 10 000 spread evenly over the
/// document with the primary one on the first line: about 50 on screen.
#[divan::bench(args = [1, 10_000])]
fn cursors_4k(bencher: Bencher, cursors: usize) {
    bench_frames(bencher, with_cursors(cursors, 0));
}

/// The primary cursor on the first line and 9 999 more spread below
/// the screen.
#[divan::bench]
fn cursors_off_screen_4k(bencher: Bencher) {
    bench_frames(bencher, with_cursors(10_000, OFF_SCREEN));
}

/// A 4 KiB line of Rust over the document, the view at its start, then
/// scrolled 2000 px into it.
#[divan::bench(args = [false, true])]
fn long_line_4k(bencher: Bencher, scrolled: bool) {
    let line: String = "let value = call(1, \"two\"); "
        .chars()
        .cycle()
        .take(LONG_LINE)
        .collect();
    let mut editor = editor_of(&format!("{line}\n{}", document()));
    let mut text = text_system();
    let mut compositor = compositor();
    let view = editor.focused();
    for Viewport {
        view,
        rows,
        columns,
        width,
    } in compositor.viewports(&editor, &text, INPUT)
    {
        editor
            .set_view_size(view, rows, columns)
            .expect("view size");
        editor.set_view_width(view, width).expect("view width");
    }
    compositor.shape(&editor, &mut text, INPUT);
    for (view, measured) in compositor.follows(&editor, &text) {
        editor.follow_x(view, measured).expect("followed");
    }
    if scrolled {
        assert!(editor.scroll_view_x_to(view, SCROLLED).expect("scrolled"));
    }
    bencher.bench_local(|| {
        compositor.shape(&editor, &mut text, INPUT);
        for (view, measured) in compositor.follows(&editor, &text) {
            editor.follow_x(view, measured).expect("followed");
        }
        black_box(compositor.render(&editor, &text))
    });
}

/// One wheel notch down then one up over 100 000 lines of about 330
/// chars of prose from the middle of the file, a frame after each, with
/// soft wrap off, then on.
#[divan::bench(args = [false, true])]
fn wheel_wrapped_4k(bencher: Bencher, wrap: bool) {
    let mut editor = Editor::with_builtin_commands();
    let empty = editor.focused_view().document();
    let line = format!("{WRAPPED_LINE}\n");
    let document = editor.open_document(Rope::from_str(&line.repeat(WRAPPED_LINES)), None);
    editor.open_view(document).expect("a view");
    editor.close_document(empty).expect("closed scratch");
    let mut text = text_system();
    let advances = std::sync::Arc::new(text.advances());
    let (tab, cell) = (advances.tab(), advances.cell());
    editor.set_measure(Measure::new(move |g| advances.advance(g), tab, cell));
    editor.set_soft_wrap(wrap);
    let mut compositor = compositor();
    for Viewport {
        view,
        rows,
        columns,
        width,
    } in compositor.viewports(&editor, &text, INPUT)
    {
        editor
            .set_view_size(view, rows, columns)
            .expect("view size");
        editor.set_view_width(view, width).expect("view width");
    }
    let view = editor.focused();
    let middle = editor
        .focused_document()
        .text()
        .line_to_char(WRAPPED_LINES / 2);
    editor
        .set_selection(view, Selection::single(middle, middle + 1))
        .expect("moved");
    black_box(compositor.frame(&editor, &mut text, INPUT));
    let mut down = true;
    bencher.bench_local(|| {
        let notch = if down { NOTCH } else { -NOTCH };
        down = !down;
        assert!(editor.scroll_view(view, notch).expect("scrolled"));
        black_box(compositor.frame(&editor, &mut text, INPUT))
    });
}

/// About `lines` lines of Rust in one module, six blocks deep on every
/// screen.
fn nested(lines: usize) -> String {
    let mut text = String::from("mod m {\n");
    let chunk = format!(
        "{NESTED_HEAD}{}{NESTED_TAIL}",
        NESTED_LINE.repeat(NESTED_BODY)
    );
    let per_chunk = chunk.lines().count();
    for _ in 0..lines / per_chunk {
        text.push_str(&chunk);
    }
    text.push_str("}\n");
    text
}

/// A screen of the nested Rust file with code blocks off, then on.
#[divan::bench(args = [false, true])]
fn code_blocks_4k(bencher: Bencher, on: bool) {
    let mut editor = editor_of(&nested(DOCUMENT_LINES));
    editor.set_code_blocks(on);
    let view = editor.focused();
    let middle = editor
        .focused_document()
        .text()
        .line_to_char(SECOND_TOP + 3);
    editor
        .set_selection(view, Selection::single(middle, middle + 1))
        .expect("moved");
    bench_frames(bencher, editor);
}

/// A char typed then deleted in the middle of 100 000 nested lines, a
/// frame after each, with code blocks off, then on: each key edits the
/// tree, so the blocks are looked up again.
#[divan::bench(args = [false, true])]
fn code_blocks_key_4k(bencher: Bencher, on: bool) {
    let mut editor = editor_of(&nested(NESTED_LINES));
    editor.set_code_blocks(on);
    let mut text = text_system();
    let mut compositor = compositor();
    for Viewport {
        view,
        rows,
        columns,
        width,
    } in compositor.viewports(&editor, &text, INPUT)
    {
        editor
            .set_view_size(view, rows, columns)
            .expect("view size");
        editor.set_view_width(view, width).expect("view width");
    }
    let view = editor.focused();
    let document = editor.focused_document().text();
    let line = document.len_lines() / 2;
    let middle = document.line_to_char(line) + document.line(line).len_chars() - 1;
    editor
        .set_selection(view, Selection::point(middle))
        .expect("moved");
    editor.set_mode(Mode::Insert);
    black_box(compositor.frame(&editor, &mut text, INPUT));
    let mut typed = false;
    bencher.bench_local(|| {
        if typed {
            editor
                .run("delete_char_backward", Invocation::new(Instant::now()))
                .expect("deleted");
        } else {
            editor.insert_text("x", Instant::now()).expect("typed");
        }
        typed = !typed;
        let _ = editor.take_requests();
        black_box(compositor.frame(&editor, &mut text, INPUT))
    });
}

/// The changelog wrapped, as written or rendered, the cursor in its
/// middle and its views given their sizes.
fn changelog(rendered: bool) -> (Editor, TextSystem, Compositor) {
    let mut editor = editor_at(CHANGELOG, "/p/CHANGELOG.md");
    let mut text = text_system();
    let advances = std::sync::Arc::new(text.advances());
    let (tab, cell) = (advances.tab(), advances.cell());
    editor.set_measure(Measure::new(move |g| advances.advance(g), tab, cell));
    editor.set_soft_wrap(true);
    if rendered {
        editor
            .run("toggle_markdown_view", Invocation::new(Instant::now()))
            .expect("rendered");
    }
    assert_eq!(editor.markdown_rendered(editor.focused()), rendered);
    let mut compositor = compositor();
    for Viewport {
        view,
        rows,
        columns,
        width,
    } in compositor.viewports(&editor, &text, INPUT)
    {
        editor
            .set_view_size(view, rows, columns)
            .expect("view size");
        editor.set_view_width(view, width).expect("view width");
    }
    let view = editor.focused();
    let document = editor.focused_document().text();
    let middle = document.line_to_char(document.len_lines() / 2);
    editor
        .set_selection(view, Selection::single(middle, middle + 1))
        .expect("moved");
    black_box(compositor.frame(&editor, &mut text, INPUT));
    (editor, text, compositor)
}

/// A screen of the changelog as written, then rendered.
#[divan::bench(args = [false, true])]
fn markdown_4k(bencher: Bencher, rendered: bool) {
    let (editor, mut text, mut compositor) = changelog(rendered);
    bencher.bench_local(|| black_box(compositor.frame(&editor, &mut text, INPUT)));
}

/// The changelog scrolled one line down, then up, a frame after each.
#[divan::bench(args = [false, true])]
fn markdown_scroll_4k(bencher: Bencher, rendered: bool) {
    let (mut editor, mut text, mut compositor) = changelog(rendered);
    let view = editor.focused();
    let mut down = true;
    bencher.bench_local(|| {
        let notch = if down { 1 } else { -1 };
        down = !down;
        assert!(editor.scroll_view(view, notch).expect("scrolled"));
        black_box(compositor.frame(&editor, &mut text, INPUT))
    });
}

/// A char typed then deleted in the middle of the changelog, a frame
/// after each.
#[divan::bench(args = [false, true])]
fn markdown_key_4k(bencher: Bencher, rendered: bool) {
    let (mut editor, mut text, mut compositor) = changelog(rendered);
    editor.set_mode(Mode::Insert);
    let mut typed = false;
    bencher.bench_local(|| {
        if typed {
            editor
                .run("delete_char_backward", Invocation::new(Instant::now()))
                .expect("deleted");
        } else {
            editor.insert_text("x", Instant::now()).expect("typed");
        }
        typed = !typed;
        let _ = editor.take_requests();
        black_box(compositor.frame(&editor, &mut text, INPUT))
    });
}

/// `cursors` one-char ranges, the first on the first line and the others
/// spread evenly from line `from` to the end.
fn with_cursors(cursors: usize, from: usize) -> Editor {
    let mut editor = editor();
    let view = editor.focused();
    let text = editor.focused_document().text().clone();
    let lines = text.len_lines() - 1 - from;
    let ranges: Vec<Range> = (0..cursors)
        .map(|n| {
            let line = if n == 0 {
                0
            } else {
                from + n * lines / cursors
            };
            let start = text.line_to_char(line);
            Range::new(start, start + 1)
        })
        .collect();
    editor
        .set_selection(view, Selection::new(ranges, 0).expect("a selection"))
        .expect("selection");
    editor
}

const EDIT_CASES: [&str; 24] = [
    "rust/char/1k",
    "rust/char/20k",
    "rust/char/200k",
    "rust/backspace/1k",
    "rust/backspace/20k",
    "rust/backspace/200k",
    "rust/newline/1k",
    "rust/newline/20k",
    "rust/newline/200k",
    "rust/paste/1k",
    "rust/paste/20k",
    "rust/paste/200k",
    "plain/char/1k",
    "plain/char/20k",
    "plain/char/200k",
    "plain/backspace/1k",
    "plain/backspace/20k",
    "plain/backspace/200k",
    "plain/newline/1k",
    "plain/newline/20k",
    "plain/newline/200k",
    "plain/paste/1k",
    "plain/paste/20k",
    "plain/paste/200k",
];

const RUST_CASES: [&str; 12] = [
    "rust/char/1k",
    "rust/char/20k",
    "rust/char/200k",
    "rust/backspace/1k",
    "rust/backspace/20k",
    "rust/backspace/200k",
    "rust/newline/1k",
    "rust/newline/20k",
    "rust/newline/200k",
    "rust/paste/1k",
    "rust/paste/20k",
    "rust/paste/200k",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Char,
    Backspace,
    Newline,
    Paste,
}

#[derive(Debug, Clone, Copy)]
struct EditCase {
    tree: bool,
    kind: Kind,
    lines: usize,
}

impl EditCase {
    fn parse(case: &str) -> Self {
        let mut parts = case.split('/');
        let tree = parts.next() == Some("rust");
        let kind = match parts.next() {
            Some("char") => Kind::Char,
            Some("backspace") => Kind::Backspace,
            Some("newline") => Kind::Newline,
            _ => Kind::Paste,
        };
        let lines = match parts.next() {
            Some("1k") => 1_000,
            Some("20k") => 20_000,
            _ => 200_000,
        };
        Self { tree, kind, lines }
    }

    /// The nested Rust, or its blocks dedented out of the module as
    /// plain text, so lines at indent zero come every block.
    fn text(self) -> String {
        let rust = nested(self.lines);
        if self.tree {
            return rust;
        }
        let mut plain = String::with_capacity(rust.len());
        for line in rust
            .lines()
            .filter(|line| *line != "mod m {" && *line != "}")
        {
            plain.push_str(line.strip_prefix("    ").unwrap_or(line));
            plain.push('\n');
        }
        plain
    }

    const fn path(self) -> &'static str {
        if self.tree {
            "/p/src/nested.rs"
        } else {
            "/p/nested.txt"
        }
    }

    /// The edit at the call line nearest the middle and the one taking
    /// it back.
    fn edits(self, text: &Rope) -> (Edit, Edit) {
        let line = middle_call(text);
        let end = text.line_to_char(line + 1) - 1;
        let paste = NESTED_LINE.repeat(10);
        match self.kind {
            Kind::Char => (Edit::insert(end, "x"), Edit::delete(end, end + 1)),
            Kind::Backspace => (Edit::delete(end - 1, end), Edit::insert(end - 1, ";")),
            Kind::Newline => (Edit::insert(end, "\n"), Edit::delete(end, end + 1)),
            Kind::Paste => {
                let at = end + 1;
                let len = paste.chars().count();
                (Edit::insert(at, paste), Edit::delete(at, at + len))
            }
        }
    }
}

fn middle_call(text: &Rope) -> usize {
    (text.len_lines() / 2..text.len_lines())
        .find(|&line| text.line(line).to_string().trim() == NESTED_LINE.trim())
        .expect("a call line")
}

/// An editor on `case`'s document with a 4K view, its cursor at the
/// edit, one frame drawn; the edit and the one taking it back.
fn edit_setup(case: &str) -> (Editor, TextSystem, Compositor, Edit, Edit) {
    let case = EditCase::parse(case);
    let (mut editor, mut text, mut compositor) = sized_at(&case.text(), case.path());
    let view = editor.focused();
    let document = editor.focused_document().text().clone();
    let (forward, back) = case.edits(&document);
    editor
        .set_selection(view, Selection::point(forward.to))
        .expect("moved");
    black_box(compositor.frame(&editor, &mut text, INPUT));
    (editor, text, compositor, forward, back)
}

/// An editor on `source` at `path` with its views sized for a 4K frame.
fn sized_at(source: &str, path: &str) -> (Editor, TextSystem, Compositor) {
    let mut editor = editor_at(source, path);
    let text = text_system();
    let compositor = compositor();
    for Viewport {
        view,
        rows,
        columns,
        width,
    } in compositor.viewports(&editor, &text, INPUT)
    {
        editor
            .set_view_size(view, rows, columns)
            .expect("view size");
        editor.set_view_width(view, width).expect("view width");
    }
    (editor, text, compositor)
}

/// `edit` through `Editor::apply`, the parse it asks for left out.
fn apply_edit(editor: &mut Editor, edit: &Edit) {
    let view = editor.focused();
    let len = editor.focused_document().text().len_chars();
    let changes = ChangeSet::from_edits(len, [edit.clone()]).expect("an edit");
    editor
        .apply(view, &Transaction::new(changes), Instant::now())
        .expect("applied");
    let _ = editor.take_requests();
}

/// One editor key and its reverse of `case`, with a 4K frame after
/// each when `frames`.
fn code_blocks_edit(bencher: Bencher, case: &str, frames: bool) {
    let (mut editor, mut text, mut compositor, forward, back) = edit_setup(case);
    bencher.bench_local(|| {
        apply_edit(&mut editor, &forward);
        if frames {
            black_box(compositor.frame(&editor, &mut text, INPUT));
        }
        apply_edit(&mut editor, &back);
        if frames {
            black_box(compositor.frame(&editor, &mut text, INPUT));
        }
    });
}

/// The editor's key and its reverse, with no frame: the follow builds
/// the edges the keys drop.
#[divan::bench(args = EDIT_CASES, sample_count = 30)]
fn code_blocks_edit_key(bencher: Bencher, case: &str) {
    code_blocks_edit(bencher, case, false);
}

/// The editor's key and its reverse, a 4K frame after each.
#[divan::bench(args = EDIT_CASES, sample_count = 30)]
fn code_blocks_edit_frame(bencher: Bencher, case: &str) {
    code_blocks_edit(bencher, case, true);
}

/// `edit` through `Editor::apply` and the tree the parse it asks for
/// gives, with what that tree changed.
fn parsed_after(editor: &mut Editor, edit: &Edit) -> (Tree, Changed) {
    let view = editor.focused();
    let len = editor.focused_document().text().len_chars();
    let edits = ChangeSet::from_edits(len, [edit.clone()]).expect("an edit");
    editor
        .apply(view, &Transaction::new(edits), Instant::now())
        .expect("applied");
    let (document, version, grammar, text, old) = editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Syntax(SyntaxRequest::Parse {
                document,
                version,
                grammar,
                text,
                old,
            }) => Some((document, version, grammar, text, old)),
            _ => None,
        })
        .expect("a parse");
    let old = old.expect("an old tree");
    let tree = glyph_syntax::parse(grammar, &text, Some(&old)).expect("a tree");
    let changed = Changed::between(&old, &tree, &text);
    let _ = editor.parse_result(document, version, tree.clone(), Some(changed.clone()));
    (tree, changed)
}

/// The editor's key, the new tree it asks for given back and a 4K
/// frame, then the same for its reverse. The trees are parsed once
/// beforehand, as parses run off the frame, and the ones they replace
/// are freed outside the timing.
#[divan::bench(args = RUST_CASES, sample_count = 30)]
fn code_blocks_edit_parse(bencher: Bencher, case: &str) {
    let (mut editor, mut text, mut compositor, forward, back) = edit_setup(case);
    let (forward_tree, forward_changed) = parsed_after(&mut editor, &forward);
    let (back_tree, back_changed) = parsed_after(&mut editor, &back);
    black_box(compositor.frame(&editor, &mut text, INPUT));
    let reparse = |editor: &mut Editor, tree: Tree, changed: &Changed| {
        let document = editor.focused_view().document();
        let version = editor.focused_document().version();
        editor
            .parse_result(document, version, tree, Some(changed.clone()))
            .expect("taken")
    };
    bencher
        .with_inputs(|| (forward_tree.clone(), back_tree.clone()))
        .bench_local_values(|(forward_tree, back_tree)| {
            apply_edit(&mut editor, &forward);
            let first = reparse(&mut editor, forward_tree, &forward_changed);
            black_box(compositor.frame(&editor, &mut text, INPUT));
            apply_edit(&mut editor, &back);
            let second = reparse(&mut editor, back_tree, &back_changed);
            black_box(compositor.frame(&editor, &mut text, INPUT));
            (first, second)
        });
}

const SCAN_CASES: [&str; 4] = ["zero/1mb", "zero/10mb", "indented/1mb", "indented/10mb"];

/// `case`'s plain text: the nested Rust's blocks without the module
/// lines, of about 1 MB or 10 MB, dedented so lines at indent zero come
/// every block (`zero`) or left indented throughout (`indented`).
fn scan_text(case: &str) -> String {
    let (kind, size) = case.split_once('/').unwrap_or((case, "1mb"));
    let indented = kind == "indented";
    let bytes = if size == "10mb" { 10 << 20 } else { 1 << 20 };
    let chunk = format!(
        "{NESTED_HEAD}{}{NESTED_TAIL}",
        NESTED_LINE.repeat(NESTED_BODY)
    );
    let chunk = if indented {
        chunk
    } else {
        let mut plain = String::with_capacity(chunk.len());
        for line in chunk.lines() {
            plain.push_str(line.strip_prefix("    ").unwrap_or(line));
            plain.push('\n');
        }
        plain
    };
    chunk.repeat(bytes / chunk.len())
}

/// An editor on `case`'s text as plain text with its cursor at the end
/// of the call line nearest the middle, one 4K frame drawn.
fn scan_setup(case: &str) -> (Editor, TextSystem, Compositor, usize) {
    let (mut editor, mut text, mut compositor) = sized_at(&scan_text(case), "/p/nested.txt");
    let view = editor.focused();
    let document = editor.focused_document().text().clone();
    let at = document.line_to_char(middle_call(&document) + 1) - 1;
    editor
        .set_selection(view, Selection::point(at))
        .expect("moved");
    black_box(compositor.frame(&editor, &mut text, INPUT));
    (editor, text, compositor, at)
}

/// A char typed at the end of a line in the middle and deleted again, a
/// 4K frame after each.
#[divan::bench(args = SCAN_CASES, sample_count = 30)]
fn indent_scan_key(bencher: Bencher, case: &str) {
    let (mut editor, mut text, mut compositor, at) = scan_setup(case);
    let (forward, back) = (Edit::insert(at, "x"), Edit::delete(at, at + 1));
    bencher.bench_local(|| {
        apply_edit(&mut editor, &forward);
        black_box(compositor.frame(&editor, &mut text, INPUT));
        apply_edit(&mut editor, &back);
        black_box(compositor.frame(&editor, &mut text, INPUT));
    });
}

/// One line scrolled down and back up in the middle, a 4K frame after
/// each.
#[divan::bench(args = SCAN_CASES, sample_count = 30)]
fn indent_scan_scroll(bencher: Bencher, case: &str) {
    let (mut editor, mut text, mut compositor, _) = scan_setup(case);
    let view = editor.focused();
    bencher.bench_local(|| {
        assert!(editor.scroll_view(view, 1).expect("scrolled"));
        black_box(compositor.frame(&editor, &mut text, INPUT));
        assert!(editor.scroll_view(view, -1).expect("scrolled"));
        black_box(compositor.frame(&editor, &mut text, INPUT));
    });
}

/// What a call of a command that changed a file tells.
fn told(n: usize) -> [Event; 3] {
    let file = ChangedFile {
        path: "/p/src/net.rs".to_owned(),
        fate: Fate::Changed,
        pieces: vec![Piece {
            old: n + 1,
            new: n + 1,
            lines: vec![
                ChangedLine::Same("fn send(&self) -> Result<(), Error> {".to_owned()),
                ChangedLine::Removed("    let tries = 3;".to_owned()),
                ChangedLine::Added("    let tries = self.config.retry;".to_owned()),
            ],
        }],
    };
    [
        Event::ToolCall(ToolCall {
            id: n.to_string(),
            action: Action::Command {
                command: "cargo fmt && cargo test".to_owned(),
                note: Some("Run the tests".to_owned()),
                background: false,
                unsandboxed: false,
                more: Vec::new(),
            },
            parent: None,
        }),
        Event::ToolResult(ToolResult {
            call: n.to_string(),
            text: "running 12 tests\n12 passed".to_owned(),
            failed: false,
            changes: Some(Changes {
                files: vec![file],
                more: 0,
                shown: true,
            }),
            parent: None,
        }),
        Event::Text(Text {
            block: n as u64,
            part: Part::Whole("The **limit** is set:\n\n```rust\nlet a = 1;\n```".to_owned()),
            parent: None,
        }),
    ]
}

/// A conversation with `calls` in the only view.
fn conversation(calls: usize) -> Editor {
    let mut editor = Editor::with_builtin_commands();
    let root = PathBuf::from("/p");
    editor.set_directories(root.clone(), root);
    let now = Instant::now();
    editor
        .run("agent_new", Invocation::new(now))
        .expect("a conversation");
    editor.agent_trust(Path::new("/p"), true);
    editor.agent_events(1, (0..calls).flat_map(told).collect(), now);
    parse_trees(&mut editor);
    editor
}

fn conversation_view(editor: &Editor) -> glyph_editor::ViewId {
    let of_conversation = |document| {
        let doc = editor.document(document).expect("a document");
        doc.name().starts_with("Claude")
    };
    let mut views = editor.views();
    let found = views.find(|(_, view)| of_conversation(view.document()));
    found.expect("its view").0
}

/// A screen of a conversation at its end, then at its start.
#[divan::bench(args = [(20, false), (2_000, false), (2_000, true)])]
fn conversation_4k(bencher: Bencher, (calls, at_start): (usize, bool)) {
    let mut editor = conversation(calls);
    if at_start {
        let view = conversation_view(&editor);
        editor.scroll_view_to(view, 0).expect("scrolled");
    }
    bench_frames(bencher, editor);
}

/// A piece of an answer that comes in at the end of a conversation, with
/// code blocks off or on.
#[divan::bench(args = [(20, false), (20, true), (2_000, false), (2_000, true)], sample_count = 50)]
fn conversation_piece_4k(bencher: Bencher, (calls, blocks): (usize, bool)) {
    let mut editor = conversation(calls);
    editor.set_code_blocks(blocks);
    let mut text = text_system();
    let mut compositor = compositor();
    bencher.bench_local(|| {
        let piece = Event::Text(Text {
            block: u64::MAX,
            part: Part::Piece("so it is ".to_owned()),
            parent: None,
        });
        editor.agent_events(1, vec![piece], Instant::now());
        black_box(compositor.frame(&editor, &mut text, INPUT))
    });
}
