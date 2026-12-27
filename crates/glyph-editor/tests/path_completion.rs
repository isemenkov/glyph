use std::path::PathBuf;
use std::time::Instant;

use glyph_editor::edit::words;
use glyph_editor::{
    CompletionSettings, DirEntry, DocumentId, Editor, EntryKind, FileRequest, LspRequest, Request,
    SearchRequest, ServerFeatures,
};

use crate::popups::{features, item, keys, labels, served, text, typed};

fn settings(auto: bool, paths: bool) -> CompletionSettings {
    CompletionSettings {
        auto,
        paths,
        ..CompletionSettings::default()
    }
}

/// `served` at `/w/a.rs` with path completion as `paths` says.
fn pathed(
    text: &str,
    cursor: usize,
    features: Option<ServerFeatures>,
    auto: bool,
    paths: bool,
) -> (Editor, DocumentId) {
    let (mut editor, doc) = served(text, cursor, features);
    editor.set_completion_settings(settings(auto, paths));
    editor.take_requests();
    (editor, doc)
}

/// The directories asked since the last call, as (seq, dir), and the
/// completion requests' seqs.
fn requests(editor: &mut Editor) -> (Vec<(u64, PathBuf)>, Vec<u64>) {
    let mut dirs = Vec::new();
    let mut completions = Vec::new();
    for request in editor.take_requests() {
        match request {
            Request::File(FileRequest::ListPathDir { seq, dir }) => dirs.push((seq, dir)),
            Request::Lsp(LspRequest::Completion { seq, .. }) => completions.push(seq),
            _ => {}
        }
    }
    (dirs, completions)
}

fn listed(editor: &mut Editor) -> Vec<(u64, PathBuf)> {
    requests(editor).0
}

/// The one directory asked since the last call.
fn asked_dir(editor: &mut Editor, dir: &str) -> u64 {
    match listed(editor).as_slice() {
        [(seq, asked)] if asked == &PathBuf::from(dir) => *seq,
        other => panic!("asked {other:?}, not {dir}"),
    }
}

fn entry(name: &str, kind: EntryKind) -> DirEntry {
    DirEntry {
        name: name.to_owned(),
        kind,
        link: None,
    }
}

fn tree() -> Vec<DirEntry> {
    vec![
        entry(".git", EntryKind::Dir),
        entry("docs", EntryKind::Dir),
        entry("src", EntryKind::Dir),
        entry(".env", EntryKind::File),
        entry("main.rs", EntryKind::File),
        entry("notes.md", EntryKind::File),
    ]
}

#[test]
fn a_dot_slash_lists_the_document_directory_and_folders_walk_down() {
    let now = Instant::now();
    let (mut editor, _) = pathed("\n", 0, None, true, true);
    keys(&mut editor, "i", now);
    typed(&mut editor, "[a](.", now);
    assert_eq!(listed(&mut editor), []);
    typed(&mut editor, "/", now);
    let seq = asked_dir(&mut editor, "/w");
    assert!(editor.popups().menu().is_none());
    assert!(editor.path_dir_result(seq, tree(), now));
    assert_eq!(labels(&editor), ["docs/", "src/", "main.rs", "notes.md"]);
    let menu = editor.popups().menu().unwrap_or_else(|| panic!("no menu"));
    assert_eq!(menu.anchor(), 6);
    assert_eq!(
        menu.item(0).map(glyph_editor::CompletionItem::kind_tag),
        Some("fo")
    );
    assert_eq!(
        menu.item(2).map(glyph_editor::CompletionItem::kind_tag),
        Some("fi")
    );
    keys(&mut editor, "C-n tab", now);
    assert_eq!(text(&editor), "[a](./src/)\n");
    let seq = asked_dir(&mut editor, "/w/src");
    assert!(editor.path_dir_result(seq, vec![entry("lib.rs", EntryKind::File)], now));
    assert_eq!(labels(&editor), ["lib.rs"]);
    keys(&mut editor, "tab", now);
    assert_eq!(text(&editor), "[a](./src/lib.rs)\n");
    assert!(editor.popups().menu().is_none());
    assert_eq!(listed(&mut editor), []);
}

#[test]
fn the_query_filters_with_file_name_chars_without_reading_again() {
    let now = Instant::now();
    let (mut editor, _) = pathed("\n", 0, None, true, true);
    keys(&mut editor, "i", now);
    typed(&mut editor, "./", now);
    let seq = asked_dir(&mut editor, "/w");
    assert!(editor.path_dir_result(seq, tree(), now));
    typed(&mut editor, "n", now);
    assert_eq!(labels(&editor), ["notes.md", "main.rs"]);
    typed(&mut editor, "otes.", now);
    assert_eq!(labels(&editor), ["notes.md"]);
    typed(&mut editor, "q", now);
    assert!(editor.popups().menu().is_none());
    keys(&mut editor, "backspace", now);
    assert_eq!(labels(&editor), ["notes.md"]);
    keys(
        &mut editor,
        "backspace backspace backspace backspace backspace backspace",
        now,
    );
    assert_eq!(labels(&editor), ["docs/", "src/", "main.rs", "notes.md"]);
    assert_eq!(listed(&mut editor), []);
    keys(&mut editor, "tab", now);
    assert_eq!(text(&editor), "./docs/\n");
}

#[test]
fn hidden_entries_only_on_a_dot_query() {
    let now = Instant::now();
    let (mut editor, _) = pathed("\n", 0, None, true, true);
    keys(&mut editor, "i", now);
    typed(&mut editor, "~/", now);
    assert_eq!(listed(&mut editor), []);
    editor.set_home(Some(PathBuf::from("/home/u")));
    keys(&mut editor, "backspace", now);
    typed(&mut editor, "/", now);
    let seq = asked_dir(&mut editor, "/home/u");
    assert!(editor.path_dir_result(seq, tree(), now));
    assert_eq!(labels(&editor), ["docs/", "src/", "main.rs", "notes.md"]);
    typed(&mut editor, ".", now);
    let shown = labels(&editor);
    assert_eq!(shown[..2], [".git/", ".env"]);
    assert_eq!(shown.len(), 4);
    typed(&mut editor, "e", now);
    assert_eq!(labels(&editor), [".env"]);
    keys(&mut editor, "backspace backspace", now);
    assert_eq!(labels(&editor), ["docs/", "src/", "main.rs", "notes.md"]);
    assert_eq!(listed(&mut editor), []);
}

#[test]
fn a_newer_request_or_leaving_the_path_drops_the_listing() {
    let now = Instant::now();
    let (mut editor, _) = pathed("\n", 0, None, true, true);
    keys(&mut editor, "i", now);
    typed(&mut editor, "./sr", now);
    let first = asked_dir(&mut editor, "/w");
    typed(&mut editor, "c/", now);
    let second = asked_dir(&mut editor, "/w/src");
    assert!(!editor.path_dir_result(first, tree(), now));
    assert!(editor.popups().menu().is_none());
    assert!(editor.path_dir_result(second, vec![entry("lib.rs", EntryKind::File)], now));
    assert_eq!(labels(&editor), ["lib.rs"]);
    typed(&mut editor, " ../", now);
    assert!(editor.popups().menu().is_none());
    let third = asked_dir(&mut editor, "/w/..");
    typed(&mut editor, " ", now);
    assert!(!editor.path_dir_result(third, tree(), now));
    assert!(editor.popups().menu().is_none());
}

#[test]
fn leaving_the_path_closes_the_menu() {
    let now = Instant::now();
    let (mut editor, _) = pathed("\n", 0, None, true, true);
    keys(&mut editor, "i", now);
    typed(&mut editor, "./", now);
    let seq = asked_dir(&mut editor, "/w");
    assert!(editor.path_dir_result(seq, tree(), now));
    assert!(editor.popups().menu().is_some());
    typed(&mut editor, " ", now);
    assert!(editor.popups().menu().is_none());
    keys(&mut editor, "backspace", now);
    let seq = asked_dir(&mut editor, "/w");
    assert!(editor.path_dir_result(seq, tree(), now));
    assert!(editor.popups().menu().is_some());
    keys(&mut editor, "esc", now);
    assert!(editor.popups().menu().is_none());
}

#[test]
fn a_lone_slash_waits_for_the_next_char() {
    let now = Instant::now();
    let (mut editor, _) = pathed("\n", 0, None, true, true);
    keys(&mut editor, "i", now);
    typed(&mut editor, "a / b x /= y", now);
    assert_eq!(listed(&mut editor), []);
    typed(&mut editor, " /u", now);
    asked_dir(&mut editor, "/");
    let (mut manual, _) = pathed("\n", 0, None, false, true);
    keys(&mut manual, "i", now);
    typed(&mut manual, "/u", now);
    assert_eq!(listed(&mut manual), []);
    keys(&mut manual, "C-x", now);
    asked_dir(&mut manual, "/");
    typed(&mut manual, "sr/", now);
    asked_dir(&mut manual, "/usr");
    typed(&mut manual, "l", now);
    assert_eq!(listed(&mut manual), []);
}

#[test]
fn path_items_come_before_the_servers_whichever_answers_first() {
    let now = Instant::now();
    for path_first in [true, false] {
        let (mut editor, doc) = pathed("\n", 0, Some(features()), true, true);
        keys(&mut editor, "i", now);
        typed(&mut editor, "./", now);
        let dir = asked_dir(&mut editor, "/w");
        keys(&mut editor, "C-x", now);
        let (dirs, completions) = requests(&mut editor);
        assert_eq!(dirs, []);
        let [seq] = completions[..] else {
            panic!("asked {completions:?}");
        };
        if path_first {
            assert!(editor.path_dir_result(dir, tree(), now));
        }
        assert!(editor.completion_result(doc, seq, false, vec![item("mod_a")], now));
        if !path_first {
            assert_eq!(labels(&editor), ["mod_a"]);
            assert!(editor.path_dir_result(dir, tree(), now));
        }
        assert_eq!(
            labels(&editor),
            ["docs/", "src/", "main.rs", "notes.md", "mod_a"]
        );
        typed(&mut editor, "m", now);
        assert_eq!(labels(&editor), ["main.rs", "notes.md", "mod_a"]);
    }
}

#[test]
fn words_are_left_out_on_a_path() {
    let now = Instant::now();
    let (mut editor, _) = served("main mainly\n", 12, None);
    editor.set_completion_settings(CompletionSettings {
        words: true,
        paths: true,
        ..CompletionSettings::default()
    });
    for request in editor.take_requests() {
        if let Request::Search(SearchRequest::IndexWords {
            document,
            version,
            text,
        }) = request
        {
            assert!(
                editor
                    .words_result(document, version, words::scan(text.slice(..)))
                    .is_ok()
            );
        }
    }
    keys(&mut editor, "i", now);
    typed(&mut editor, "./ma", now);
    let seq = asked_dir(&mut editor, "/w");
    keys(&mut editor, "C-x", now);
    assert_eq!(listed(&mut editor), []);
    assert!(editor.popups().menu().is_none());
    assert!(editor.path_dir_result(seq, tree(), now));
    assert_eq!(labels(&editor), ["main.rs"]);
    typed(&mut editor, " ma", now);
    keys(&mut editor, "C-x", now);
    assert_eq!(labels(&editor), ["main", "mainly"]);
}

#[test]
fn turned_off_no_directory_is_listed() {
    let now = Instant::now();
    let (mut editor, _) = pathed("\n", 0, None, true, false);
    keys(&mut editor, "i", now);
    typed(&mut editor, "./s", now);
    keys(&mut editor, "C-x", now);
    assert_eq!(listed(&mut editor), []);
    assert!(editor.popups().menu().is_none());
}

#[test]
fn a_scratch_lists_from_the_project_root() {
    let now = Instant::now();
    let mut editor = Editor::with_builtin_commands();
    editor.set_directories(PathBuf::from("/p"), PathBuf::from("/p/root"));
    editor.set_completion_settings(settings(true, true));
    let doc = editor.open_document(glyph_core::Rope::new(), None);
    editor
        .show_document(doc)
        .unwrap_or_else(|err| panic!("{err}"));
    editor.take_requests();
    editor
        .run("insert_mode", glyph_editor::Invocation::new(now))
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .insert_text("../", now)
        .unwrap_or_else(|err| panic!("{err}"));
    asked_dir(&mut editor, "/p/root/..");
}

#[test]
fn a_path_at_the_end_of_the_text_is_completed() {
    let now = Instant::now();
    let (mut editor, doc) = pathed("./", 2, Some(features()), false, true);
    keys(&mut editor, "i C-x", now);
    let (dirs, completions) = requests(&mut editor);
    assert_eq!((dirs.len(), completions.len()), (1, 1));
    assert!(editor.path_dir_result(dirs[0].0, tree(), now));
    assert!(editor.completion_result(doc, completions[0], false, vec![item("own")], now));
    assert_eq!(
        labels(&editor),
        ["docs/", "src/", "main.rs", "notes.md", "own"]
    );
}

#[test]
fn a_path_menu_closes_at_another_path_of_its_directory() {
    let now = Instant::now();
    let (mut editor, _) = pathed("./ ./\n", 2, None, false, true);
    keys(&mut editor, "i C-x", now);
    let seq = asked_dir(&mut editor, "/w");
    assert!(editor.path_dir_result(seq, tree(), now));
    assert!(editor.popups().menu().is_some());
    keys(&mut editor, "end", now);
    assert!(editor.popups().menu().is_none());
}

#[test]
fn a_directory_of_hidden_entries_alone_lists_them_after_a_dot() {
    let now = Instant::now();
    let (mut editor, doc) = pathed("./.\n", 3, Some(features()), false, true);
    keys(&mut editor, "i C-x", now);
    let (dirs, completions) = requests(&mut editor);
    assert_eq!((dirs.len(), completions.len()), (1, 1));
    let entries = vec![entry(".env", EntryKind::File)];
    assert!(editor.path_dir_result(dirs[0].0, entries, now));
    assert_eq!(labels(&editor), [".env"]);
    assert!(editor.completion_result(doc, completions[0], false, Vec::new(), now));
    assert_eq!(labels(&editor), [".env"]);
}

#[test]
fn a_change_in_normal_mode_lists_no_directory() {
    let now = Instant::now();
    let (mut editor, _) = pathed("./src/ab\n", 6, None, true, true);
    let view = editor.focused();
    assert_eq!(
        editor.set_selection(view, glyph_core::Selection::single(6, 7)),
        Ok(())
    );
    keys(&mut editor, "d", now);
    assert_eq!(text(&editor), "./src/b\n");
    assert_eq!(listed(&mut editor), []);
}
