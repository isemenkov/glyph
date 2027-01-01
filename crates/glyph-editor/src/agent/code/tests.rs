use std::sync::LazyLock;

use super::*;

static LANGUAGES: LazyLock<Languages> = LazyLock::new(Languages::builtin);

fn paint(path: &str, lines: &[(Side, &str)]) -> Vec<Colored> {
    Painter::new(&LANGUAGES).paint(path, lines)
}

/// The names of the code in `colored` that begin with `family`, by chars.
fn of(colored: &Colored, family: &str) -> Vec<(usize, usize)> {
    let named = colored.iter().filter(|(_, name)| name.starts_with(family));
    named.map(|(chars, _)| (chars.start, chars.end)).collect()
}

#[test]
fn both_sides_are_read_apart() {
    let lines = [
        (Side::Both, "fn f() {"),
        (Side::Old, "/* gone"),
        (Side::New, "let a = 1;"),
        (Side::Old, "*/"),
        (Side::Both, "}"),
    ];
    let colors = paint("/w/x.rs", &lines);
    assert_eq!(of(&colors[0], "keyword"), [(0, 2)]);
    assert_eq!(of(&colors[1], "comment"), [(0, 7)]);
    assert_eq!(of(&colors[2], "keyword"), [(0, 3)]);
    assert_eq!(of(&colors[2], "comment"), []);
    assert_eq!(of(&colors[3], "comment"), [(0, 2)]);
}

#[test]
fn chars_are_counted_as_they_are_shown() {
    let colors = paint("/w/x.rs", &[(Side::New, "\tlet 世 = \"\u{1b}é\"; // 界")]);
    assert_eq!(of(&colors[0], "keyword"), [(2, 5)]);
    let shown = "\\tlet 世 = \"\\u{1b}é\"; // 界";
    let comment = shown.chars().position(|c| c == '/').unwrap_or_default();
    assert_eq!(
        of(&colors[0], "comment"),
        [(comment, shown.chars().count())]
    );
}

#[test]
fn a_piece_cut_anywhere_keeps_its_ranges_inside_its_lines() {
    let code = "let a = \"one\ntwo\"; /* three\nfour */ let b = 'c';\n}\n#[x";
    for (from, _) in code.char_indices() {
        let lines: Vec<(Side, &str)> = code[from..].split('\n').map(|l| (Side::New, l)).collect();
        for (colored, (_, text)) in paint("/w/x.rs", &lines).iter().zip(&lines) {
            let mut at = 0;
            for (chars, _) in colored {
                assert!(at <= chars.start && chars.start < chars.end, "{text:?}");
                at = chars.end;
            }
            assert!(at <= text.chars().count(), "{text:?}: {colored:?}");
        }
    }
}

#[test]
fn nothing_is_colored_without_a_language() {
    for path in ["/w/x.unknown", "/w/x", ""] {
        assert_eq!(paint(path, &[(Side::New, "let a = 1;")]), [Vec::new()]);
    }
    assert_eq!(paint("/w/x.rs", &[]), Vec::<Colored>::new());
}

#[test]
fn past_the_limit_nothing_more_is_colored() {
    let line = "x".repeat(HIGHLIGHT_LIMIT - 20);
    let long = format!("// {line}");
    let mut painter = Painter::new(&LANGUAGES);
    let mut colored = |text: &str| !painter.paint("/w/x.rs", &[(Side::New, text)])[0].is_empty();
    assert!(colored(&long));
    assert!(colored("let a"));
    assert!(!colored("let a = 1; // more"));
    assert!(!colored("let"));
}

#[test]
fn php_is_read_as_code_unless_it_starts_as_markup() {
    let colors = paint("/w/x.php", &[(Side::New, "return $a;")]);
    assert_eq!(of(&colors[0], "keyword"), [(0, 6)]);
    let lines = [(Side::New, "<?php"), (Side::New, "return $a;")];
    assert_eq!(of(&paint("/w/x.php", &lines)[1], "keyword"), [(0, 6)]);
}

#[test]
fn comments_and_markup_are_quiet() {
    for name in ["comment", "comment.doc", "markup.heading"] {
        assert!(is_quiet(name), "{name}");
    }
    for name in ["string", "keyword.comment", "commentary"] {
        assert!(!is_quiet(name), "{name}");
    }
}
