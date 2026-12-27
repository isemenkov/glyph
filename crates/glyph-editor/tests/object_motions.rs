use std::time::Instant;

use glyph_core::Rope;
use glyph_editor::{Editor, EditorError, Mode};

use crate::common::{file_editor, keys, run, state, try_keys};

const N: Mode = Mode::Normal;
const S: Mode = Mode::Select;

fn check_in(path: &str, mode: Mode, before: &str, typed: &str, after: &str) {
    let mut editor = file_editor(mode, before, path);
    keys(&mut editor, typed);
    assert_eq!(
        (state(&editor), editor.mode()),
        (after.to_owned(), mode),
        "{typed} on {before:?} in {path}"
    );
}

fn rust(before: &str, typed: &str, after: &str) {
    check_in("/a/main.rs", N, before, typed, after);
}

fn message(path: &str, before: &str, typed: &str) -> Option<String> {
    let mut editor = file_editor(N, before, path);
    keys(&mut editor, typed);
    assert_eq!(state(&editor), before, "{typed} changed the selection");
    editor.message().map(str::to_owned)
}

#[test]
fn next_function_is_selected() {
    let source = "#[/|]#/ x\nfn a() {}\nfn b() {}\nfn c() {}\n";
    rust(
        source,
        "] f",
        "// x\n#[fn a() {}|]#\nfn b() {}\nfn c() {}\n",
    );
    rust(
        source,
        "] f ] f",
        "// x\nfn a() {}\n#[fn b() {}|]#\nfn c() {}\n",
    );
    let third = "// x\nfn a() {}\nfn b() {}\n#[fn c() {}|]#\n";
    rust(source, "3 ] f", third);
    rust(source, "9 ] f", third);
    rust(source, "] F", third);
    check_in(
        "/a/main.py",
        N,
        "#[x|]# = 1\ndef a():\n    pass\n",
        "] f",
        "x = 1\n#[def a():\n    pass|]#\n",
    );
    check_in(
        "/a/main.ts",
        N,
        "#[x|]#;\nfunction a(): void {}\n",
        "] f",
        "x;\n#[function a(): void {}|]#\n",
    );
}

#[test]
fn previous_function_is_not_the_one_around() {
    let source = "fn a() {}\nfn b() {}\nfn c() { #[x|]#; }\n";
    rust(source, "[ f", "fn a() {}\n#[|fn b() {}]#\nfn c() { x; }\n");
    rust(
        source,
        "2 [ f",
        "#[|fn a() {}]#\nfn b() {}\nfn c() { x; }\n",
    );
    rust(source, "[ F", "#[|fn a() {}]#\nfn b() {}\nfn c() { x; }\n");
    rust(
        source,
        "[ f ] f",
        "fn a() {}\nfn b() {}\n#[fn c() { x; }|]#\n",
    );
}

#[test]
fn a_nested_function_comes_after_the_one_around_it() {
    rust(
        "#[f|]#n a() { let b = || 1; }\nfn c() {}\n",
        "] f",
        "fn a() { let b = #[|| 1|]#; }\nfn c() {}\n",
    );
    rust(
        "#[\n|]#fn a() { let b = || 1; }\nfn c() {}\n",
        "] f ] f",
        "\nfn a() { let b = #[|| 1|]#; }\nfn c() {}\n",
    );
}

#[test]
fn types_and_comments() {
    let source = "#[u|]#se x;\nstruct A;\n// a\n// b\nenum B {}\n// c\n";
    rust(
        source,
        "2 ] t",
        "use x;\nstruct A;\n// a\n// b\n#[enum B {}|]#\n// c\n",
    );
    rust(
        source,
        "] T [ t",
        "use x;\n#[|struct A;]#\n// a\n// b\nenum B {}\n// c\n",
    );
    rust(
        source,
        "] c",
        "use x;\nstruct A;\n#[// a\n// b|]#\nenum B {}\n// c\n",
    );
    rust(
        source,
        "] c ] c",
        "use x;\nstruct A;\n// a\n// b\nenum B {}\n#[// c|]#\n",
    );
    rust(
        source,
        "] C [ C",
        "use x;\nstruct A;\n#[|// a\n// b]#\nenum B {}\n// c\n",
    );
}

#[test]
fn arguments_step_both_ways() {
    let source = "fn f() { #[g|]#(a, bb, c); }\n";
    rust(source, "] a", "fn f() { g(#[a, |]#bb, c); }\n");
    rust(source, "] a ] a", "fn f() { g(a, #[bb, |]#c); }\n");
    rust(source, "] a ] a ] a", "fn f() { g(a, bb#[, c|]#); }\n");
    rust(source, "] a ] a ] a ] a", "fn f() { g(a, bb#[, c|]#); }\n");
    rust(source, "3 ] a [ a", "fn f() { g(a, #[|bb, ]#c); }\n");
    rust(source, "3 ] a 2 [ a", "fn f() { g(#[|a, ]#bb, c); }\n");
}

#[test]
fn a_script_uses_its_own_layer() {
    check_in(
        "/a/page.html",
        N,
        "<p>a</p>\n<script>\n#[x|]#;\nfunction a() {}\n</script>\n",
        "] f",
        "<p>a</p>\n<script>\nx;\n#[function a() {}|]#\n</script>\n",
    );
}

#[test]
fn select_mode_extends_over_what_it_passes() {
    let source = "#[x|]#!();\nfn a() {}\nfn b() {}\n";
    let mut editor = file_editor(S, source, "/a/main.rs");
    keys(&mut editor, "] f");
    assert_eq!(state(&editor), "#[x!();\nfn a() {}|]#\nfn b() {}\n");
    keys(&mut editor, "] f");
    assert_eq!(state(&editor), "#[x!();\nfn a() {}\nfn b() {}|]#\n");
    keys(&mut editor, "[ f");
    assert_eq!(state(&editor), "#[x!();\nfn a() {}|]#\nfn b() {}\n");
    check_in(
        "/a/main.rs",
        S,
        "fn a() {}\nfn b() {}\n#[y|]#!();\n",
        "2 [ f",
        "#[|fn a() {}\nfn b() {}\ny]#!();\n",
    );
    check_in(
        "/a/main.rs",
        S,
        "fn f() { g(a, bb, c#[)|]#; }\n",
        "[ a [ a ] a ] a",
        "fn f() { g(a, bb#[|, c)]#; }\n",
    );
}

#[test]
fn insert_mode_goes_to_the_start() {
    let mut editor = file_editor(Mode::Insert, "#[|x]#!();\nfn a() {}\n", "/a/main.rs");
    run(&mut editor, "goto_next_function", 1, Instant::now());
    let view = editor.focused_view().selection().primary();
    assert_eq!((view.from(), view.to()), (6, 6));
    assert_eq!(editor.mode(), Mode::Insert);
}

#[test]
fn every_range_goes_to_its_own_and_one_without_stays() {
    rust(
        "#[x|]#!();\nfn a() {}\n#(y|)#!();\nfn b() {}\n",
        "] f",
        "x!();\n#[fn a() {}|]#\ny!();\n#(fn b() {}|)#\n",
    );
    rust(
        "#[x|]#!();\nfn a() {}\n#(y|)#!();\n",
        "] f",
        "x!();\n#[fn a() {}|]#\n#(y|)#!();\n",
    );
}

#[test]
fn nothing_there_says_so() {
    let path = "/a/main.rs";
    let said = |typed| message(path, "#[x|]#!();\n", typed);
    assert_eq!(said("] f").as_deref(), Some("no next function"));
    assert_eq!(said("[ t").as_deref(), Some("no previous type"));
    assert_eq!(said("] A").as_deref(), Some("no arguments"));
    assert_eq!(said("[ C").as_deref(), Some("no comments"));
    let mut editor = file_editor(N, "#[a|]#b", "/a/notes.txt");
    assert_eq!(try_keys(&mut editor, "] f"), Err(EditorError::NoSyntax));
}

#[test]
fn only_first_and_last_join_the_jump_list() {
    let source = "#[x|]#!();\nfn a() {}\nfn b() {}\n";
    rust(source, "] F C-o", source);
    let first = "x!();\n#[fn a() {}|]#\nfn b() {}\n";
    rust(source, "] f C-o", first);
}

#[test]
fn the_last_motion_repeats() {
    rust(
        "#[x|]#!();\nfn a() {}\nfn b() {}\n",
        "] f A-.",
        "x!();\nfn a() {}\n#[fn b() {}|]#\n",
    );
}

const NESTED: &str =
    "fn f() {\n    if x {\n        #[y|]#();\n    } else {\n        z();\n    }\n}\nstruct S;\n";

#[test]
fn block_edges_of_the_innermost_block() {
    let plain = NESTED.replace("#[y|]#", "y");
    let start = plain.replacen("if", "#[i|]#f", 1);
    let end = plain.replacen("} else", "#[}|]# else", 1);
    rust(NESTED, "[ i", &start);
    rust(NESTED, "[ i [ i", &start);
    rust(NESTED, "] i", &end);
    rust(
        NESTED,
        "] i ] i",
        &plain.replacen("    }\n}", "    #[}|]#\n}", 1),
    );
    check_in(
        "/a/main.rs",
        S,
        NESTED,
        "] i",
        &plain.replacen("y();\n    }", "#[y();\n    }|]#", 1),
    );
}

#[test]
fn block_edges_need_a_block_but_no_tint() {
    assert_eq!(
        message("/a/main.rs", "fn f() {\n}\nstruct #[S|]#;\n", "] i").as_deref(),
        Some("no code block here")
    );
    let mut editor = file_editor(N, NESTED, "/a/main.rs");
    editor.set_code_blocks(false);
    keys(&mut editor, "[ i");
    assert_eq!(
        state(&editor),
        NESTED.replace("#[y|]#", "y").replacen("if", "#[i|]#f", 1)
    );
    check_in(
        "/a/notes.txt",
        N,
        "a\n  b\n  #[c|]#\nd\n",
        "[ i",
        "#[a|]#\n  b\n  c\nd\n",
    );
}

#[test]
fn a_block_edge_in_select_mode_takes_whole_graphemes() {
    check_in(
        "/a/notes.txt",
        S,
        " \u{200d}a\n    #[b|]#\n    c\n",
        "[ i",
        "#[| \u{200d}a\n    b]#\n    c\n",
    );
}

#[test]
fn before_the_first_parse_the_tree_is_not_ready() {
    let mut editor = Editor::with_builtin_commands();
    let doc = editor.open_document(
        Rope::from_str("fn f() {\n}\n"),
        Some(std::path::PathBuf::from("/a/main.rs")),
    );
    editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    for command in ["goto_next_function", "goto_last_type", "goto_block_end"] {
        assert_eq!(
            editor.run(command, glyph_editor::Invocation::new(Instant::now())),
            Err(EditorError::SyntaxNotReady),
            "{command}"
        );
    }
}

#[test]
fn an_object_starting_at_the_anchor_is_selected_to_its_end() {
    check_in(
        "/a/main.rs",
        S,
        "x;#[|\n]#fn a() {}\n",
        "] f",
        "x;#[\nfn a() {}|]#\n",
    );
}
