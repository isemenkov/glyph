use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::common::keys;
use crate::picker::{editor, open, rows, type_text};
use glyph_core::Rope;
use glyph_core::position::Encoding;
use glyph_editor::lsp::workspace_edit::{FileEdit, WorkspaceEdit};
use glyph_editor::{
    DocumentId, Editor, FileRequest, FileText, GrepAnswer, GrepLine, GrepMatch, PickerId,
    PickerKind, Place, PromptKind, Request, SearchRequest,
};

fn search(editor: &mut Editor, text: &str) -> (PickerId, u64) {
    type_text(editor, text);
    editor.tick(Instant::now() + Duration::from_secs(1));
    let asked: Vec<(PickerId, u64)> = editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Search(SearchRequest::Grep { picker, search, .. }) => Some((picker, search)),
            _ => None,
        })
        .collect();
    assert_eq!(asked.len(), 1, "{asked:?}");
    asked[0]
}

fn found(path: &str, line: usize, text: &str, range: std::ops::Range<usize>) -> GrepMatch {
    GrepMatch {
        path: PathBuf::from(path),
        line,
        line_text: Arc::new(GrepLine::new(text.to_owned())),
        bytes: range.clone(),
        range,
        start: None,
    }
}

fn answer(editor: &mut Editor, asked: (PickerId, u64), matches: Vec<GrepMatch>, done: bool) {
    assert!(editor.grep_result(
        asked.0,
        asked.1,
        GrepAnswer::Matches {
            matches,
            done,
            capped: false,
        },
    ));
}

fn hidden_opens(requests: &[Request]) -> Vec<PathBuf> {
    requests
        .iter()
        .filter_map(|request| match request {
            Request::File(FileRequest::Open {
                path,
                place: Place::Hidden,
            }) => Some(path.clone()),
            _ => None,
        })
        .collect()
}

fn saves(requests: &[Request]) -> usize {
    requests
        .iter()
        .filter(|request| matches!(request, Request::File(FileRequest::Save { .. })))
        .count()
}

fn hidden(editor: &mut Editor, path: &str, text: &str) -> DocumentId {
    editor.open_file(
        PathBuf::from(path),
        FileText::new(Rope::from_str(text)),
        Place::Hidden,
    )
}

fn text_of(editor: &Editor, doc: DocumentId) -> String {
    editor
        .document(doc)
        .map_or_default(|doc| doc.text().to_string())
}

fn replace_with(editor: &mut Editor, with: &str) {
    keys(editor, "A-R");
    assert_eq!(
        editor.prompt().map(|prompt| prompt.kind().clone()),
        Some(PromptKind::ReplaceFiles)
    );
    type_text(editor, with);
    keys(editor, "ret");
}

const A: &str = "/w/a.rs";
const B: &str = "/w/b.rs";
const C: &str = "/w/c.rs";

/// `rank` in a.rs, open with an unsaved edit, and in b.rs and c.rs,
/// closed.
fn rank_everywhere(editor: &mut Editor) -> DocumentId {
    let a = open(editor, A, "fn rank() {}\nlet r = rank(1);\n");
    keys(editor, "i");
    type_text(editor, "// x");
    keys(editor, "ret esc space /");
    let asked = search(editor, "rank");
    answer(
        editor,
        asked,
        vec![
            found(C, 3, "  rank(2)", 2..6),
            found(A, 1, "fn rank() {}", 3..7),
            found(B, 0, "rank", 0..4),
            found(A, 2, "let r = rank(1);", 8..12),
        ],
        true,
    );
    a
}

#[test]
fn a_literal_replace_is_reviewed_then_applied_unsaved_in_one_step_per_document() {
    let mut editor = editor();
    let a = rank_everywhere(&mut editor);
    replace_with(&mut editor, "score");
    let picker = editor.picker().unwrap_or_else(|| panic!("no review"));
    assert_eq!(
        picker.kind(),
        &PickerKind::Replace {
            pattern: "rank".to_owned(),
            with: "score".to_owned(),
        }
    );
    assert_eq!(picker.note(), Some("4 in 3 files"));
    assert_eq!(
        rows(&editor),
        [
            "a.rs  2:4  rank  fn score() {}",
            "a.rs  3:9  rank  let r = score(1);",
            "b.rs  1:1  rank  score",
            "c.rs  4:3  rank  score(2)",
        ]
    );
    keys(&mut editor, "down down A-d");
    assert_eq!(rows(&editor).len(), 3);
    assert_eq!(
        editor.picker().and_then(|picker| picker.note()),
        Some("3 in 2 files")
    );
    editor.take_requests();
    keys(&mut editor, "ret");
    assert!(editor.picker().is_none());
    let requests = editor.take_requests();
    assert_eq!(hidden_opens(&requests), [PathBuf::from(C)]);
    let c = hidden(&mut editor, C, "x\ny\nz\n  rank(2)\n");
    assert_eq!(
        text_of(&editor, a),
        "// x\nfn score() {}\nlet r = score(1);\n"
    );
    assert_eq!(text_of(&editor, c), "x\ny\nz\n  score(2)\n");
    assert_eq!(editor.message(), Some("replaced 3 in 2 files, 1 unsaved"));
    assert!(editor.document_at(&PathBuf::from(B)).is_none());
    assert_eq!(saves(&editor.take_requests()), 0);
    let view = editor.focused();
    assert_eq!(editor.undo(view), Ok(true));
    assert_eq!(
        text_of(&editor, a),
        "// x\nfn rank() {}\nlet r = rank(1);\n"
    );
    assert_eq!(text_of(&editor, c), "x\ny\nz\n  score(2)\n");
}

#[test]
fn a_regex_fills_in_groups_for_the_marked_rows_only() {
    let mut editor = editor();
    let a = open(&mut editor, A, "let r = rank(1);\n");
    keys(&mut editor, "space / A-r");
    editor.take_requests();
    let asked = search(&mut editor, r"(?<name>\w+)\((\d)\)");
    answer(
        &mut editor,
        asked,
        vec![
            found(A, 0, "let r = rank(1);", 8..15),
            found(C, 3, "  rank(2)", 2..9),
        ],
        true,
    );
    keys(&mut editor, "tab");
    replace_with(&mut editor, "${name}[$2]");
    assert_eq!(rows(&editor), ["a.rs  1:9  rank(1)  let r = rank[1];"]);
    editor.take_requests();
    keys(&mut editor, "ret");
    assert_eq!(hidden_opens(&editor.take_requests()), Vec::<PathBuf>::new());
    assert_eq!(text_of(&editor, a), "let r = rank[1];\n");
    assert_eq!(editor.message(), Some("replaced 1 in 1 file, 1 unsaved"));
}

#[test]
fn a_literal_search_replaces_with_the_text_as_typed() {
    let mut editor = editor();
    let a = open(&mut editor, A, "a.b axb\n");
    keys(&mut editor, "space /");
    let asked = search(&mut editor, "a.b");
    answer(&mut editor, asked, vec![found(A, 0, "a.b axb", 0..3)], true);
    replace_with(&mut editor, "$1$");
    keys(&mut editor, "ret");
    assert_eq!(text_of(&editor, a), "$1$ axb\n");
}

#[test]
fn a_match_whose_line_changed_since_the_search_is_skipped_and_counted() {
    let mut editor = editor();
    let a = open(&mut editor, A, "rank\n");
    keys(&mut editor, "space /");
    let asked = search(&mut editor, "rank");
    answer(
        &mut editor,
        asked,
        vec![found(A, 0, "rank", 0..4), found(C, 1, "rank()", 0..4)],
        true,
    );
    replace_with(&mut editor, "score");
    keys(&mut editor, "ret");
    hidden(&mut editor, C, "//\nrank() // changed\n");
    assert_eq!(text_of(&editor, a), "score\n");
    assert_eq!(
        editor.message(),
        Some("replaced 1 in 1 file, 1 unsaved, 1 skipped: changed since the search")
    );
    assert!(editor.document_at(&PathBuf::from(C)).is_none());
}

#[test]
fn nothing_is_replaced_when_every_line_changed() {
    let mut editor = editor();
    open(&mut editor, A, "x\n");
    keys(&mut editor, "space /");
    let asked = search(&mut editor, "rank");
    answer(&mut editor, asked, vec![found(C, 0, "rank", 0..4)], true);
    replace_with(&mut editor, "score");
    keys(&mut editor, "ret");
    hidden(&mut editor, C, "rank2\n");
    assert_eq!(
        editor.message(),
        Some("nothing replaced: 1 line changed since the search")
    );
    assert!(editor.document_at(&PathBuf::from(C)).is_none());
}

#[test]
fn replace_waits_for_the_search_and_esc_cancels_the_review() {
    let mut editor = editor();
    let a = open(&mut editor, A, "rank\n");
    keys(&mut editor, "space /");
    let asked = search(&mut editor, "rank");
    answer(&mut editor, asked, vec![found(A, 0, "rank", 0..4)], false);
    keys(&mut editor, "A-R");
    assert!(editor.prompt().is_none());
    assert_eq!(editor.message(), Some("the search is still running"));
    answer(&mut editor, asked, Vec::new(), true);
    replace_with(&mut editor, "score");
    keys(&mut editor, "esc");
    assert!(editor.picker().is_none());
    assert_eq!(text_of(&editor, a), "rank\n");
    keys(&mut editor, "space .");
    assert!(matches!(
        editor.picker().map(glyph_editor::Picker::kind),
        Some(PickerKind::Replace { .. })
    ));
    keys(&mut editor, "A-d");
    assert!(editor.picker().is_none());
    assert_eq!(editor.message(), Some("nothing left to replace"));
    assert_eq!(text_of(&editor, a), "rank\n");
}

#[test]
fn matches_sharing_a_long_line_are_replaced_and_undone_in_one_step() {
    let mut editor = editor();
    let part = format!("rank{}", "é".repeat(400));
    let line = part.repeat(40);
    let text = format!("{line}\n");
    let a = open(&mut editor, A, &text);
    keys(&mut editor, "space /");
    let asked = search(&mut editor, "rank");
    let shared = Arc::new(GrepLine::new(line));
    let matches = (0..40)
        .map(|n| GrepMatch {
            path: PathBuf::from(A),
            line: 0,
            line_text: Arc::clone(&shared),
            range: n * 404..n * 404 + 4,
            bytes: n * 804..n * 804 + 4,
            start: Some(n * 404),
        })
        .collect();
    answer(&mut editor, asked, matches, true);
    replace_with(&mut editor, "score");
    let shown = rows(&editor);
    assert_eq!(shown.len(), 40);
    assert!(shown[1].contains(&format!("…{}score", "é".repeat(100))));
    keys(&mut editor, "ret");
    assert_eq!(text_of(&editor, a), text.replace("rank", "score"));
    assert_eq!(editor.message(), Some("replaced 40 in 1 file, 1 unsaved"));
    let view = editor.focused();
    assert_eq!(editor.undo(view), Ok(true));
    assert_eq!(text_of(&editor, a), text);
}

#[test]
fn rows_marked_while_the_search_runs_are_the_ones_replaced() {
    let mut editor = editor();
    keys(&mut editor, "space /");
    let asked = search(&mut editor, "rank");
    answer(&mut editor, asked, vec![found(C, 3, "rank", 0..4)], false);
    keys(&mut editor, "tab");
    answer(
        &mut editor,
        asked,
        vec![found(B, 0, "rank b", 0..4), found(A, 0, "rank a", 0..4)],
        true,
    );
    replace_with(&mut editor, "score");
    assert_eq!(rows(&editor), ["c.rs  4:1  rank  score"]);
}

#[test]
fn frozen_rows_ranked_by_a_query_are_the_ones_replaced() {
    let mut editor = editor();
    keys(&mut editor, "space /");
    let asked = search(&mut editor, "rank");
    answer(
        &mut editor,
        asked,
        vec![found(C, 3, "rank c", 0..4), found(B, 0, "rank b", 0..4)],
        false,
    );
    keys(&mut editor, "A-f");
    type_text(&mut editor, "b.rs");
    crate::picker::answer(&mut editor);
    replace_with(&mut editor, "score");
    assert_eq!(rows(&editor), ["b.rs  1:1  rank  score b"]);
}

#[test]
fn matches_clamped_to_one_place_of_a_shorter_document_are_both_offered() {
    let mut editor = editor();
    open(&mut editor, A, "rank");
    keys(&mut editor, "space /");
    let asked = search(&mut editor, "rank");
    answer(
        &mut editor,
        asked,
        vec![found(A, 7, "rank y", 0..4), found(A, 5, "rank x", 0..4)],
        true,
    );
    let spots: Vec<_> = editor
        .picker()
        .into_iter()
        .flat_map(|picker| (0..2).filter_map(|n| picker.row(n)))
        .map(|(item, _)| item.target.spot().cloned())
        .collect();
    assert_eq!(spots.len(), 2);
    assert_eq!(spots[0], spots[1]);
    replace_with(&mut editor, "score");
    assert_eq!(
        rows(&editor),
        ["a.rs  6:1  rank  score x", "a.rs  8:1  rank  score y"]
    );
    keys(&mut editor, "A-d");
    assert_eq!(rows(&editor), ["a.rs  8:1  rank  score y"]);
}

/// Searches for `rank` and answers with `matches`.
fn searched(editor: &mut Editor, matches: Vec<GrepMatch>) {
    keys(editor, "space /");
    let asked = search(editor, "rank");
    answer(editor, asked, matches, true);
}

#[test]
fn a_review_of_over_a_hundred_files_warns_that_all_open() {
    let note = |files: usize| {
        let mut editor = editor();
        let matches = (0..files)
            .map(|n| found(&format!("/w/{n}.rs"), 0, "rank", 0..4))
            .collect();
        searched(&mut editor, matches);
        replace_with(&mut editor, "score");
        editor
            .picker()
            .and_then(|picker| picker.note())
            .map(str::to_owned)
    };
    assert_eq!(note(100).as_deref(), Some("100 in 100 files"));
    assert_eq!(
        note(101).as_deref(),
        Some("101 in 101 files, applying opens them all")
    );
}

#[test]
fn a_search_without_matches_has_nothing_to_replace() {
    let mut editor = editor();
    searched(&mut editor, Vec::new());
    keys(&mut editor, "A-R");
    assert!(editor.prompt().is_none());
    assert_eq!(editor.message(), Some("nothing to replace"));
}

#[test]
fn the_prompt_counts_the_matches_and_their_files() {
    let label = |matches| {
        let mut editor = editor();
        searched(&mut editor, matches);
        keys(&mut editor, "A-R");
        editor.prompt().map(|prompt| prompt.label().to_owned())
    };
    let one = vec![found(A, 0, "rank", 0..4), found(A, 1, "rank", 0..4)];
    assert_eq!(label(one).as_deref(), Some("replace 2 in 1 file with: "));
    let two = vec![found(A, 0, "rank", 0..4), found(B, 0, "rank", 0..4)];
    assert_eq!(label(two).as_deref(), Some("replace 2 in 2 files with: "));
}

#[test]
fn nothing_to_review_says_whether_matches_were_gone() {
    let message = |line: &str, with: &str| {
        let mut editor = editor();
        let matches = vec![found(A, 0, line, 0..4), found(A, 1, line, 0..4)];
        searched(&mut editor, matches);
        replace_with(&mut editor, with);
        assert!(editor.picker().is_none());
        editor.message().map(str::to_owned)
    };
    assert_eq!(
        message("rank", "rank").as_deref(),
        Some("nothing to replace: the text stays the same")
    );
    assert_eq!(
        message("gone", "score").as_deref(),
        Some("nothing to replace: 2 matches not found again")
    );
}

#[test]
fn only_the_changed_line_of_two_in_a_file_is_skipped() {
    let mut editor = editor();
    open(&mut editor, A, "x\n");
    let lines = vec![found(C, 0, "rank", 0..4), found(C, 1, "rank()", 0..4)];
    searched(&mut editor, lines);
    replace_with(&mut editor, "score");
    keys(&mut editor, "ret");
    let c = hidden(&mut editor, C, "rank\nrank() // changed\n");
    assert_eq!(text_of(&editor, c), "score\nrank() // changed\n");
    assert_eq!(
        editor.message(),
        Some("replaced 1 in 1 file, 1 unsaved, 1 skipped: changed since the search")
    );
}

#[test]
fn the_review_stays_while_another_edit_waits_for_its_files() {
    let mut editor = editor();
    let a = open(&mut editor, A, "rank\n");
    searched(&mut editor, vec![found(A, 0, "rank", 0..4)]);
    replace_with(&mut editor, "score");
    let edit = |path: &str| WorkspaceEdit {
        token: None,
        encoding: Encoding::Utf8,
        files: vec![FileEdit {
            path: PathBuf::from(path),
            edits: Vec::new(),
        }],
    };
    editor.apply_edit(edit(C));
    keys(&mut editor, "ret");
    assert_eq!(editor.message(), Some("another edit is being applied"));
    assert!(editor.picker().is_some());
    hidden(&mut editor, C, "x\n");
    keys(&mut editor, "ret");
    assert!(editor.picker().is_none());
    assert_eq!(text_of(&editor, a), "score\n");
}

#[test]
fn the_review_counts_the_matches_not_found_again() {
    let mut editor = editor();
    let matches = vec![found(A, 0, "rank", 0..4), found(A, 1, "gone", 0..4)];
    searched(&mut editor, matches);
    replace_with(&mut editor, "score");
    assert_eq!(
        editor.picker().and_then(|picker| picker.note()),
        Some("1 in 1 file, 1 skipped")
    );
}

#[test]
fn another_prompt_closed_keeps_the_replacement_asked_for() {
    let mut editor = editor();
    rank_everywhere(&mut editor);
    let first = editor.active_window();
    let second = editor.new_window();
    keys(&mut editor, "A-R");
    type_text(&mut editor, "score");
    assert_eq!(editor.activate(second), Ok(()));
    keys(&mut editor, ": esc");
    assert_eq!(editor.activate(first), Ok(()));
    keys(&mut editor, "ret");
    assert_eq!(
        editor.picker().map(glyph_editor::Picker::kind),
        Some(&PickerKind::Replace {
            pattern: "rank".to_owned(),
            with: "score".to_owned(),
        })
    );
}
