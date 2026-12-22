use std::path::PathBuf;
use std::time::{Duration, Instant};

use glyph_config::Snippet;
use glyph_core::Rope;
use glyph_editor::{CompletionItem, CompletionSettings, DocumentId, Editor, ServerFeatures};

use crate::popups::{asked, features, item, keys, labels, menu_of, served, text, typed};

fn snippet(prefix: &str, body: &str, languages: &[&str]) -> Snippet {
    Snippet {
        prefixes: vec![prefix.to_owned()],
        body: body.to_owned(),
        description: format!("my {prefix}"),
        languages: languages.iter().map(|&name| name.to_owned()).collect(),
    }
}

/// `text` in insert mode at `cursor` of a Rust file, with a function
/// snippet for Rust, one for Go and one for every language.
fn with_snippets(
    text: &str,
    cursor: usize,
    features: Option<ServerFeatures>,
    now: Instant,
) -> (Editor, DocumentId) {
    let (mut editor, doc) = served(text, cursor, features);
    editor.set_snippets(vec![
        snippet("fnn", "fn ${1:name}($2) {\n\t$0\n}", &["rust"]),
        snippet("fngo", "func", &["go"]),
        snippet("fnall", "all", &[]),
    ]);
    keys(&mut editor, "i", now);
    (editor, doc)
}

fn doc_rows(editor: &Editor) -> Vec<String> {
    editor
        .popups()
        .menu()
        .and_then(|menu| menu.doc())
        .map_or_else(Vec::new, |doc| {
            doc.rows(40).iter().map(|row| row.text.clone()).collect()
        })
}

#[test]
fn a_typed_prefix_lists_the_snippets_of_the_language_without_a_server() {
    let now = Instant::now();
    let (mut editor, _) = with_snippets("\n", 0, None, now);
    typed(&mut editor, "fn", now);
    editor.tick(now + Duration::from_millis(250));
    assert_eq!(asked(&mut editor), []);
    assert_eq!(labels(&editor), ["fnall", "fnn"]);
    keys(&mut editor, "down", now);
    let menu = editor.popups().menu().unwrap_or_else(|| panic!("no menu"));
    assert_eq!(menu.item(1).map(CompletionItem::kind_tag), Some("sn"));
    assert_eq!(
        doc_rows(&editor),
        ["my fnn", "", "fn name() {", "    ", "}"]
    );
}

#[test]
fn accepting_walks_the_tabstops_with_the_experiment_off() {
    let now = Instant::now();
    let (mut editor, _) = with_snippets("    fnn\n", 7, None, now);
    keys(&mut editor, "C-x tab", now);
    assert_eq!(text(&editor), "    fn name() {\n        \n    }\n");
    assert!(editor.in_snippet());
    typed(&mut editor, "go", now);
    keys(&mut editor, "tab", now);
    typed(&mut editor, "x", now);
    keys(&mut editor, "tab", now);
    assert!(!editor.in_snippet());
    typed(&mut editor, "y", now);
    assert_eq!(text(&editor), "    fn go(x) {\n        y\n    }\n");
}

#[test]
fn a_servers_snippet_stays_plain_with_the_experiment_off() {
    let now = Instant::now();
    let (mut editor, doc) = with_snippets("f\n", 1, Some(features()), now);
    let served = CompletionItem {
        insert_text: Some("foo(${1:a})$0".to_owned()),
        snippet: true,
        ..item("foo")
    };
    menu_of(&mut editor, doc, vec![served], now);
    assert_eq!(labels(&editor), ["foo", "fnall", "fnn"]);
    keys(&mut editor, "tab", now);
    assert_eq!(text(&editor), "foo(a)\n");
    assert!(!editor.in_snippet());
}

#[test]
fn a_shorter_word_brings_snippets_back() {
    let now = Instant::now();
    let (mut editor, doc) = with_snippets("fna\n", 3, Some(features()), now);
    menu_of(&mut editor, doc, vec![item("fnames")], now);
    assert_eq!(labels(&editor), ["fnames", "fnall"]);
    keys(&mut editor, "backspace", now);
    assert_eq!(labels(&editor), ["fnames", "fnall", "fnn"]);
}

#[test]
fn a_trigger_character_lists_no_snippets_until_a_word_is_typed() {
    let now = Instant::now();
    let (mut editor, doc) = with_snippets("a\n", 1, Some(features()), now);
    typed(&mut editor, ".", now);
    let Some(&(_, seq, _)) = asked(&mut editor).last() else {
        panic!("not asked");
    };
    assert!(editor.completion_result(doc, seq, false, vec![item("fnames")], now));
    assert_eq!(labels(&editor), ["fnames"]);
    typed(&mut editor, "f", now);
    assert_eq!(labels(&editor), ["fnames", "fnall", "fnn"]);
    keys(&mut editor, "backspace", now);
    assert_eq!(labels(&editor), ["fnames"]);
}

#[test]
fn a_trigger_character_with_an_empty_answer_opens_nothing() {
    let now = Instant::now();
    let (mut editor, doc) = with_snippets("a\n", 1, Some(features()), now);
    typed(&mut editor, ".", now);
    let Some(&(_, seq, _)) = asked(&mut editor).last() else {
        panic!("not asked");
    };
    assert!(editor.completion_result(doc, seq, false, Vec::new(), now));
    assert!(editor.popups().menu().is_none());
}

#[test]
fn asked_without_a_word_every_snippet_of_the_language_shows() {
    let now = Instant::now();
    let (mut editor, _) = with_snippets("\n", 0, None, now);
    keys(&mut editor, "C-x", now);
    assert_eq!(labels(&editor), ["fnall", "fnn"]);
}

#[test]
fn a_document_of_no_language_gets_the_snippets_for_every_one() {
    let now = Instant::now();
    let (mut editor, _) = with_snippets("\n", 0, None, now);
    keys(&mut editor, "esc", now);
    let doc = editor.open_document(Rope::from_str("fn\n"), Some(PathBuf::from("/w/notes")));
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    keys(&mut editor, "i C-x", now);
    assert_eq!(labels(&editor), ["fnall"]);
}

#[test]
fn snippets_join_words_and_new_ones_replace_the_old() {
    let now = Instant::now();
    let (mut editor, _) = with_snippets("fnword\nfn\n", 9, None, now);
    editor.set_completion_settings(CompletionSettings {
        words: true,
        ..CompletionSettings::default()
    });
    keys(&mut editor, "C-x", now);
    assert_eq!(labels(&editor), ["fnall", "fnn", "fnword"]);
    keys(&mut editor, "backspace", now);
    assert_eq!(labels(&editor), ["fnall", "fnn", "fnword"]);
    editor.set_snippets(vec![snippet("fresh", "x", &["rust"])]);
    keys(&mut editor, "esc i", now);
    keys(&mut editor, "C-x", now);
    assert_eq!(labels(&editor), ["fresh", "fnword"]);
}
