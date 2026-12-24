use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glyph_config::{KeymapFile, keymap};
use glyph_core::Rope;
use glyph_core::position::Encoding;
use glyph_editor::{
    DocumentId, Editor, Keymap, LspRequest, Mode, Request, SemanticToken, ServerFeatures, TokenKind,
};

use crate::common::keys;

fn served(text: &str, semantic: bool) -> (Editor, DocumentId) {
    let mut editor = Editor::with_builtin_commands();
    let keymap = Keymap::resolve(
        &keymap::defaults(),
        &KeymapFile::default(),
        editor.registry(),
    )
    .unwrap_or_else(|errors| panic!("{errors:?}"));
    editor.set_keymap(keymap);
    let doc = editor.open_document(Rope::from_str(text), Some(PathBuf::from("/w/a.rs")));
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .sync(doc, Encoding::Utf16)
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .set_server_features(
            doc,
            ServerFeatures {
                semantic_tokens: semantic,
                ..ServerFeatures::default()
            },
        )
        .unwrap_or_else(|err| panic!("{err}"));
    (editor, doc)
}

/// The sequence numbers of the semantic tokens requests taken now.
fn asked(editor: &mut Editor) -> Vec<u64> {
    editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Lsp(LspRequest::SemanticTokens { seq, .. }) => Some(seq),
            _ => None,
        })
        .collect()
}

fn token(start: usize, end: usize, kind: &str) -> SemanticToken {
    SemanticToken {
        start,
        end,
        kind: Arc::new(TokenKind::new(kind, [])),
    }
}

/// The text and first key of each token the focused view shows.
fn shown(editor: &Editor) -> Vec<(String, String)> {
    let text = editor.focused_document().text().to_string();
    editor
        .semantic_spans(editor.focused(), 0..usize::MAX)
        .into_iter()
        .map(|span| (text[span.bytes].to_owned(), span.kind.keys()[0].clone()))
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(text, key)| ((*text).to_owned(), (*key).to_owned()))
        .collect()
}

#[test]
fn the_server_is_asked_at_once_then_after_edits_settle() {
    let (mut editor, _) = served("a", true);
    let first = asked(&mut editor);
    assert_eq!(first.len(), 1);
    assert_eq!(asked(&mut editor), Vec::<u64>::new());
    editor.set_mode(Mode::Insert);
    keys(&mut editor, "x");
    keys(&mut editor, "y");
    assert_eq!(asked(&mut editor), Vec::<u64>::new());
    editor.tick(Instant::now() + Duration::from_millis(100));
    assert_eq!(asked(&mut editor), Vec::<u64>::new(), "too soon");
    editor.tick(Instant::now() + Duration::from_millis(400));
    let after = asked(&mut editor);
    assert_eq!(after.len(), 1, "one request for both edits");
    assert!(after[0] > first[0]);
}

#[test]
fn a_server_without_tokens_or_the_setting_off_is_not_asked() {
    let (mut editor, _) = served("a", false);
    assert_eq!(asked(&mut editor), Vec::<u64>::new());
    let (mut editor, _) = served("a", true);
    editor.set_semantic_tokens(false);
    assert_eq!(asked(&mut editor), Vec::<u64>::new());
    editor.set_semantic_tokens(true);
    assert_eq!(asked(&mut editor).len(), 1);
}

#[test]
fn an_answer_moves_through_edits_since_and_a_stale_one_is_dropped() {
    let (mut editor, doc) = served("fn f(a: u8) {}\n", true);
    let stale = asked(&mut editor)[0];
    editor.set_mode(Mode::Insert);
    keys(&mut editor, "x");
    assert_eq!(asked(&mut editor), Vec::<u64>::new());
    editor.tick(Instant::now() + Duration::from_millis(400));
    let seq = asked(&mut editor)[0];
    keys(&mut editor, "y");
    assert_eq!(
        editor.focused_document().text().to_string(),
        "xyfn f(a: u8) {}\n"
    );
    editor.semantic_tokens_result(doc, stale, vec![token(0, 2, "keyword")]);
    assert_eq!(shown(&editor), Vec::new(), "an older request's answer");
    editor.semantic_tokens_result(
        doc,
        seq,
        vec![token(4, 5, "function"), token(6, 7, "parameter")],
    );
    assert_eq!(
        shown(&editor),
        pairs(&[("f", "semantic.function"), ("a", "semantic.parameter")])
    );
    assert_eq!(
        editor
            .semantic_kind_at(doc, 7)
            .map(|kind| kind.keys()[0].clone()),
        Some("semantic.parameter".to_owned())
    );
    editor.set_semantic_tokens(false);
    assert_eq!(shown(&editor), Vec::new());
}

#[test]
fn a_refresh_asks_again_and_keeps_the_tokens_until_the_answer() {
    let (mut editor, doc) = served("f\n", true);
    let seq = asked(&mut editor)[0];
    editor.semantic_tokens_result(doc, seq, vec![token(0, 1, "function")]);
    assert_eq!(asked(&mut editor), Vec::<u64>::new());
    editor.refresh_semantic_tokens(doc);
    assert_eq!(asked(&mut editor).len(), 1);
    assert_eq!(shown(&editor), pairs(&[("f", "semantic.function")]));
}

#[test]
fn an_edit_restarts_the_wait_and_waiting_does_not() {
    let (mut editor, _) = served("a", true);
    assert_eq!(asked(&mut editor).len(), 1);
    editor.set_mode(Mode::Insert);
    keys(&mut editor, "x");
    asked(&mut editor);
    let first = editor.deadline().unwrap_or_else(|| panic!("no deadline"));
    let edited = Instant::now();
    while Instant::now() == edited {
        std::hint::spin_loop();
    }
    asked(&mut editor);
    assert_eq!(editor.deadline(), Some(first));
    keys(&mut editor, "y");
    asked(&mut editor);
    assert!(editor.deadline().is_some_and(|due| due > first));
}
