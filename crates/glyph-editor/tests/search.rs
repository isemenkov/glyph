use std::path::PathBuf;
use std::time::Instant;

use crate::common::{setup_keys, state};
use glyph_config::{Key, KeyCode, KeySequence};
use glyph_core::search::{Found, Query, Skips, find_next, find_prev};
use glyph_core::{ChangeSet, Edit, Range, Rope};
use glyph_editor::{
    DocumentId, Editor, EditorError, FileText, KeyPress, Mode, Place, PromptKind, ReadOnly,
    Request, SearchKind, SearchRequest,
};

const N: Mode = Mode::Normal;

fn editor(marked: &str) -> Editor {
    setup_keys(N, marked)
}

fn press(key: Key) -> KeyPress {
    let text = match key.code {
        KeyCode::Char(c) => Some(c.to_string()),
        _ => None,
    };
    KeyPress {
        key,
        fallback: None,
        text,
    }
}

fn try_keys(editor: &mut Editor, keys: &str) -> Result<(), EditorError> {
    let sequence = KeySequence::parse(keys).unwrap_or_else(|err| panic!("{err}"));
    let now = Instant::now();
    for key in sequence.keys() {
        editor.key(&press(*key), now)?;
    }
    Ok(())
}

fn keys(editor: &mut Editor, keys: &str) {
    try_keys(editor, keys).unwrap_or_else(|err| panic!("{keys}: {err}"));
}

/// Types `text` one key per char, as into a prompt.
fn typing(editor: &mut Editor, text: &str) {
    for c in text.chars() {
        let key = Key::new(KeyCode::Char(c), glyph_config::Modifiers::NONE);
        editor
            .key(&press(key), Instant::now())
            .unwrap_or_else(|err| panic!("{c}: {err}"));
    }
}

/// `prompt` (a key), `pattern` typed, then `ret`.
fn try_search(editor: &mut Editor, prompt: &str, pattern: &str) -> Result<(), EditorError> {
    keys(editor, prompt);
    typing(editor, pattern);
    try_keys(editor, "ret")
}

fn search(editor: &mut Editor, prompt: &str, pattern: &str) {
    try_search(editor, prompt, pattern).unwrap_or_else(|err| panic!("{pattern}: {err}"));
}

fn try_line(editor: &mut Editor, line: &str) -> Result<(), EditorError> {
    keys(editor, ":");
    typing(editor, line);
    try_keys(editor, "ret")
}

fn line(editor: &mut Editor, text: &str) {
    try_line(editor, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}

fn register(editor: &Editor, name: char) -> Option<String> {
    editor
        .registers()
        .get(name)
        .map(|values| values.iter().map(ToString::to_string).collect())
}

fn message(editor: &Editor) -> Option<&str> {
    editor.message()
}

fn kind(editor: &Editor) -> Option<PromptKind> {
    editor.prompt().map(|prompt| prompt.kind().clone())
}

#[test]
fn slash_selects_the_next_match_and_n_repeats_it() {
    let mut e = editor("#[x|]# foo bar foo");
    keys(&mut e, "/");
    assert_eq!(kind(&e), Some(PromptKind::Search(SearchKind::Forward)));
    assert_eq!(
        e.prompt().map(|p| p.label().to_owned()).as_deref(),
        Some("search: ")
    );
    typing(&mut e, "foo");
    keys(&mut e, "ret");
    assert_eq!(e.prompt(), None);
    assert_eq!(state(&e), "x #[foo|]# bar foo");
    assert_eq!(register(&e, '/').as_deref(), Some("foo"));
    assert_eq!(message(&e), None);
    keys(&mut e, "n");
    assert_eq!(state(&e), "x foo bar #[foo|]#");
    keys(&mut e, "n");
    assert_eq!(state(&e), "x #[foo|]# bar foo");
    assert_eq!(message(&e), Some("search wrapped around"));
    keys(&mut e, "N");
    assert_eq!(state(&e), "x foo bar #[foo|]#");
    assert_eq!(message(&e), Some("search wrapped around"));
    keys(&mut e, "N");
    assert_eq!(state(&e), "x #[foo|]# bar foo");
    assert_eq!(message(&e), None);
    keys(&mut e, "3 n");
    assert_eq!(state(&e), "x foo bar #[foo|]#");
    assert_eq!(message(&e), Some("search wrapped around"));
}

#[test]
fn question_mark_searches_backward() {
    let mut e = editor("foo bar foo #[x|]#");
    keys(&mut e, "?");
    assert_eq!(
        e.prompt().map(|p| p.label().to_owned()).as_deref(),
        Some("rsearch: ")
    );
    typing(&mut e, "foo");
    keys(&mut e, "ret");
    assert_eq!(state(&e), "foo bar #[foo|]# x");
    keys(&mut e, "N");
    assert_eq!(state(&e), "#[foo|]# bar foo x");
    keys(&mut e, "n");
    assert_eq!(state(&e), "foo bar #[foo|]# x");
}

#[test]
fn several_ranges_become_the_match_in_normal_mode() {
    let mut e = editor("#[a|]# x #(a|)# x");
    search(&mut e, "/", "x");
    assert_eq!(state(&e), "a #[x|]# a x");
}

#[test]
fn no_match_leaves_the_selection_with_a_message() {
    let mut e = editor("#[a|]#bc");
    search(&mut e, "/", "zz");
    assert_eq!(state(&e), "#[a|]#bc");
    assert_eq!(message(&e), Some("no match for zz"));
    assert_eq!(register(&e, '/').as_deref(), Some("zz"));
    keys(&mut e, "n");
    assert_eq!(message(&e), Some("no match for zz"));
    let mut e = editor("#[a|]#bc");
    assert_eq!(try_keys(&mut e, "n"), Err(EditorError::EmptyRegister('/')));
}

#[test]
fn typing_previews_and_esc_restores() {
    let mut e = editor("#[a|]#bc abc");
    keys(&mut e, "/");
    typing(&mut e, "b");
    assert_eq!(state(&e), "a#[b|]#c abc");
    typing(&mut e, "c");
    assert_eq!(state(&e), "a#[bc|]# abc");
    typing(&mut e, "x");
    assert_eq!(state(&e), "#[a|]#bc abc");
    keys(&mut e, "backspace");
    assert_eq!(state(&e), "a#[bc|]# abc");
    keys(&mut e, "C-u");
    assert_eq!(state(&e), "#[a|]#bc abc");
    typing(&mut e, "abc");
    assert_eq!(state(&e), "abc #[abc|]#");
    keys(&mut e, "esc");
    assert_eq!(e.prompt(), None);
    assert_eq!(state(&e), "#[a|]#bc abc");
    assert_eq!(register(&e, '/'), None);
    keys(&mut e, "/");
    typing(&mut e, "c");
    keys(&mut e, "C-c");
    assert_eq!(state(&e), "#[a|]#bc abc");
    keys(&mut e, "/");
    keys(&mut e, "backspace");
    assert_eq!(e.prompt(), None);
    assert_eq!(state(&e), "#[a|]#bc abc");
}

#[test]
fn the_preview_scrolls_and_esc_scrolls_back() {
    let text: String = (0..100)
        .flat_map(|n| ["line ".to_owned(), n.to_string(), "\n".to_owned()])
        .collect();
    let mut e = editor(&format!("#[l|]#{}", &text[1..]));
    let view = e.focused();
    e.set_view_size(view, 10, 0)
        .unwrap_or_else(|err| panic!("{err}"));
    keys(&mut e, "/");
    typing(&mut e, "line 90");
    assert!(e.focused_view().top() > 80, "{}", e.focused_view().top());
    keys(&mut e, "esc");
    assert_eq!(e.focused_view().top(), 0);
    assert_eq!(e.focused_view().selection().primary(), Range::new(0, 1));
}

#[test]
fn an_invalid_pattern_keeps_the_preview_and_fails_on_ret() {
    let mut e = editor("#[a|]#b(c");
    keys(&mut e, "/");
    typing(&mut e, "b");
    assert_eq!(state(&e), "a#[b|]#(c");
    typing(&mut e, "(");
    assert_eq!(state(&e), "a#[b|]#(c");
    let result = try_keys(&mut e, "ret");
    let Err(EditorError::InvalidPattern(err)) = result else {
        panic!("{result:?}");
    };
    assert_eq!(err.to_string(), "unclosed group");
    assert_eq!(e.prompt(), None);
    assert_eq!(state(&e), "#[a|]#b(c");
    assert_eq!(register(&e, '/'), None);
}

#[test]
fn an_empty_line_searches_for_the_last_pattern() {
    let mut e = editor("#[x|]# ab ab");
    assert_eq!(
        try_search(&mut e, "/", ""),
        Err(EditorError::EmptyRegister('/'))
    );
    search(&mut e, "/", "ab");
    assert_eq!(state(&e), "x #[ab|]# ab");
    search(&mut e, "/", "");
    assert_eq!(state(&e), "x ab #[ab|]#");
    search(&mut e, "?", "");
    assert_eq!(state(&e), "x #[ab|]# ab");
    assert_eq!(e.search_history().collect::<Vec<_>>(), ["ab"]);
}

#[test]
fn patterns_have_their_own_history() {
    let mut e = editor("#[x|]# a b");
    search(&mut e, "/", "a");
    search(&mut e, "?", "b");
    assert_eq!(e.search_history().collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(e.history().count(), 0);
    keys(&mut e, "/");
    keys(&mut e, "up");
    assert_eq!(
        e.prompt().map(|p| p.input().to_owned()).as_deref(),
        Some("b")
    );
    keys(&mut e, "up");
    assert_eq!(
        e.prompt().map(|p| p.input().to_owned()).as_deref(),
        Some("a")
    );
    keys(&mut e, "tab");
    assert_eq!(
        e.prompt().map(|p| p.input().to_owned()).as_deref(),
        Some("a")
    );
    keys(&mut e, "esc");
    keys(&mut e, ":");
    keys(&mut e, "up");
    assert_eq!(
        e.prompt().map(|p| p.input().to_owned()).as_deref(),
        Some("")
    );
}

#[test]
fn star_searches_for_the_selected_words() {
    let mut e = editor("#[foo|]# foobar foo");
    keys(&mut e, "*");
    assert_eq!(register(&e, '/').as_deref(), Some(r"\bfoo\b"));
    assert_eq!(message(&e), Some(r"register / set to \bfoo\b"));
    assert_eq!(state(&e), "#[foo|]# foobar foo");
    keys(&mut e, "n");
    assert_eq!(state(&e), "foo foobar #[foo|]#");
    let mut e = editor("#[foo|]# foobar foo");
    keys(&mut e, "A-*");
    assert_eq!(register(&e, '/').as_deref(), Some("foo"));
    keys(&mut e, "n");
    assert_eq!(state(&e), "foo #[foo|]#bar foo");
    let mut e = editor("f#[oo|]# foo");
    keys(&mut e, "*");
    assert_eq!(register(&e, '/').as_deref(), Some(r"oo\b"));
    let mut e = editor("#[a.b|]# #(a.b|)# #(c+|)#");
    keys(&mut e, "*");
    assert_eq!(register(&e, '/').as_deref(), Some(r"\ba\.b\b|\bc\+"));
}

#[test]
fn c_deletes_and_inserts_as_one_undo_step() {
    let mut e = editor("a#[bc|]#d");
    keys(&mut e, "c");
    assert_eq!(e.mode(), Mode::Insert);
    assert_eq!(state(&e), "a#[|]#d");
    assert_eq!(register(&e, '"').as_deref(), Some("bc"));
    assert_eq!(e.insert_text("xy", Instant::now()), Ok(true));
    keys(&mut e, "esc");
    assert_eq!(e.focused_document().text().to_string(), "axyd");
    keys(&mut e, "u");
    assert_eq!(e.focused_document().text().to_string(), "abcd");
    let mut e = editor("a#[bc|]#d");
    keys(&mut e, "A-c");
    assert_eq!(state(&e), "a#[|]#d");
    assert_eq!(register(&e, '"'), None);
    let mut e = editor("#[ab|]#c#(ab|)#c");
    keys(&mut e, "c");
    assert_eq!(state(&e), "#[|]#c#(|)#c");
    assert_eq!(e.insert_text("x", Instant::now()), Ok(true));
    assert_eq!(e.focused_document().text().to_string(), "xcxc");
    let mut e = editor("ab#[c|]#\nd");
    keys(&mut e, "c");
    assert_eq!(state(&e), "ab#[|]#\nd");
}

#[test]
fn s_then_c_replaces_every_match() {
    let mut e = editor("#[f|]#oo x foo");
    keys(&mut e, "%");
    search(&mut e, "s", "foo");
    assert_eq!(state(&e), "#[foo|]# x #(foo|)#");
    assert_eq!(register(&e, '/').as_deref(), Some("foo"));
    keys(&mut e, "c");
    assert_eq!(e.insert_text("bar", Instant::now()), Ok(true));
    keys(&mut e, "esc");
    assert_eq!(e.focused_document().text().to_string(), "bar x bar");
    keys(&mut e, "u");
    assert_eq!(e.focused_document().text().to_string(), "foo x foo");
}

#[test]
fn n_in_select_mode_adds_the_match() {
    let mut e = editor("#[x|]# foo foo foo");
    search(&mut e, "/", "foo");
    keys(&mut e, "v n");
    assert_eq!(state(&e), "x #(foo|)# #[foo|]# foo");
    keys(&mut e, "n");
    assert_eq!(state(&e), "x #(foo|)# #(foo|)# #[foo|]#");
    assert_eq!(e.mode(), Mode::Select);
}

#[test]
fn s_selects_the_matches_in_each_range() {
    let mut e = editor("#[fo|]#o #(foo|)#");
    search(&mut e, "s", "o");
    assert_eq!(state(&e), "f#[o|]#o f#(o|)##(o|)#");
    let mut e = editor("#(fo|)#o #[foo|]#");
    search(&mut e, "s", "o");
    assert_eq!(state(&e), "f#(o|)#o f#[o|]##(o|)#");
}

#[test]
fn split_keeps_the_parts_between_matches() {
    let mut e = editor("#[,a,,b,|]#");
    search(&mut e, "S", ",");
    assert_eq!(state(&e), ",#[a|]#,,#(b|)#,");
    let mut e = editor("#[a, b|]# #(c|)#");
    search(&mut e, "S", ", ");
    assert_eq!(state(&e), "#[a|]#, #(b|)# #(c|)#");
}

#[test]
fn keep_and_remove_ranges_by_match() {
    let mut e = editor("#[ab|]# #(cd|)# #(ae|)#");
    search(&mut e, "K", "a");
    assert_eq!(state(&e), "#[ab|]# cd #(ae|)#");
    let mut e = editor("#[ab|]# #(cd|)# #(ae|)#");
    search(&mut e, "A-K", "a");
    assert_eq!(state(&e), "ab #[cd|]# ae");
    assert_eq!(register(&e, '/').as_deref(), Some("a"));
}

#[test]
fn no_range_left_keeps_the_selection() {
    for (prompt, pattern) in [("s", "z"), ("K", "z"), ("A-K", "a"), ("S", "a+")] {
        let mut e = editor("#[aa|]# b");
        search(&mut e, prompt, pattern);
        assert_eq!(state(&e), "#[aa|]# b", "{prompt}");
        assert_eq!(
            message(&e).map(str::to_owned),
            Some(format!("no match for {pattern}")),
            "{prompt}"
        );
    }
}

#[test]
fn regex_selections_preview_too() {
    let mut e = editor("#[a b a|]#");
    keys(&mut e, "s");
    typing(&mut e, "a");
    assert_eq!(state(&e), "#[a|]# b #(a|)#");
    keys(&mut e, "esc");
    assert_eq!(state(&e), "#[a b a|]#");
}

#[test]
fn too_much_selected_text_is_refused() {
    let mut e = editor("#[abcd|]#");
    e.set_scan_limit(3);
    assert_eq!(
        try_search(&mut e, "s", "a"),
        Err(EditorError::SelectionTooLarge)
    );
    assert_eq!(state(&e), "#[abcd|]#");
    assert_eq!(
        try_line(&mut e, "s/a/b/"),
        Err(EditorError::SelectionTooLarge)
    );
    e.set_scan_limit(4);
    search(&mut e, "s", "a");
    assert_eq!(state(&e), "#[a|]#bcd");
}

#[test]
fn a_pattern_that_matches_empty_too_often_stops() {
    let filler = "x".repeat(60_000);
    let whole = format!("#[{filler}ab|]#");
    for prompt in ["s", "S", "K", "A-K"] {
        let mut e = editor(&whole);
        let stopped = try_search(&mut e, prompt, "a*b*");
        assert_eq!(stopped, Err(EditorError::SearchStopped), "{prompt}");
        assert_eq!(state(&e), whole, "{prompt}");
    }
    let mut e = editor(&whole);
    let stopped = try_line(&mut e, "s/a*b*/y/");
    assert_eq!(stopped, Err(EditorError::SearchStopped));
    assert_eq!(state(&e), whole);
    let start = format!("#[x|]#{filler}ab");
    let mut e = editor(&start);
    for prompt in ["/", "?"] {
        let stopped = try_search(&mut e, prompt, "a*b*");
        assert_eq!(stopped, Err(EditorError::SearchStopped), "{prompt}");
        assert_eq!(state(&e), start, "{prompt}");
    }
    for repeat in ["n", "N"] {
        let stopped = try_keys(&mut e, repeat);
        assert_eq!(stopped, Err(EditorError::SearchStopped), "{repeat}");
    }
    search(&mut e, "/", "ab|");
    assert_eq!(state(&e), format!("x{filler}#[ab|]#"));
    search(&mut e, "/", r"\b");
    assert_eq!(message(&e), Some(r"no match for \b"));
}

#[test]
fn replace_in_the_selection() {
    let mut e = editor("#[a-a|]# a");
    line(&mut e, "s/a/b/");
    assert_eq!(state(&e), "#[b-b|]# a");
    assert_eq!(message(&e), Some("replaced 2"));
    keys(&mut e, "u");
    assert_eq!(e.focused_document().text().to_string(), "a-a a");
    let mut e = editor("#[a/b x|]#");
    line(&mut e, "s#a/b#c#");
    assert_eq!(state(&e), "#[c x|]#");
    let mut e = editor("#[a/b x|]#");
    line(&mut e, r"replace/a\/b/c\/d");
    assert_eq!(state(&e), "#[c/d x|]#");
    let mut e = editor("#[k1=v1 k2=v2|]#");
    line(&mut e, r"s /(\w+)=(?P<val>\w+)/${val}:$1$$/");
    assert_eq!(state(&e), "#[v1:k1$ v2:k2$|]#");
    let mut e = editor("#[ab|]# ab #(ab|)#");
    line(&mut e, "s/a/xy/");
    assert_eq!(state(&e), "#[xyb|]# ab #(xyb|)#");
    let mut e = editor("#[a|]#b#(a|)#b");
    line(&mut e, "s/a//");
    assert_eq!(state(&e), "#[b|]##(b|)#");
}

#[test]
fn replace_over_the_whole_file() {
    let mut e = editor("#[f|]#oo\nboo");
    keys(&mut e, "%");
    line(&mut e, "s/o/0/");
    assert_eq!(e.focused_document().text().to_string(), "f00\nb00");
    assert_eq!(message(&e), Some("replaced 4"));
    keys(&mut e, "u");
    assert_eq!(e.focused_document().text().to_string(), "foo\nboo");
}

#[test]
fn replace_errors() {
    let mut e = editor("#[ab|]#");
    assert_eq!(try_line(&mut e, "s/a"), Err(EditorError::ReplaceSyntax));
    assert_eq!(try_line(&mut e, "s/a/b/c"), Err(EditorError::ReplaceSyntax));
    assert!(matches!(
        try_line(&mut e, "s/(/x/"),
        Err(EditorError::InvalidPattern(_))
    ));
    assert_eq!(
        try_line(&mut e, "s"),
        Err(EditorError::MissingArgument {
            command: "s".to_owned(),
            what: "pattern"
        })
    );
    line(&mut e, "s/z/x/");
    assert_eq!(message(&e), Some("no match for z"));
    assert_eq!(state(&e), "#[ab|]#");
    assert_eq!(
        try_line(&mut e, "s//x/"),
        Err(EditorError::EmptyRegister('/'))
    );
    search(&mut e, "s", "b");
    keys(&mut e, "%");
    line(&mut e, "s//x/");
    assert_eq!(state(&e), "#[ax|]#");
}

#[test]
fn a_read_only_document_refuses_replace_and_change() {
    let mut e = editor("#[a|]#");
    let file = FileText {
        read_only: Some(ReadOnly::Binary),
        ..FileText::new(Rope::from_str("ab"))
    };
    e.open_file(PathBuf::from("/ro"), file, Place::Focused);
    keys(&mut e, "%");
    assert_eq!(
        try_line(&mut e, "s/a/b/"),
        Err(EditorError::ReadOnly(ReadOnly::Binary))
    );
    assert_eq!(
        try_keys(&mut e, "c"),
        Err(EditorError::ReadOnly(ReadOnly::Binary))
    );
    assert_eq!(e.mode(), Mode::Normal);
    search(&mut e, "s", "b");
    assert_eq!(state(&e), "a#[b|]#");
}

#[test]
fn the_search_register_pastes() {
    let mut e = editor("#[x|]# ab");
    search(&mut e, "/", "ab");
    keys(&mut e, "\" / p");
    assert_eq!(e.focused_document().text().to_string(), "x abab");
}

fn find_alls(editor: &mut Editor) -> Vec<(DocumentId, u64, u64, String)> {
    editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Search(SearchRequest::FindAll {
                document,
                version,
                generation,
                pattern,
                text,
            }) => {
                assert_eq!(
                    text,
                    *editor
                        .document(document)
                        .map_or_else(|err| panic!("{err}"), glyph_editor::Document::text)
                );
                Some((document, version, generation, pattern))
            }
            _ => None,
        })
        .collect()
}

fn hits(editor: &Editor) -> Option<(Vec<Range>, bool)> {
    editor
        .search_hits()
        .map(|hits| (hits.overlapping(0, usize::MAX).to_vec(), hits.provisional()))
}

const fn r(from: usize, to: usize) -> Range {
    Range::new(from, to)
}

#[test]
fn hits_are_asked_for_after_a_search_and_answered() {
    let mut e = editor("#[x|]# ab ab");
    assert_eq!(find_alls(&mut e), []);
    search(&mut e, "/", "ab");
    let doc = e.focused_view().document();
    let asked = find_alls(&mut e);
    let [(document, version, generation, pattern)] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!((*document, *version, pattern.as_str()), (doc, 0, "ab"));
    assert_eq!(find_alls(&mut e), []);
    assert_eq!(hits(&e), None);
    assert!(e.search_result(doc, 0, *generation, vec![r(2, 4), r(5, 7)], false));
    assert_eq!(hits(&e), Some((vec![r(2, 4), r(5, 7)], false)));
    assert!(!e.search_hits().is_some_and(glyph_editor::Hits::capped));
    keys(&mut e, "n");
    assert_eq!(find_alls(&mut e), []);
}

#[test]
fn a_new_pattern_asks_again_and_old_answers_are_dropped() {
    let mut e = editor("#[x|]# ab cd");
    search(&mut e, "/", "ab");
    let doc = e.focused_view().document();
    let first = find_alls(&mut e)[0].2;
    search(&mut e, "/", "cd");
    let asked = find_alls(&mut e);
    assert_eq!(asked.len(), 1);
    let second = asked[0].2;
    assert!(second > first);
    assert!(!e.search_result(doc, 0, first, vec![r(2, 4)], false));
    assert_eq!(hits(&e), None);
    assert!(!e.search_result(doc, 7, second, vec![r(5, 7)], false));
    assert!(e.search_result(doc, 0, second, vec![r(5, 7)], true));
    assert!(e.search_hits().is_some_and(glyph_editor::Hits::capped));
}

#[test]
fn edits_map_the_hits_until_the_new_answer() {
    let mut e = editor("#[x|]# ab ab ab");
    search(&mut e, "/", "ab");
    let doc = e.focused_view().document();
    let generation = find_alls(&mut e)[0].2;
    let all = vec![r(2, 4), r(5, 7), r(8, 10)];
    assert!(e.search_result(doc, 0, generation, all, false));
    keys(&mut e, "g g i");
    assert_eq!(e.insert_text("yy", Instant::now()), Ok(true));
    assert_eq!(hits(&e), Some((vec![r(4, 6), r(7, 9), r(10, 12)], true)));
    keys(&mut e, "esc");
    let asked = find_alls(&mut e);
    let [(_, version, newer, _)] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert!(!e.search_result(doc, 0, generation, vec![r(2, 4)], false));
    assert!(!e.search_result(doc, *version, generation, vec![r(2, 4)], false));
    assert!(e.search_result(
        doc,
        *version,
        *newer,
        vec![r(4, 6), r(7, 9), r(10, 12)],
        false
    ));
    assert_eq!(hits(&e), Some((vec![r(4, 6), r(7, 9), r(10, 12)], false)));
    e.set_mode(Mode::Insert);
    let view = e.focused();
    let selection = glyph_core::Selection::point(8);
    e.set_selection(view, selection)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(e.insert_text("z", Instant::now()), Ok(true));
    assert_eq!(hits(&e), Some((vec![r(4, 6), r(11, 13)], true)));
}

#[test]
fn edits_before_inside_and_after_hits_are_read_mapped() {
    let mut e = editor("#[x|]# ab ab ab");
    search(&mut e, "/", "ab");
    let doc = e.focused_view().document();
    let generation = find_alls(&mut e)[0].2;
    let all = vec![r(2, 4), r(5, 7), r(8, 10)];
    assert!(e.search_result(doc, 0, generation, all.clone(), false));
    e.set_mode(Mode::Insert);
    let view = e.focused();
    for (at, text) in [(0, "q"), (7, "z"), (12, "w")] {
        e.set_selection(view, glyph_core::Selection::point(at))
            .unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(e.insert_text(text, Instant::now()), Ok(true));
    }
    assert_eq!(hits(&e), Some((vec![r(3, 5), r(10, 12)], true)));
    let shown = e.search_hits().map(|hits| {
        (
            hits.ranges().to_vec(),
            hits.overlapping(4, 10).to_vec(),
            hits.overlapping(5, 10).to_vec(),
        )
    });
    assert_eq!(shown, Some((all, vec![r(3, 5)], vec![])));
    keys(&mut e, "esc u");
    let back = hits(&e).map(|(ranges, provisional)| (ranges.len(), provisional));
    assert_eq!(back, Some((2, true)));
    let asked = find_alls(&mut e);
    let Some((_, version, newer, _)) = asked.last() else {
        panic!("{asked:?}");
    };
    assert!(!e.search_result(doc, 0, generation, vec![r(2, 4)], false));
    assert!(e.search_result(doc, *version, *newer, vec![r(0, 2)], false));
    assert_eq!(hits(&e), Some((vec![r(0, 2)], false)));
    let fresh = e.search_hits().map(|hits| hits.ranges().to_vec());
    assert_eq!(fresh, Some(vec![r(0, 2)]));
}

#[test]
fn answers_for_a_closed_document_are_dropped() {
    let mut e = editor("#[x|]# ab");
    search(&mut e, "/", "ab");
    let doc = e.focused_view().document();
    let generation = find_alls(&mut e)[0].2;
    let other = e.open_document(Rope::from_str("ab"), None);
    e.show_document(other).unwrap_or_else(|err| panic!("{err}"));
    let asked = find_alls(&mut e);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, other);
    assert!(!e.search_result(doc, 0, generation, vec![r(2, 4)], false));
    assert!(e.document(doc).is_err());
}

#[test]
fn a_focus_change_asks_for_the_other_document() {
    let mut e = editor("#[x|]# ab");
    search(&mut e, "/", "ab");
    let first = e.focused();
    find_alls(&mut e);
    let other = e.open_document(Rope::from_str("ab ab"), None);
    let second = e.open_view(other).unwrap_or_else(|err| panic!("{err}"));
    let asked = find_alls(&mut e);
    assert_eq!(asked.iter().map(|a| a.0).collect::<Vec<_>>(), [other]);
    assert!(e.search_result(other, 0, asked[0].2, vec![r(0, 2), r(3, 5)], false));
    assert_eq!(hits(&e), Some((vec![r(0, 2), r(3, 5)], false)));
    e.focus(first).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(hits(&e), None);
    assert_eq!(find_alls(&mut e).len(), 1);
    e.focus(second).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(hits(&e).map(|(_, provisional)| provisional), Some(true));
}

#[test]
fn esc_in_normal_mode_clears_the_hits_until_the_next_search() {
    let mut e = editor("#[x|]# ab ab");
    search(&mut e, "/", "ab");
    let doc = e.focused_view().document();
    let generation = find_alls(&mut e)[0].2;
    assert!(e.search_result(doc, 0, generation, vec![r(2, 4), r(5, 7)], false));
    keys(&mut e, "v esc");
    assert!(hits(&e).is_some());
    keys(&mut e, "esc");
    assert_eq!(hits(&e), None);
    assert_eq!(find_alls(&mut e), []);
    assert!(!e.search_result(doc, 0, generation, vec![r(2, 4)], false));
    keys(&mut e, "n");
    assert_eq!(find_alls(&mut e).len(), 1);
}

#[test]
fn no_hits_without_whole_file_features() {
    let mut rope = Rope::from_str(&"ab\n".repeat(1 << 18));
    while rope.len_bytes() <= glyph_editor::WHOLE_FILE_LIMIT {
        rope.append(rope.clone());
    }
    let mut e = editor("#[x|]#");
    e.open_file(PathBuf::from("/big"), FileText::new(rope), Place::Focused);
    assert!(!e.focused_document().whole_file_features());
    keys(&mut e, "/");
    typing(&mut e, "ab");
    assert_eq!(e.focused_view().selection().primary(), Range::new(0, 1));
    keys(&mut e, "ret");
    assert_eq!(e.focused_view().selection().primary(), Range::new(3, 5));
    assert_eq!(find_alls(&mut e), []);
}

/// More than a `/` or `?` prompt scans on the UI thread.
const FAR: usize = (4 << 20) + (128 << 10);

fn filler() -> String {
    "......\n".repeat(FAR / 7 + 1)
}

/// The cursor on the first char of `head`, then `FAR` bytes of short
/// lines and `tail`.
fn far_editor(head: &str, tail: &str) -> Editor {
    let mut e = editor("#[x|]#");
    let text = format!("{head}\n{}{tail}", filler());
    let file = FileText::new(Rope::from_str(&text));
    e.open_file(PathBuf::from("/far"), file, Place::Focused);
    let view = e.focused();
    e.set_view_size(view, 10, 80)
        .unwrap_or_else(|err| panic!("{err}"));
    e
}

/// The prompt searches asked for, and what each finds.
fn prompt_jobs(e: &mut Editor) -> Vec<(u64, Option<Found>)> {
    e.take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Search(SearchRequest::FindPrompt {
                generation,
                pattern,
                text,
                from,
                backward,
                bound,
            }) => {
                let query = Query::new(&pattern).unwrap_or_else(|err| panic!("{err}"));
                let find = if backward { find_prev } else { find_next };
                let mut skips = Skips::unlimited();
                let searched = find(text.slice(..), &query, from, bound, &mut skips)
                    .unwrap_or_else(|err| panic!("{err}"));
                Some((generation, searched.found))
            }
            _ => None,
        })
        .collect()
}

fn prompt_job(e: &mut Editor) -> (u64, Option<Found>) {
    let jobs = prompt_jobs(e);
    let [job] = jobs.as_slice() else {
        panic!("{jobs:?}");
    };
    *job
}

/// `text` added before the focused document's, as when its file changed.
fn reload(e: &mut Editor, text: &str) {
    let doc = e.focused_view().document();
    let version = e.focused_document().version();
    let len = e.focused_document().text().len_chars();
    let changes = ChangeSet::from_edits(len, vec![Edit::insert(0, text)])
        .unwrap_or_else(|err| panic!("{err}"));
    let mut after = e.focused_document().text().clone();
    after.insert(0, text);
    let file = FileText::new(after);
    assert_eq!(e.reload(doc, version, &changes, &file), Ok(true));
}

/// The text of the primary range, and the view's top line.
fn shown(e: &Editor) -> (String, usize) {
    let view = e.focused_view();
    let range = view.selection().primary();
    let text = e.focused_document().text();
    (text.slice(range.from()..range.to()).to_string(), view.top())
}

#[test]
fn a_near_match_shows_at_once_and_asks_nothing() {
    let mut e = far_editor("start near", "far");
    keys(&mut e, "/");
    typing(&mut e, "near");
    assert_eq!(shown(&e), ("near".to_owned(), 0));
    assert_eq!(prompt_jobs(&mut e), []);
    assert_eq!(e.prompt_searches(), [] as [u64; 0]);
}

#[test]
fn a_far_match_shows_with_the_answer() {
    for (prompt, wrapped) in [("/", false), ("?", true)] {
        let mut e = far_editor("start near", &format!("far\n{}", filler()));
        if wrapped {
            keys(&mut e, "/");
            typing(&mut e, "near");
            keys(&mut e, "ret");
            e.take_requests();
        }
        let before = shown(&e);
        keys(&mut e, prompt);
        typing(&mut e, "fa");
        assert_eq!(shown(&e), before);
        let (generation, found) = prompt_job(&mut e);
        assert_eq!(found.map(|found| found.wrapped), Some(wrapped));
        assert_eq!(e.prompt_searches(), [generation]);
        assert_eq!(prompt_jobs(&mut e), [], "asked once");
        assert!(e.prompt_result(generation, found));
        assert_eq!(shown(&e).0, "fa");
        assert!(shown(&e).1 > 1000);
        assert_eq!(e.prompt_searches(), [] as [u64; 0]);
        assert!(!e.prompt_result(generation, found), "answered once");
        keys(&mut e, "esc");
        assert_eq!(shown(&e), before);
    }
}

#[test]
fn the_view_keeps_what_it_shows_until_the_answer_is_no_match() {
    let mut e = far_editor(&format!("start{} nearby", "\n".repeat(50)), "");
    keys(&mut e, "/");
    typing(&mut e, "near");
    let near = shown(&e);
    assert_eq!(near.0, "near");
    assert!(near.1 > 20, "{near:?}");
    typing(&mut e, "x");
    let (generation, found) = prompt_job(&mut e);
    assert_eq!(found, None);
    assert_eq!(shown(&e), near);
    assert!(e.prompt_result(generation, found));
    assert_eq!(shown(&e), ("s".to_owned(), 0));
}

#[test]
fn late_answers_of_prompts_are_dropped() {
    let mut e = far_editor("start near", "far");
    let before = shown(&e);
    keys(&mut e, "/");
    typing(&mut e, "f");
    let (older, found) = prompt_job(&mut e);
    typing(&mut e, "a");
    assert_eq!(e.prompt_searches(), [] as [u64; 0]);
    let (newer, _) = prompt_job(&mut e);
    assert_eq!(e.prompt_searches(), [newer]);
    assert!(!e.prompt_result(older, found));
    assert_eq!(shown(&e), before);
    keys(&mut e, "esc");
    assert_eq!(e.prompt_searches(), [] as [u64; 0]);
    assert!(!e.prompt_result(newer, found));
    keys(&mut e, "/");
    typing(&mut e, "fa");
    assert!(!e.prompt_result(newer, found), "an older prompt's");
    let (generation, found) = prompt_job(&mut e);
    reload(&mut e, "new ");
    assert!(!e.prompt_result(generation, found));
    assert_eq!(shown(&e), before);
}

#[test]
fn only_the_last_pattern_typed_ahead_is_asked_for() {
    let mut e = far_editor("start near", "far");
    keys(&mut e, "/");
    typing(&mut e, "far");
    assert_eq!(prompt_jobs(&mut e).len(), 1);
    typing(&mut e, "(");
    assert_eq!(prompt_jobs(&mut e), []);
    assert_eq!(e.prompt_searches(), [] as [u64; 0]);
}

fn assert_ret_selects_the_same_before_and_after_the_answer(prompt: &str) {
    // The group keeps the last pattern invalid until its last char, so typing
    // it searches the whole text once.
    for pattern in ["far", "fa?r", "none", r"((?s)near.*far)"] {
        let run = |answer: bool| {
            let mut e = far_editor("begin near", &format!("far\n......\nfar\n{}", filler()));
            keys(&mut e, prompt);
            typing(&mut e, pattern);
            if answer {
                let (generation, found) = prompt_job(&mut e);
                assert!(e.prompt_result(generation, found));
            }
            keys(&mut e, "ret");
            assert_eq!(e.prompt_searches(), [] as [u64; 0]);
            assert_eq!(prompt_jobs(&mut e), []);
            let view = e.focused_view();
            let place = (view.selection().clone(), view.top());
            keys(&mut e, "C-o");
            let back = e.focused_view().selection().clone();
            (place, message(&e).map(str::to_owned), back)
        };
        assert_eq!(run(false), run(true), "{prompt}{pattern}");
    }
}

#[test]
fn ret_selects_the_same_before_and_after_the_answer_forward() {
    assert_ret_selects_the_same_before_and_after_the_answer("/");
}

#[test]
fn ret_selects_the_same_before_and_after_the_answer_backward() {
    assert_ret_selects_the_same_before_and_after_the_answer("?");
}

#[test]
fn an_answer_is_not_used_for_another_text() {
    let mut e = far_editor("start near", "far");
    keys(&mut e, "/");
    typing(&mut e, "far");
    let (generation, found) = prompt_job(&mut e);
    assert!(e.prompt_result(generation, found));
    reload(&mut e, "new ");
    keys(&mut e, "ret");
    assert_eq!(shown(&e).0, "far");
}

#[test]
fn keys_after_a_far_search_act_on_its_match() {
    let mut e = far_editor("start near", "far end");
    keys(&mut e, "/ f a r ret d");
    let text = e.focused_document().text().to_string();
    assert!(text.starts_with("start near") && text.ends_with(".\n end"));
}

#[test]
fn a_far_match_joins_the_selection_in_select_mode() {
    let mut e = far_editor("start near", "far");
    keys(&mut e, "v /");
    typing(&mut e, "far");
    let (generation, found) = prompt_job(&mut e);
    assert!(e.prompt_result(generation, found));
    assert_eq!(e.focused_view().selection().len(), 2);
    keys(&mut e, "ret");
    assert_eq!(e.focused_view().selection().len(), 2);
}

#[test]
fn labels_show_with_the_far_match() {
    let mut e = far_editor("start", "far far\n");
    e.set_search_labels(true);
    keys(&mut e, "/");
    typing(&mut e, "far");
    assert_eq!(e.jump_marks(e.focused()), []);
    let (generation, found) = prompt_job(&mut e);
    assert!(e.prompt_result(generation, found));
    let marks = e.jump_marks(e.focused());
    let [mark] = marks.as_slice() else {
        panic!("{marks:?}");
    };
    assert!(mark.label.is_some());
}

#[test]
fn a_prompt_leaves_many_empty_matches_to_a_worker() {
    let mut e = editor("#[x|]#");
    let text = Rope::from_str(&format!("{}ab", "x".repeat(60_000)));
    e.open_file(PathBuf::from("/xs"), FileText::new(text), Place::Focused);
    keys(&mut e, "/");
    typing(&mut e, "a*b*");
    let (generation, found) = prompt_job(&mut e);
    assert!(e.prompt_result(generation, found));
    keys(&mut e, "ret");
    assert_eq!(shown(&e).0, "ab");
}

#[test]
fn an_edit_or_a_mode_change_ends_the_preview() {
    let mut e = editor("#[a|]#bc abc");
    keys(&mut e, "/");
    typing(&mut e, "b");
    reload(&mut e, "z");
    let before = state(&e);
    typing(&mut e, "c");
    assert_eq!(state(&e), before);

    let mut e = editor("#[a|]#bc abc");
    keys(&mut e, "/");
    typing(&mut e, "b");
    e.set_mode(Mode::Select);
    let before = state(&e);
    typing(&mut e, "c");
    assert_eq!(state(&e), before);
}

#[test]
fn the_last_range_left_is_primary_when_the_primary_goes() {
    let mut e = editor("#(ab|)# #(ac|)# #[cd|]#");
    search(&mut e, "K", "a");
    assert_eq!(state(&e), "#(ab|)# #[ac|]# cd");
}

#[test]
fn a_prompt_scans_up_to_4_mib_at_once() {
    let mut e = editor("#[x|]#");
    let text = format!("{}far", "......\n".repeat((4 << 20) / 7 - 1));
    e.open_file(
        PathBuf::from("/near"),
        FileText::new(Rope::from_str(&text)),
        Place::Focused,
    );
    keys(&mut e, "/");
    typing(&mut e, "far");
    assert_eq!(shown(&e).0, "far");
    assert_eq!(prompt_jobs(&mut e), []);
}

#[test]
fn selected_text_of_the_limit_is_searched_anywhere_in_the_text() {
    let mut e = editor("0123456789#[abc|]#");
    e.set_scan_limit(3);
    search(&mut e, "s", "b");
    assert_eq!(state(&e), "0123456789a#[b|]#c");
}

#[test]
fn replacing_keeps_the_direction_of_the_ranges() {
    let mut e = editor("#[|abc]# #(abc|)#");
    line(&mut e, "s/b/xx/");
    assert_eq!(state(&e), "#[|axxc]# #(axxc|)#");
}

/// Answers the search for all hits asked for last with `ranges`.
fn answer_hits(e: &mut Editor, ranges: Vec<Range>) {
    let (document, version, generation) = e
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Search(SearchRequest::FindAll {
                document,
                version,
                generation,
                ..
            }) => Some((document, version, generation)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("nothing asked"));
    assert!(e.search_result(document, version, generation, ranges, false));
}

fn hits_serial(e: &Editor) -> Option<u64> {
    e.search_hits().map(glyph_editor::Hits::serial)
}

#[test]
fn every_set_of_hits_has_a_serial_of_its_own() {
    let mut e = editor("#[a|]# b a");
    search(&mut e, "/", "a");
    answer_hits(&mut e, vec![Range::new(0, 1), Range::new(4, 5)]);
    let first = hits_serial(&e);
    search(&mut e, "/", "b");
    answer_hits(&mut e, vec![Range::new(2, 3)]);
    assert!(first.is_some());
    assert_ne!(hits_serial(&e), first);
}

#[test]
fn an_edit_of_another_document_leaves_the_hits() {
    let mut e = editor("#[a|]# b a");
    let view = e.focused();
    let other = e.open_document(Rope::from_str("other"), None);
    let beside = e.open_view(other).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(e.focus(view), Ok(()));
    search(&mut e, "/", "a");
    answer_hits(&mut e, vec![Range::new(0, 1), Range::new(4, 5)]);
    let before = hits_serial(&e);
    let changes =
        ChangeSet::from_edits(5, vec![Edit::insert(0, "an")]).unwrap_or_else(|err| panic!("{err}"));
    let tx = glyph_core::Transaction::new(changes);
    assert_eq!(e.apply(beside, &tx, Instant::now()), Ok(()));
    assert!(before.is_some());
    assert_eq!(hits_serial(&e), before);
}
