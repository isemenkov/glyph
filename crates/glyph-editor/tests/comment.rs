use std::path::PathBuf;
use std::time::Instant;

use crate::common::{EditorBuilder, file_editor, keys, run, state, try_keys};
use glyph_core::Rope;
use glyph_editor::{Editor, EditorError, FileText, Invocation, Mode, Place, ReadOnly};

const N: Mode = Mode::Normal;

fn check(path: &str, before: &str, after: &str) {
    let mut editor = file_editor(N, before, path);
    keys(&mut editor, "space c");
    assert_eq!(state(&editor), after, "space c on {before:?} in {path}");
    assert_eq!(editor.mode(), N);
}

fn round_trip(path: &str, before: &str, after: &str) {
    check(path, before, after);
    check(path, after, before);
}

#[test]
fn line_comments_toggle_in_rust_python_and_lua() {
    round_trip("/a/main.rs", "#[let a = 1;|]#\n", "// #[let a = 1;|]#\n");
    round_trip("/a/main.py", "x = 1\n#[y|]# = 2\n", "x = 1\n# #[y|]# = 2\n");
    round_trip("/a/init.lua", "#[local a = 1|]#\n", "-- #[local a = 1|]#\n");
}

#[test]
fn a_block_keeps_its_alignment() {
    round_trip(
        "/a/main.rs",
        "fn f() {\n#[    if a {\n        b();\n\n    }\n|]#}\n",
        "fn f() {\n#[    // if a {\n    //     b();\n\n    // }\n|]#}\n",
    );
}

#[test]
fn a_mixed_set_is_commented() {
    check(
        "/a/main.rs",
        "#[// a();\nb();|]#\n",
        "#[// // a();\n// b();|]#\n",
    );
    check(
        "/a/main.rs",
        "// #[a|]#();\n#(b|)#();\n",
        "// // #[a|]#();\n// #(b|)#();\n",
    );
}

#[test]
fn php_hash_comments_are_uncommented() {
    check("/a/index.php", "<?php\n# #[a|]#();\n", "<?php\n#[a|]#();\n");
}

#[test]
fn two_cursors_on_one_line_change_it_once() {
    round_trip("/a/main.rs", "#[a|]#(#(b|)#);\n", "// #[a|]#(#(b|)#);\n");
}

#[test]
fn several_selections_are_one_undo_step() {
    let mut editor = file_editor(N, "#[a|]#();\nb();\n#(c|)#();\n", "/a/main.rs");
    keys(&mut editor, "space c");
    assert_eq!(state(&editor), "// #[a|]#();\nb();\n// #(c|)#();\n");
    keys(&mut editor, "u");
    assert_eq!(state(&editor), "#[a|]#();\nb();\n#(c|)#();\n");
}

#[test]
fn a_selection_keeps_covering_its_text() {
    check("/a/main.rs", "f(#[a, b|]#);\n", "// f(#[a, b|]#);\n");
    check("/a/main.rs", "#[a();\n|]#b();\n", "#[// a();\n|]#b();\n");
    check("/a/style.css", "#[a {}|]#\n", "/* #[a {}|]# */\n");
}

#[test]
fn css_and_html_get_one_block_comment() {
    round_trip(
        "/a/style.css",
        "#[a {\n  color: red;\n}|]#\n",
        "#[/* a {\n  color: red;\n}|]# */\n",
    );
    round_trip(
        "/a/index.html",
        "<ul>\n  #[<li>a</li>\n  <li>b</li>|]#\n</ul>\n",
        "<ul>\n  <!-- #[<li>a</li>\n  <li>b</li>|]# -->\n</ul>\n",
    );
}

#[test]
fn injected_languages_use_their_own_markers() {
    round_trip(
        "/a/index.html",
        "<script>\n  #[let a = 1;|]#\n</script>\n",
        "<script>\n  // #[let a = 1;|]#\n</script>\n",
    );
    round_trip(
        "/a/notes.md",
        "# A\n\n```rust\n#[let a = 1;|]#\n```\n",
        "# A\n\n```rust\n// #[let a = 1;|]#\n```\n",
    );
    round_trip(
        "/a/notes.md",
        "#[Some text.|]#\n",
        "<!-- #[Some text.|]# -->\n",
    );
}

#[test]
fn before_the_first_parse_the_document_language_is_used() {
    let mut editor = EditorBuilder::new()
        .default_keymap()
        .path("/a/main.rs")
        .marked(N, "#[a|]#();\n")
        .build();
    editor.set_primary_selection(false);
    keys(&mut editor, "space c");
    assert_eq!(state(&editor), "// #[a|]#();\n");
}

#[test]
fn blank_lines_alone_change_nothing() {
    check("/a/main.rs", "a\n#[\n  \n|]#b\n", "a\n#[\n  \n|]#b\n");
}

#[test]
fn plain_text_has_no_comment_marker() {
    let mut editor = file_editor(N, "#[a|]#\n", "/a/notes.txt");
    let err = try_keys(&mut editor, "space c");
    assert_eq!(err, Err(EditorError::NoCommentMarker));
    assert_eq!(state(&editor), "#[a|]#\n");
}

#[test]
fn read_only_documents_refuse_it() {
    let mut editor = Editor::with_builtin_commands();
    let file = FileText {
        read_only: Some(ReadOnly::Binary),
        ..FileText::new(Rope::from_str("a\n"))
    };
    editor.open_file(PathBuf::from("/a/b.rs"), file, Place::Focused);
    let out = editor.run("toggle_comments", Invocation::new(Instant::now()));
    assert!(matches!(out, Err(EditorError::ReadOnly(_))));
}

#[test]
fn a_gap_where_a_block_comment_opens_stays_on_its_text() {
    let mut editor = file_editor(Mode::Insert, "#[|]#a {}\n", "/a/style.css");
    run(&mut editor, "toggle_comments", 1, Instant::now());
    assert_eq!(state(&editor), "/* #[|]#a {} */\n");
}

#[test]
fn a_line_right_after_an_injected_language_uses_the_outer_marker() {
    check(
        "/a/index.html",
        "<script>\nlet a = 1;\n#[</script>|]#\n",
        "<script>\nlet a = 1;\n<!-- #[</script>|]# -->\n",
    );
}
