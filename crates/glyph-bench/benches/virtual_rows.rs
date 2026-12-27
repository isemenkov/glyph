//! Scrolling a 100 000-line file a wheel notch at a time and drawing the
//! 4K frame, without blocks, with 10 000 blocks of virtual rows and with
//! four inlays on every line; drawing a 10 000-char line with 1 000
//! swatches; building the rows of 10 000 diagnostics with every line
//! showing them; moving the cursor and deleting a char with only the
//! cursor's line showing its diagnostics; finding the colors of a 100 000-line CSS file's shown
//! lines after a wheel notch and after an edit.

#![allow(clippy::expect_used)]

use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use divan::{Bencher, black_box};
use glyph_config::Color;
use glyph_core::{Rope, Selection};
use glyph_editor::{
    Affinity, Block, BlockSource, Diagnostic, Editor, FileText, Inlay, InlayContent, InlaySource,
    InlineDiagnostics, Invocation, Measure, Mode, Place, Role, Severity, VirtualRow,
};
use glyph_render::{TextSettings, TextSystem};
use glyph_ui::{Compositor, FrameInput, Minibuffer, Panes, TabBar, Theme, Viewport};

const FAMILY: &str = "JetBrains Mono";
const LINES: usize = 100_000;
const BLOCKS: usize = 10_000;
const NOTCH: isize = 3;

fn main() {
    divan::main();
}

fn editor(blocks: bool) -> Editor {
    let text = (0..LINES).fold(String::new(), |mut text, n| {
        let _ = writeln!(text, "    let value_{n} = compute(input_{n}, {n});");
        text
    });
    let mut editor = Editor::with_builtin_commands();
    editor.set_directories(PathBuf::from("/p"), PathBuf::from("/p"));
    editor.open_file(
        PathBuf::from("/p/src/long.txt"),
        FileText::new(Rope::from_str(&text)),
        Place::Focused,
    );
    if blocks {
        let row = |n: usize| VirtualRow {
            text: format!("    let old_{n} = compute(old_{n});"),
            background: Some(Role::Dim),
            ..VirtualRow::default()
        };
        let blocks = (0..BLOCKS)
            .map(|n| Block {
                line: n * (LINES / BLOCKS),
                rows: Arc::new([row(2 * n), row(2 * n + 1)]),
            })
            .collect();
        let view = editor.focused();
        editor
            .set_blocks(view, BlockSource::Test, blocks)
            .expect("blocks");
    }
    editor
}

/// A type hint after the name, a swatch before the call, a hint before
/// each argument, at each line of `text`.
fn inlays(text: &Rope) -> Vec<Inlay> {
    let hint = |pos: usize, text: &str| Inlay {
        pos,
        affinity: Affinity::Before,
        content: InlayContent::Text {
            text: text.to_owned(),
            role: Role::Text,
        },
    };
    let mut out = Vec::new();
    for line in 0..text.len_lines() - 1 {
        let start = text.line_to_char(line);
        let content = text.line(line).to_string();
        let Some(name) = content.find(" =") else {
            continue;
        };
        let call = content.find("compute").unwrap_or(name);
        let open = content.find('(').unwrap_or(call) + 1;
        let comma = content.rfind(", ").unwrap_or(open) + 2;
        out.push(hint(start + name, ": i64"));
        out.push(Inlay {
            pos: start + call,
            affinity: Affinity::After,
            content: InlayContent::Swatch {
                color: Color::rgb(0x56, 0xa8, 0xf5),
            },
        });
        out.push(hint(start + open, "input: "));
        out.push(hint(start + comma, "n: "));
    }
    out
}

/// A compositor drawing the editor's views on a 4K window, the views
/// sized to it.
fn compositor(editor: &mut Editor) -> (Compositor, TextSystem, FrameInput) {
    let text = TextSystem::bundled_only(TextSettings {
        family: FAMILY.to_owned(),
        font_size: 14.0,
        line_height: 20.0,
        tab_width: 4,
        ligatures: true,
    });
    let mut compositor = Compositor::new(Theme::default());
    compositor.push(Box::new(TabBar::new()));
    compositor.push(Box::new(Panes::new()));
    compositor.push(Box::new(Minibuffer::new()));
    let input = FrameInput {
        size: (3840.0, 2160.0),
        cursor_visible: true,
        spinner: 0,
        scale: 1.0,
    };
    for Viewport {
        view,
        rows,
        columns,
        width,
    } in compositor.viewports(editor, &text, input)
    {
        editor
            .set_view_size(view, rows, columns)
            .expect("view size");
        editor.set_view_width(view, width).expect("view width");
    }
    (compositor, text, input)
}

/// One wheel notch down and the frame after it, back to the top at the
/// end of the file.
#[divan::bench(args = [false, true], sample_count = 200)]
fn scroll_frame_4k(bencher: Bencher, blocks: bool) {
    let mut editor = editor(blocks);
    let (mut compositor, mut text, input) = compositor(&mut editor);
    let view = editor.focused();
    bencher.bench_local(|| {
        if !editor.scroll_view(view, NOTCH).expect("scroll") {
            editor.scroll_view_to(view, 0).expect("scroll");
        }
        black_box(compositor.frame(&editor, &mut text, input))
    });
}

/// As `scroll_frame_4k` without blocks, with four inlays on every line.
#[divan::bench(sample_count = 200)]
fn scroll_frame_4k_inlays(bencher: Bencher) {
    let mut editor = editor(false);
    let document = editor.focused_view().document();
    let shown = inlays(editor.focused_document().text());
    editor
        .set_inlays(document, InlaySource::Test, shown)
        .expect("inlays");
    let (mut compositor, mut text, input) = compositor(&mut editor);
    let view = editor.focused();
    bencher.bench_local(|| {
        if !editor.scroll_view(view, NOTCH).expect("scroll") {
            editor.scroll_view_to(view, 0).expect("scroll");
        }
        black_box(compositor.frame(&editor, &mut text, input))
    });
}

/// The frame of a 10 000-char line with a swatch every ten chars, its
/// text changed between frames so it is shaped again.
#[divan::bench(sample_count = 100)]
fn long_line_swatches_frame_4k(bencher: Bencher) {
    let line = "#a1b2c3;  ".repeat(1000);
    let mut editor = Editor::with_builtin_commands();
    editor.set_directories(PathBuf::from("/p"), PathBuf::from("/p"));
    editor.open_file(
        PathBuf::from("/p/min.txt"),
        FileText::new(Rope::from_str(&format!(
            "{line}
"
        ))),
        Place::Focused,
    );
    let document = editor.focused_view().document();
    let swatches = |shift: usize| -> Vec<Inlay> {
        (0..1000)
            .map(|n| Inlay {
                pos: n * 10 + shift,
                affinity: Affinity::After,
                content: InlayContent::Swatch {
                    color: Color::rgb(0xa1, 0xb2, 0xc3),
                },
            })
            .collect()
    };
    let (mut compositor, mut text, input) = compositor(&mut editor);
    let mut shift = 0;
    bencher.bench_local(|| {
        shift = 1 - shift;
        editor
            .set_inlays(document, InlaySource::Test, swatches(shift))
            .expect("inlays");
        black_box(compositor.frame(&editor, &mut text, input))
    });
}

/// `count` warnings, spread evenly over the lines of `text`.
fn diagnostics(text: &Rope, count: usize) -> Vec<Diagnostic> {
    (0..count)
        .map(|n| {
            let start = text.line_to_char(n * (LINES / count)) + 8;
            Diagnostic {
                start,
                end: start + 5,
                severity: Severity::Warning,
                message: format!("unused variable: `value_{n}`"),
                source: Some("rustc".to_owned()),
                code: Some("unused_variables".to_owned()),
                docs: None,
                server: 0,
            }
        })
        .collect()
}

/// A new set of 10 000 diagnostics, one every tenth line, laid out on
/// rows under their lines with `other-lines` on.
#[divan::bench(sample_count = 50)]
fn diagnostics_rows(bencher: Bencher) {
    let mut editor = editor(false);
    let view = editor.focused();
    editor.set_view_size(view, 100, 200).expect("view size");
    editor.set_inline_diagnostics(InlineDiagnostics {
        other_lines: Some(Severity::Hint),
        ..InlineDiagnostics::default()
    });
    let document = editor.focused_view().document();
    let text = editor.focused_document().text().clone();
    let items = diagnostics(&text, BLOCKS);
    bencher.bench_local(|| {
        editor
            .set_diagnostics(document, items.clone())
            .expect("diagnostics");
        black_box(editor.blocks(view).expect("blocks").len())
    });
}

/// How many diagnostics the document has, and whether its lines wrap.
const CURSOR_LINE_CASES: [(usize, bool); 6] = [
    (0, false),
    (1_000, false),
    (10_000, false),
    (0, true),
    (1_000, true),
    (10_000, true),
];

/// The cursor on a line in the middle that has a diagnostic when there
/// are any, the inline diagnostics as they are by default. Wrapped lines
/// take two rows, the cursor on the second, so a row down is a line down.
fn cursor_line_editor((count, wrap): (usize, bool)) -> Editor {
    let mut editor = editor(false);
    let view = editor.focused();
    editor.set_view_size(view, 100, 200).expect("view size");
    if wrap {
        editor.set_measure(Measure::cells(10.0, 4));
        editor.set_soft_wrap(true);
        editor.set_view_width(view, 300.0).expect("view width");
    }
    let document = editor.focused_view().document();
    let text = editor.focused_document().text().clone();
    let start = text.line_to_char(LINES / 2) + 40;
    let cursor = Selection::single(start, start + 1);
    editor.set_selection(view, cursor).expect("selection");
    editor
        .set_diagnostics(document, diagnostics(&text, count))
        .expect("diagnostics");
    editor.take_requests();
    editor
}

fn run(editor: &mut Editor, command: &str) -> usize {
    editor
        .run(command, Invocation::new(Instant::now()))
        .expect("command");
    editor.take_requests().len()
}

/// The cursor moved to the next line, or back.
#[divan::bench(args = CURSOR_LINE_CASES, sample_count = 200)]
fn diagnostics_cursor_move(bencher: Bencher, case: (usize, bool)) {
    let mut editor = cursor_line_editor(case);
    let mut down = false;
    bencher.bench_local(|| {
        down = !down;
        let command = if down {
            "move_line_down"
        } else {
            "move_line_up"
        };
        black_box(run(&mut editor, command))
    });
}

/// The char under the cursor deleted, and put back untimed.
#[divan::bench(args = CURSOR_LINE_CASES, sample_count = 100, sample_size = 1)]
fn diagnostics_delete_char(bencher: Bencher, case: (usize, bool)) {
    let editor = RefCell::new(cursor_line_editor(case));
    let deleted = RefCell::new(false);
    bencher
        .with_inputs(|| {
            if deleted.replace(true) {
                run(&mut editor.borrow_mut(), "undo");
            }
        })
        .bench_local_values(|()| black_box(run(&mut editor.borrow_mut(), "delete_selection")));
}

/// A 100 000-line CSS file with two colors on every line, in a view of
/// 200 rows.
fn css_editor() -> Editor {
    let text = (0..LINES).fold(String::new(), |mut text, n| {
        let _ = writeln!(
            text,
            "  .c{n} {{ color: #{:06x}; background: rgb({} 0 0); }}",
            n * 97 % 0xff_ffff,
            n % 256
        );
        text
    });
    let mut editor = Editor::with_builtin_commands();
    editor.set_directories(PathBuf::from("/p"), PathBuf::from("/p"));
    editor.open_file(
        PathBuf::from("/p/long.css"),
        FileText::new(Rope::from_str(&text)),
        Place::Focused,
    );
    let view = editor.focused();
    editor.set_view_size(view, 200, 100).expect("view size");
    editor.take_requests();
    editor
}

/// One wheel notch down the CSS file and the swatches of the lines it
/// brings on screen.
#[divan::bench(sample_count = 200)]
fn color_swatches_notch(bencher: Bencher) {
    let mut editor = css_editor();
    let view = editor.focused();
    bencher.bench_local(|| {
        if !editor.scroll_view(view, NOTCH).expect("scroll") {
            editor.scroll_view_to(view, 0).expect("scroll");
        }
        black_box(editor.take_requests().len())
    });
}

/// A char typed on the CSS file's first line: every other shown line and
/// its margin is scanned for colors again.
#[divan::bench(sample_count = 200)]
fn color_swatches_edit(bencher: Bencher) {
    let mut editor = css_editor();
    editor.set_mode(Mode::Insert);
    bencher.bench_local(|| {
        editor.insert_text("x", Instant::now()).expect("insert");
        black_box(editor.take_requests().len())
    });
}
