use glyph_agent::Piece;

use std::sync::LazyLock;

use glyph_config::Languages;

use super::*;
use crate::git::diff::DiffMark;

static LANGUAGES: LazyLock<Languages> = LazyLock::new(Languages::builtin);

fn around() -> Around<'static> {
    Around {
        root: Path::new("/w"),
        languages: &LANGUAGES,
    }
}

fn piece(old: usize, new: usize, lines: &[&str]) -> Piece {
    let line = |line: &&str| match line.split_at(1) {
        ("+", text) => ChangedLine::Added(text.to_owned()),
        ("-", text) => ChangedLine::Removed(text.to_owned()),
        ("\\", _) => ChangedLine::NoBreak,
        (_, text) => ChangedLine::Same(text.to_owned()),
    };
    Piece {
        old,
        new,
        lines: lines.iter().map(line).collect(),
    }
}

fn file(path: &str, fate: Fate, pieces: Vec<Piece>) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        fate,
        pieces,
    }
}

fn added(path: &str, count: usize) -> ChangedFile {
    file(path, Fate::Changed, vec![piece(0, 1, &vec!["+x"; count])])
}

fn changes(files: Vec<ChangedFile>) -> Changes {
    Changes {
        files,
        more: 0,
        shown: true,
    }
}

fn shown(changes: &Changes) -> String {
    short(changes, around(), false).text
}

/// The lines marked, by their text.
fn marked(shown: &Marked) -> Vec<(&str, DiffMark)> {
    let lines: Vec<&str> = shown.text.lines().collect();
    assert_eq!(shown.lines, lines.len(), "{}", shown.text);
    let looks = shown.marks.looks.iter();
    looks
        .map(|(at, look)| match look {
            AgentLook::Changed(mark) if at.len() == 1 => (lines[at.start], *mark),
            look => panic!("{at:?}: {look:?}"),
        })
        .collect()
}

#[test]
fn lines_have_the_number_after_the_change_or_before_it_when_gone() {
    let pieces = vec![
        piece(8, 8, &[" a", "-b", "-c", "+d", " e"]),
        piece(99_998, 99_997, &["-f", "+g", "+", " "]),
    ];
    let changes = changes(vec![file("/w/src/x", Fate::Changed, pieces)]);
    let few = short(&changes, around(), false);
    assert_eq!(
        few.text,
        "src/x +3 -3\n\
        \x20     8  a\n\
        \x20     9 -b\n\
        \x20    10 -c\n\
        \x20     9 +d\n\
        \x20    10  e\n\
        \x20     ⋯\n\
        \x20 99998 -f\n\
        \x20 99997 +g\n\
        \x20 99998 +\n\
        \x20 99999"
    );
    assert_eq!(
        marked(&few),
        [
            ("      9 -b", DiffMark::Old),
            ("     10 -c", DiffMark::Old),
            ("      9 +d", DiffMark::New),
            ("  99998 -f", DiffMark::Old),
            ("  99997 +g", DiffMark::New),
            ("  99998 +", DiffMark::New),
        ]
    );
    assert_eq!(whole(&changes, around(), false), few);
    let named = short(&changes, around(), true);
    assert!(
        named.text.starts_with("    8  a\n    9 -b\n"),
        "{}",
        named.text
    );
    assert_eq!(marked(&named)[0], ("    9 -b", DiffMark::Old));
}

#[test]
fn a_text_is_drawn_char_by_char() {
    let pieces = vec![piece(1, 1, &["-a\r", "+\tb\u{1b}[31m", "\\", "+c\nd"])];
    let changes = changes(vec![file("/o/a\nb", Fate::Changed, pieces)]);
    assert_eq!(
        shown(&changes),
        "/o/a\\nb +2 -1\n  1 -a\\r\n  1 +\\tb\\u{1b}[31m\n    (no line break at the end)\n  2 +c\\nd"
    );
}

#[test]
fn a_long_diff_is_cut_and_shown_whole_when_asked() {
    let of = |count| changes(vec![added("/w/x", count)]);
    assert!(shown(&of(24)).ends_with("\n  24 +x"), "{}", shown(&of(24)));
    assert!(shown(&of(25)).ends_with("\n  24 +x\n  … 1 more line, ret shows all"));
    assert!(shown(&of(63)).ends_with("\n  24 +x\n  … 39 more lines, ret shows all"));
    let all = whole(&of(63), around(), false);
    assert!(all.text.ends_with("\n  63 +x"), "{}", all.text);
    assert_eq!(all.marks.looks.len(), 63);
}

#[test]
fn a_cut_leaves_no_gap_behind() {
    let pieces = vec![piece(0, 1, &["+x"; 24]), piece(40, 64, &["+y"])];
    let changes = changes(vec![file("/w/x", Fate::Changed, pieces)]);
    assert!(
        shown(&changes).ends_with("\n  24 +x\n  … 1 more line, ret shows all"),
        "{}",
        shown(&changes)
    );
}

#[test]
fn a_last_line_without_a_break_says_so_at_the_limit_too() {
    let mut lines = vec!["+x"; 24];
    lines.push("\\");
    let changes = changes(vec![file("/w/x", Fate::Changed, vec![piece(0, 1, &lines)])]);
    assert!(
        shown(&changes).ends_with("\n  24 +x\n     (no line break at the end)"),
        "{}",
        shown(&changes)
    );
}

#[test]
fn a_long_line_is_cut_until_all_is_shown() {
    let of = |count: usize| {
        let line = format!("+{}", "é".repeat(count));
        changes(vec![file(
            "/w/x",
            Fate::Changed,
            vec![piece(1, 1, &[&line])],
        )])
    };
    let most = "é".repeat(400);
    assert!(shown(&of(400)).ends_with(&format!("1 +{most}")));
    assert!(shown(&of(401)).ends_with(&format!("1 +{most}…")));
    let all = whole(&of(401), around(), false).text;
    assert!(all.ends_with(&format!("1 +{most}é")));
}

#[test]
fn files_without_room_are_named() {
    let mut files = vec![added("/w/a", 20), added("/w/b", 5)];
    files.extend((0..5).map(|n| added(&format!("/w/{n}"), 2)));
    let mut changes = changes(files);
    let text = shown(&changes);
    let (_, rest) = text.split_once("\nb +5 -0\n").unwrap_or_default();
    assert_eq!(
        rest,
        "  1 +x\n  2 +x\n  3 +x\n  4 +x\n  … 1 more line, ret shows all\n\
         0 +2 -0\n1 +2 -0\n2 +2 -0\n3 +2 -0\n4 +2 -0"
    );
    changes.files.push(added("/w/5", 1));
    assert!(shown(&changes).ends_with("\n4 +2 -0\n… 1 more file"));
    changes.more = 2;
    assert!(shown(&changes).ends_with("\n4 +2 -0\n… 3 more files"));
    let all = whole(&changes, around(), false).text;
    assert!(all.ends_with("\n5 +1 -0\n  1 +x\n… 2 more files"), "{all}");
}

#[test]
fn a_new_file_shows_its_start() {
    let of = |count, fate| {
        changes(vec![file(
            "/w/x",
            fate,
            vec![piece(0, 1, &vec!["+x"; count])],
        )])
    };
    let lines = |changes: &Changes, named| short(changes, around(), named).lines;
    assert_eq!(lines(&of(10, Fate::Created), true), 10);
    let text = short(&of(12, Fate::Created), around(), true).text;
    assert!(
        text.ends_with("\n10 +x\n… 2 more lines, ret shows all"),
        "{text}"
    );
    assert_eq!(lines(&of(12, Fate::Changed), true), 12);
    assert_eq!(lines(&of(12, Fate::Created), false), 13);
    assert_eq!(whole(&of(12, Fate::Created), around(), true).lines, 12);
}

#[test]
fn files_say_what_became_of_them() {
    let changes = changes(vec![
        file("/w/new", Fate::Created, vec![piece(0, 1, &["+x"])]),
        file("/w/old", Fate::Deleted, vec![piece(1, 0, &["-x"])]),
        file("/w/empty", Fate::Created, Vec::new()),
        file("/w/image", Fate::Changed, Vec::new()),
    ]);
    assert_eq!(
        shown(&changes),
        "new +1 -0 · created\n  1 +x\nold +0 -1 · deleted\n  1 -x\nempty · created\nimage"
    );
    assert_eq!(summary(&changes), "4 files +1 -1");
}

#[test]
fn the_row_says_how_much_changed() {
    let mut one = changes(vec![added("/w/a", 3)]);
    assert_eq!(summary(&one), "+3 -0");
    one.more = 6;
    assert_eq!(summary(&one), "7 files");
    let two = changes(vec![added("/w/a", 3), added("/w/b", 1)]);
    assert_eq!(summary(&two), "2 files +4 -0");
    assert_eq!(counts(&two), (4, 0));
    let empty = changes(vec![file("/w/a", Fate::Created, Vec::new())]);
    assert_eq!(summary(&empty), "1 file");
    assert_eq!(weight(&two), 4);
}

#[test]
fn lines_held_back_leave_the_names() {
    let mut held = changes(vec![
        file("/w/a", Fate::Changed, Vec::new()),
        file("/w/b", Fate::Deleted, Vec::new()),
    ]);
    held.shown = false;
    assert_eq!(shown(&held), "a\nb · deleted");
    assert_eq!(summary(&held), "2 files");
    assert_eq!(
        whole(&held, around(), false).text,
        "a\nb · deleted\nThe agent does not let the lines be shown."
    );
}
