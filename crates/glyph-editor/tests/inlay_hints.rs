use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use glyph_config::{KeymapFile, keymap};
use glyph_core::position::Encoding;
use glyph_core::{Rope, Selection};
use glyph_editor::{
    Affinity, Diagnostic, Doc, DocumentId, Editor, InlayHint, Keymap, LspRequest, Mode, Request,
    SWATCH_TEXT, ServerFeatures, Severity,
};

use crate::common::keys;

fn served(text: &str, on: bool, features: ServerFeatures) -> (Editor, DocumentId) {
    let mut editor = Editor::with_builtin_commands();
    let keymap = Keymap::resolve(
        &keymap::defaults(),
        &KeymapFile::default(),
        editor.registry(),
    )
    .unwrap_or_else(|errors| panic!("{errors:?}"));
    editor.set_keymap(keymap);
    editor.set_inlay_hints(on);
    let doc = editor.open_document(Rope::from_str(text), Some(PathBuf::from("/w/a.rs")));
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .sync(doc, Encoding::Utf16)
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .set_server_features(doc, features)
        .unwrap_or_else(|err| panic!("{err}"));
    (editor, doc)
}

fn hinting(text: &str) -> (Editor, DocumentId) {
    served(
        text,
        true,
        ServerFeatures {
            inlay_hints: true,
            ..ServerFeatures::default()
        },
    )
}

/// The sequence numbers and lines of the hint requests taken now.
fn asked(editor: &mut Editor) -> Vec<(u64, Range<usize>)> {
    editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Lsp(LspRequest::InlayHints { seq, lines, .. }) => Some((seq, lines)),
            _ => None,
        })
        .collect()
}

fn later(editor: &mut Editor, millis: u64) -> Vec<(u64, Range<usize>)> {
    editor.tick(Instant::now() + Duration::from_millis(millis));
    asked(editor)
}

fn hint(pos: usize, affinity: Affinity, text: &str) -> InlayHint {
    InlayHint {
        pos,
        affinity,
        text: text.to_owned(),
        tooltips: Vec::new(),
    }
}

fn shown(editor: &Editor) -> Vec<(usize, String)> {
    editor
        .inlays(editor.focused(), 0..usize::MAX)
        .iter()
        .map(|inlay| (inlay.pos, inlay.content.text().to_owned()))
        .collect()
}

fn at(editor: &mut Editor, pos: usize) {
    let view = editor.focused();
    assert_eq!(editor.set_selection(view, Selection::point(pos)), Ok(()));
}

#[test]
fn hints_show_padded_and_move_with_edits_until_the_next_answer() {
    let (mut editor, doc) = hinting("let a = f(1);\n");
    let first = asked(&mut editor);
    assert_eq!(first.len(), 1);
    editor.inlay_hints_result(
        doc,
        first[0].0,
        Some(vec![
            hint(5, Affinity::After, ": u8"),
            hint(10, Affinity::Before, "n: "),
        ]),
    );
    assert_eq!(shown(&editor), [(5, ": u8".into()), (10, "n: ".into())]);
    assert_eq!(asked(&mut editor), []);
    at(&mut editor, 5);
    keys(&mut editor, "i b c");
    assert_eq!(shown(&editor), [(7, ": u8".into()), (12, "n: ".into())]);
    assert_eq!(asked(&mut editor), []);
    assert_eq!(later(&mut editor, 100), [], "too soon");
    let second = later(&mut editor, 400);
    assert_eq!(second.len(), 1, "one request for both edits");
    editor.inlay_hints_result(
        doc,
        second[0].0,
        Some(vec![hint(7, Affinity::After, ": u16")]),
    );
    assert_eq!(shown(&editor), [(7, ": u16".into())]);
}

#[test]
fn hints_in_an_edited_range_are_dropped() {
    let (mut editor, doc) = hinting("let a = f(1);\n");
    let seq = asked(&mut editor)[0].0;
    editor.inlay_hints_result(
        doc,
        seq,
        Some(vec![
            hint(5, Affinity::After, ": u8"),
            hint(10, Affinity::Before, "n: "),
        ]),
    );
    let view = editor.focused();
    let selection = Selection::single(8, 12);
    assert_eq!(editor.set_selection(view, selection), Ok(()));
    keys(&mut editor, "d");
    assert_eq!(shown(&editor), [(5, ": u8".into())]);
}

#[test]
fn a_late_answer_moves_through_the_edits_and_is_asked_again() {
    let (mut editor, doc) = hinting("let a = 1;\n");
    let first = asked(&mut editor)[0].0;
    at(&mut editor, 0);
    keys(&mut editor, "i x y esc");
    let answer = || Some(vec![hint(5, Affinity::After, ": i32")]);
    editor.inlay_hints_result(doc, first, answer());
    assert_eq!(shown(&editor), [(7, ": i32".into())]);
    editor.inlay_hints_result(doc, first, Some(Vec::new()));
    assert_eq!(shown(&editor), [(7, ": i32".into())], "answered once");
    assert_eq!(asked(&mut editor), []);
    assert_eq!(later(&mut editor, 400).len(), 1);
}

#[test]
fn only_lines_near_the_screen_are_asked_as_they_come_near() {
    let (mut editor, doc) = hinting(&"x\n".repeat(1000));
    let view = editor.focused();
    let height = 20;
    assert_eq!(editor.set_view_size(view, height, 80), Ok(()));
    let first = asked(&mut editor);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].1, 0..height + 64);
    editor.inlay_hints_result(doc, first[0].0, Some(vec![hint(1, Affinity::After, "top")]));
    keys(&mut editor, "g e");
    assert_eq!(asked(&mut editor), [], "waits a moment");
    let second = later(&mut editor, 100);
    assert_eq!(second.len(), 1);
    let lines = second[0].1.clone();
    assert!(
        lines.start > first[0].1.end && lines.contains(&990),
        "{lines:?}"
    );
    assert!(lines.len() <= height + 128, "{lines:?}");
    editor.inlay_hints_result(
        doc,
        second[0].0,
        Some(vec![
            hint(1981, Affinity::After, "here"),
            hint(3, Affinity::After, "not asked"),
        ]),
    );
    assert_eq!(shown(&editor), [(1, "top".into()), (1981, "here".into())]);
    keys(&mut editor, "g g");
    assert_eq!(asked(&mut editor), []);
    assert_eq!(later(&mut editor, 400), [], "these lines are known");
}

#[test]
fn a_failed_request_keeps_the_hints_and_a_refresh_asks_at_once() {
    let (mut editor, doc) = hinting("let a = 1;\n");
    let seq = asked(&mut editor)[0].0;
    let answer = Some(vec![hint(5, Affinity::After, ": i32")]);
    editor.inlay_hints_result(doc, seq, answer);
    editor.refresh_inlay_hints(doc);
    let again = asked(&mut editor);
    assert_eq!(again.len(), 1);
    editor.inlay_hints_result(doc, again[0].0, None);
    assert_eq!(shown(&editor), [(5, ": i32".into())]);
    assert_eq!(asked(&mut editor), []);
    assert_eq!(later(&mut editor, 400), [], "not asked in a loop");
}

#[test]
fn the_toggle_shows_and_hides_and_the_session_keeps_it() {
    let features = ServerFeatures {
        inlay_hints: true,
        ..ServerFeatures::default()
    };
    let (mut editor, doc) = served("let a = 1;\n", false, features);
    assert_eq!(asked(&mut editor), []);
    assert_eq!(editor.session().and_then(|kept| kept.inlay_hints), None);
    keys(&mut editor, "space t i");
    assert_eq!(editor.message(), Some("inlay hints shown"));
    let seq = asked(&mut editor)[0].0;
    let answer = Some(vec![hint(5, Affinity::After, ": i32")]);
    editor.inlay_hints_result(doc, seq, answer);
    assert_eq!(shown(&editor).len(), 1);
    let kept = editor.session().unwrap_or_else(|| panic!("a session"));
    assert_eq!(kept.inlay_hints, Some(true));
    let mut next = Editor::with_builtin_commands();
    next.restore_session(kept);
    assert!(next.inlay_hints());
    next.leave_project();
    assert!(!next.inlay_hints(), "another project has its own");
    keys(&mut editor, "space t i");
    assert_eq!(editor.message(), Some("inlay hints hidden"));
    assert_eq!(shown(&editor), []);
    assert_eq!(asked(&mut editor), []);
    assert_eq!(editor.session().and_then(|kept| kept.inlay_hints), None);
}

#[test]
fn a_server_without_hints_is_not_asked_and_losing_them_drops_the_shown() {
    let (mut editor, _) = served("a", true, ServerFeatures::default());
    assert_eq!(asked(&mut editor), []);
    let (mut editor, doc) = hinting("let a = 1;\n");
    let seq = asked(&mut editor)[0].0;
    let answer = Some(vec![hint(5, Affinity::After, ": i32")]);
    editor.inlay_hints_result(doc, seq, answer);
    assert_eq!(
        editor.set_server_features(doc, ServerFeatures::default()),
        Ok(())
    );
    assert_eq!(asked(&mut editor), []);
    assert_eq!(shown(&editor), []);
}

#[test]
fn a_type_hint_shows_after_a_swatch_at_its_place() {
    let (mut editor, doc) = served(
        "a #ff0000",
        true,
        ServerFeatures {
            inlay_hints: true,
            document_colors: true,
            ..ServerFeatures::default()
        },
    );
    let seq = asked(&mut editor)[0].0;
    editor.inlay_hints_result(doc, seq, Some(vec![hint(2, Affinity::After, "t")]));
    asked(&mut editor);
    assert_eq!(shown(&editor), [(2, SWATCH_TEXT.into()), (2, "t".into())]);
}

fn hover_rows(editor: &Editor) -> Vec<String> {
    editor.popups().hover().map_or_else(Vec::new, |hover| {
        hover
            .markup()
            .rows(40)
            .iter()
            .map(|row| row.text.trim_end().to_owned())
            .collect()
    })
}

fn with_tooltips(editor: &mut Editor, doc: DocumentId) {
    let seq = asked(editor)[0].0;
    let told = InlayHint {
        tooltips: vec![Doc {
            markdown: false,
            text: "the size".to_owned(),
        }],
        ..hint(5, Affinity::After, ": u8")
    };
    let other = InlayHint {
        tooltips: vec![Doc {
            markdown: false,
            text: "next line".to_owned(),
        }],
        ..hint(12, Affinity::After, "x")
    };
    editor.inlay_hints_result(doc, seq, Some(vec![told, other]));
}

#[test]
fn hover_shows_the_tooltips_of_the_lines_hints_after_the_documentation() {
    let text = "let a = 1;\nb\n";
    let (mut editor, doc) = hinting(text);
    with_tooltips(&mut editor, doc);
    assert_eq!(editor.mode(), Mode::Normal);
    keys(&mut editor, "space k");
    let rows = hover_rows(&editor);
    assert!(rows.iter().any(|row| row == ": u8"), "{rows:?}");
    assert!(rows.iter().any(|row| row == "the size"), "{rows:?}");
    assert!(!rows.iter().any(|row| row == "next line"), "{rows:?}");

    let (mut editor, doc) = served(
        text,
        true,
        ServerFeatures {
            inlay_hints: true,
            hover: true,
            ..ServerFeatures::default()
        },
    );
    with_tooltips(&mut editor, doc);
    keys(&mut editor, "space k");
    assert_eq!(hover_rows(&editor), Vec::<String>::new(), "waits");
    let seq = editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Lsp(LspRequest::Hover { seq, .. }) => Some(seq),
            _ => None,
        })
        .unwrap_or_else(|| panic!("a hover"));
    let contents = Doc {
        markdown: false,
        text: "docs".to_owned(),
    };
    assert!(editor.hover_result(doc, seq, Some(contents)));
    let rows = hover_rows(&editor);
    let place = |text: &str| rows.iter().position(|row| row == text);
    assert_eq!(place("docs"), Some(0), "{rows:?}");
    assert!(place("the size") > place("docs"), "{rows:?}");
}

#[test]
fn a_new_setting_ends_the_toggle_and_the_same_one_keeps_it() {
    let (mut editor, _) = hinting("a\n");
    assert_eq!(editor.inlay_hints_toggled(), None);
    keys(&mut editor, "space t i");
    assert_eq!(editor.inlay_hints_toggled(), Some(false));
    editor.set_inlay_hints(true);
    assert_eq!(editor.inlay_hints_toggled(), Some(false));
    assert!(!editor.inlay_hints());
    editor.set_inlay_hints(false);
    assert_eq!(editor.inlay_hints_toggled(), None);
}

#[test]
fn the_deadline_is_when_the_edited_text_is_asked_for() {
    let (mut editor, _) = hinting("a\n");
    assert_eq!(asked(&mut editor).len(), 1);
    assert_eq!(editor.deadline(), None);
    keys(&mut editor, "i x");
    assert_eq!(asked(&mut editor), []);
    let due = editor.deadline().unwrap_or_else(|| panic!("no deadline"));
    editor.tick(due);
    assert_eq!(asked(&mut editor).len(), 1);
}

#[test]
fn an_edit_restarts_the_wait_and_waiting_does_not() {
    let (mut editor, _) = hinting("a\n");
    assert_eq!(asked(&mut editor).len(), 1);
    keys(&mut editor, "i x");
    assert_eq!(asked(&mut editor), []);
    let first = editor.deadline();
    assert!(first.is_some());
    assert_eq!(asked(&mut editor), []);
    assert_eq!(editor.deadline(), first);
    keys(&mut editor, "y");
    assert_eq!(asked(&mut editor), []);
    assert!(editor.deadline() > first);
}

#[test]
fn a_rule_parts_the_diagnostics_from_the_tooltips_without_a_server_s_hover() {
    let (mut editor, doc) = hinting("let a = 1;\nb\n");
    with_tooltips(&mut editor, doc);
    keys(&mut editor, "space k");
    let tooltips = hover_rows(&editor);
    assert_eq!(tooltips.first().map(String::as_str), Some(": u8"));
    let unused = Diagnostic {
        start: 0,
        end: 3,
        severity: Severity::Warning,
        message: "unused".to_owned(),
        source: None,
        code: None,
        docs: None,
        server: 0,
    };
    assert_eq!(editor.set_diagnostics(doc, vec![unused]), Ok(()));
    keys(&mut editor, "space k");
    let rows = hover_rows(&editor);
    let rules = rows.iter().filter(|row| row.contains('─')).count();
    assert_eq!(rows[0], "warning: unused");
    assert_eq!(rules, 1, "{rows:?}");
    assert!(rows.ends_with(&tooltips), "{rows:?}");
}
