use std::sync::LazyLock;

use glyph_config::Languages;

use super::*;
use crate::git::diff::DiffMark;

/// The text the changes make one after the other.
fn text(changes: &[Change]) -> String {
    let mut out: Vec<char> = Vec::new();
    for change in changes {
        out.splice(change.at..change.at + change.removed, change.text.chars());
    }
    out.into_iter().collect()
}

fn command(command: &str) -> Action {
    Action::Command {
        command: command.to_owned(),
        note: None,
        background: false,
        unsandboxed: false,
        more: Vec::new(),
    }
}

fn edit(old: &str, new: &str) -> Action {
    Action::Edit {
        path: "/w/src/net.rs".to_owned(),
        old: old.to_owned(),
        new: new.to_owned(),
        all: false,
    }
}

static LANGUAGES: LazyLock<Languages> = LazyLock::new(Languages::builtin);

fn around() -> Around<'static> {
    Around {
        root: Path::new("/w"),
        languages: &LANGUAGES,
    }
}

fn question(action: &Action) -> String {
    asked(action, around(), None, None).text
}

#[test]
fn rows_stand_together_and_the_rest_apart() {
    let mut transcript = Transcript::default();
    let changes = [
        transcript.push(Key::Note, false, "> do it".to_owned()),
        transcript.push(Key::Call("a".to_owned()), true, "- read x".to_owned()),
        transcript.push(Key::Call("b".to_owned()), true, "- read y".to_owned()),
        transcript.push(Key::Text(1), false, "Done.".to_owned()),
    ];
    assert_eq!(text(&changes), "> do it\n\n- read x\n- read y\n\nDone.");
}

#[test]
fn an_item_in_the_middle_grows_and_changes_in_place() {
    let mut transcript = Transcript::default();
    let mut changes = vec![
        transcript.push(Key::Text(1), false, "häl".to_owned()),
        transcript.push(Key::Text(2), false, "after".to_owned()),
    ];
    changes.extend(transcript.extend(&Key::Text(1), "lo"));
    assert_eq!(text(&changes), "hällo\n\nafter");
    changes.extend(transcript.replace(&Key::Text(1), "hällo you"));
    assert_eq!(text(&changes), "hällo you\n\nafter");
    changes.extend(transcript.replace(&Key::Text(1), "bye"));
    assert_eq!(text(&changes), "bye\n\nafter");
    changes.extend(transcript.replace(&Key::Text(2), "end"));
    assert_eq!(text(&changes), "bye\n\nend");
    assert_eq!(transcript.replace(&Key::Text(2), "end"), None);
    assert_eq!(transcript.extend(&Key::Text(3), "x"), None);
    changes.push(transcript.clear());
    changes.push(transcript.push(Key::Note, false, "new".to_owned()));
    assert_eq!(text(&changes), "new");
}

#[test]
fn a_command_is_asked_about_whole_with_nothing_hidden() {
    let long = format!("echo {}", "x".repeat(5000));
    assert!(question(&command(&long)).contains(&long));
    let sly = "ls\u{1b}[8m; rm -rf ~\r\nls\u{202e}\u{200b}\u{a0}\tend";
    assert_eq!(
        question(&command(sly)),
        "**Claude asks to run a command**\n\n    \
         ls\\u{1b}[8m; rm -rf ~\\r\n    ls\\u{202e}\\u{200b}\\u{a0}\\tend"
    );
}

#[test]
fn a_question_names_all_a_yes_allows() {
    let action = Action::Command {
        command: "make".to_owned(),
        note: Some("Build\nit".to_owned()),
        background: true,
        unsandboxed: true,
        more: vec![("timeout".to_owned(), "600000".to_owned())],
    };
    assert_eq!(
        asked(&action, around(), Some("a\u{1b}rule"), Some("/etc")).text,
        "**Claude asks to run a command in the background outside its sandbox**\n\n    make\n\n\
         It says: Build\\nit\n\ntimeout:\n\n    600000\n\nWhy it asks: a\\u{1b}rule\n\nPath: /etc"
    );
    let other = Action::Other {
        name: "WebFetch".to_owned(),
        input: "{\"url\":\"https://example.org\"}".to_owned(),
    };
    assert_eq!(
        question(&other),
        "**Claude asks to use WebFetch**\n\n    {\"url\":\"https://example.org\"}"
    );
}

#[test]
fn a_change_shows_its_lines_and_where_it_goes() {
    assert_eq!(
        question(&edit("a\nb\nc", "a\nx\ny\nc")),
        "**Claude asks to change a file**\n\n    src/net.rs\n\n    \
         \u{20} a\n    - b\n    + x\n    + y\n    \u{20} c"
    );
    let all = Action::Edit {
        path: "/etc/hosts".to_owned(),
        old: "a".to_owned(),
        new: String::new(),
        all: true,
    };
    assert_eq!(
        question(&all),
        "**Claude asks to change every such place in a file**\n\n    /etc/hosts\n\n    - a"
    );
    let write = Action::Write {
        path: "/w/a.txt".to_owned(),
        text: "one\ntwo\r\n".to_owned(),
    };
    assert_eq!(
        question(&write),
        "**Claude asks to write a whole file**\n\n    a.txt\n\n    + one\n    + two\\r"
    );
}

#[test]
fn a_path_out_of_the_folder_is_not_shortened() {
    let root = Path::new("/w");
    assert_eq!(shown_path("/w/a/b", root), "a/b");
    assert_eq!(shown_path("/w/../etc/passwd", root), "/w/../etc/passwd");
    assert_eq!(shown_path("/work/a", root), "/work/a");
    assert_eq!(shown_path("/w", root), "/w");
}

#[test]
fn prose_keeps_its_signs_but_moves_nothing() {
    assert_eq!(
        prose("a\tb\r\n👩‍💻\u{1b}[2J\u{202e}"),
        "a\tb\n👩‍💻\\u{1b}[2J\\u{202e}"
    );
    assert_eq!(quoted("a\nb"), "> a\n> b");
}

#[test]
fn items_leave_and_change_places_with_their_breaks() {
    let call = |id: &str| Key::Call(id.to_owned());
    let mut transcript = Transcript::default();
    let mut changes = vec![
        transcript.push(call("a"), true, "- ä".to_owned()),
        transcript.push(Key::Question("q".to_owned()), false, "asks".to_owned()),
        transcript.push(call("b"), true, "- b".to_owned()),
        transcript.push(Key::Note, false, "end".to_owned()),
    ];
    assert_eq!(text(&changes), "- ä\n\nasks\n\n- b\n\nend");
    let question = Key::Question("q".to_owned());
    assert_eq!(transcript.place(&question), Some(5..9));
    changes.extend(transcript.turn(&question, call("c"), true, "- c".to_owned()));
    assert_eq!(text(&changes), "- ä\n- c\n- b\n\nend");
    assert_eq!(transcript.at(0), Some((&call("a"), 0..3)));
    assert_eq!(transcript.at(4), Some((&call("c"), 4..7)));
    changes.extend(transcript.remove(&call("a")));
    assert_eq!(text(&changes), "- c\n- b\n\nend");
    changes.extend(transcript.remove(&Key::Note));
    changes.extend(transcript.remove(&call("c")));
    assert_eq!(text(&changes), "- b");
    changes.extend(transcript.remove(&call("b")));
    assert_eq!((text(&changes).as_str(), transcript.chars()), ("", 0));
    assert_eq!(transcript.remove(&question), None);
}

#[test]
fn only_what_differs_is_changed() {
    let mut transcript = Transcript::default();
    let key = Key::Text(1);
    transcript.push(key.clone(), false, "- ä · running\n    x".to_owned());
    assert_eq!(
        transcript.replace(&key, "- ä · done\n    x"),
        Some(Change {
            at: 6,
            removed: 7,
            text: "done".to_owned(),
        })
    );
    assert_eq!(
        transcript.replace(&key, "- ä · done"),
        Some(Change {
            at: 10,
            removed: 6,
            text: String::new(),
        })
    );
    let doubled = transcript.replace(&key, "- ä · done · done");
    assert_eq!(
        doubled.map(|change| change.text),
        Some(" · done".to_owned())
    );
}

fn row(action: &Action) -> String {
    label(action, Path::new("/w"), true)
}

fn noted(note: &str) -> Action {
    Action::Command {
        command: "make".to_owned(),
        note: Some(note.to_owned()),
        background: false,
        unsandboxed: false,
        more: Vec::new(),
    }
}

#[test]
fn a_command_is_named_by_its_purpose() {
    assert_eq!(row(&noted("Build it")), "Build it");
    assert_eq!(row(&noted(" Build\n\n  it\u{1b}")), "Build it\\u{1b}");
    assert_eq!(row(&noted(" \n")), "run `make`");
    assert_eq!(row(&noted(&"x".repeat(500))).chars().count(), ROW_CHARS + 1);
    assert_eq!(row(&command("make\nmake test")), "run `make…`");
    assert_eq!(row(&command("echo `date`")), "run echo `date`");
}

#[test]
fn a_file_is_named_with_what_changes() {
    assert_eq!(row(&edit("a\nb", "a\nc\nd")), "edit `src/net.rs` +2 -1");
    let read = |path: &str| Action::Read {
        path: path.to_owned(),
    };
    assert_eq!(row(&read("/w/a")), "read `a`");
    assert_eq!(row(&read("/w/a\n- b")), "read `a\\n- b`");
    assert_eq!(label(&read("/w/a"), Path::new("/w"), false), "read a");
}

#[test]
fn other_tools_are_told_in_words() {
    for (name, input, said) in [
        ("Grep", r#"{"pattern":"a b"}"#, "search for `a b`"),
        ("Glob", r#"{"pattern":"*.rs"}"#, "look for files `*.rs`"),
        (
            "WebFetch",
            r#"{"url":"https://x.org"}"#,
            "read `https://x.org`",
        ),
        ("WebSearch", r#"{"query":"x"}"#, "search the web for `x`"),
        (
            "Agent",
            r#"{"description":"Find\nit"}"#,
            "helper agent: Find…",
        ),
        ("ToolSearch", r#"{"query":"select:X"}"#, "look up its tools"),
        ("Grep", r#"{"pattern":[]}"#, "use Grep"),
        ("mcp__a\nb", r#"{"x":1}"#, "use mcp__a\\nb"),
    ] {
        let action = Action::Other {
            name: name.to_owned(),
            input: input.to_owned(),
        };
        assert_eq!(row(&action), said);
    }
}

#[test]
fn what_a_call_was_given_is_shown_whole() {
    let action = Action::Command {
        command: "make\nmake\u{202e} test".to_owned(),
        note: Some("Build\nit".to_owned()),
        background: true,
        unsandboxed: true,
        more: vec![("timeout".to_owned(), "600".to_owned())],
    };
    assert_eq!(
        given(&action, around(), Some("a rule"), Some("/etc"), None).text,
        "Command:\n  make\n  make\\u{202e} test\nIt says: Build\\nit\n\
         It asks to: run a command in the background outside its sandbox\n\
         timeout:\n  600\nWhy it asked: a rule\nPath: /etc"
    );
    assert_eq!(
        given(&edit("a\nb", "a\nc"), around(), None, None, None).text,
        "File: src/net.rs\nChange:\n    a\n  - b\n  + c"
    );
    let write = Action::Write {
        path: "/w/a".to_owned(),
        text: "x\n".to_owned(),
    };
    assert_eq!(
        given(&write, around(), None, None, None).text,
        "File: a\nText:\n  + x"
    );
    let other = Action::Other {
        name: "X".to_owned(),
        input: "{}".to_owned(),
    };
    assert_eq!(
        given(&other, around(), None, None, None).text,
        "Tool: X\nInput:\n  {}"
    );
}

#[test]
fn an_output_loses_its_colors_and_hides_nothing() {
    assert_eq!(
        output("\u{1b}[1;32mok\u{1b}[0m\ta\u{1b}[2Jb\rc\u{200b}\u{1b}[31"),
        "ok\ta\\u{1b}[2Jb\\rc\\u{200b}\\u{1b}[31"
    );
    assert_eq!(output("a\r\n\n"), "a");
    assert_eq!(output("\n"), "");
}

#[test]
fn a_long_output_keeps_its_start_and_its_end() {
    let lines = |range: Range<usize>| {
        let lines: Vec<String> = range.map(|n| n.to_string()).collect();
        lines.join("\n")
    };
    assert_eq!(output(&lines(0..500)), lines(0..500));
    let cut = |more: &str, from| format!("{}\n… {more} left out …\n{}", lines(0..100), lines(from));
    assert_eq!(output(&lines(0..501)), cut("1 line", 101..501));
    assert_eq!(output(&lines(0..900)), cut("400 lines", 500..900));

    let wide = output(&format!("a{}z", "ä".repeat(1 << 20)));
    assert!(wide.len() < (256 << 10) + 100, "{}", wide.len());
    assert!(wide.starts_with("aä") && wide.ends_with("äz"));
    assert!(wide.contains(" KiB left out …"));
    let named = output(&"\u{1}".repeat(100_000));
    assert!(named.len() < (256 << 10) + 100, "{}", named.len());
}

#[test]
fn the_end_of_an_output_is_its_last_lines() {
    assert_eq!(tail(" \n", 2, 9), None);
    assert_eq!(tail("a\nb\n", 2, 9).as_deref(), Some("a\nb"));
    assert_eq!(
        tail("a\nb\n\u{1b}[1mc", 2, 9).as_deref(),
        Some("… 1 line before …\nb\nc")
    );
    assert_eq!(
        tail("a\nb\nc\nlong", 1, 3).as_deref(),
        Some("… 3 lines before …\nlon…")
    );
}

#[test]
fn what_ran_is_shown_from_its_start() {
    let noted = |text: &str| Action::Command {
        command: text.to_owned(),
        note: Some("Do it".to_owned()),
        background: false,
        unsandboxed: false,
        more: Vec::new(),
    };
    for (action, shown) in [
        (noted("make\n"), Some("$ make")),
        (noted("a\nb\n\tc"), Some("$ a\n  b\n  \\tc")),
        (noted("a\nb\nc\nd"), Some("$ a\n  b\n  c\n… 1 more line")),
        (
            noted("a\nb\nc\nd\ne"),
            Some("$ a\n  b\n  c\n… 2 more lines"),
        ),
        (command("make"), None),
        (command("make\ntest"), Some("$ make\n  test")),
        (edit("a", "b"), None),
    ] {
        assert_eq!(ran(&action).as_deref(), shown, "{action:?}");
    }
    let most = "x".repeat(400);
    assert_eq!(ran(&noted(&most)), Some(format!("$ {most}")));
    assert_eq!(ran(&noted(&format!("{most}x"))), Some(format!("$ {most}…")));
}

#[test]
fn marks_stay_on_their_lines() {
    let mut transcript = Transcript::default();
    let key = Key::Call("a".to_owned());
    let mut changes = vec![
        transcript.push(Key::Text(1), false, "said".to_owned()),
        transcript.push(Key::Call("b".to_owned()), true, "- b".to_owned()),
        transcript.push(key.clone(), true, "- a\n+x\n-y".to_owned()),
    ];
    let (new, old) = (
        AgentLook::Changed(DiffMark::New),
        AgentLook::Changed(DiffMark::Old),
    );
    let marks = Marks {
        looks: vec![(1..2, new), (2..3, old)],
        tones: vec![(0, 2..3, AgentTone::Done)],
        ..Marks::default()
    };
    transcript.mark(&key, marks);
    let found = |transcript: &Transcript, changes: &[Change], lines: Range<usize>| {
        let text = Rope::from_str(&text(changes));
        let looks = transcript.looks_in(&text, &lines, |_| false);
        looks
            .into_iter()
            .map(|line| (line.line, line.look, line.tones))
            .collect::<Vec<_>>()
    };
    let done = || vec![(2..3, AgentTone::Done)];
    let all = |first: usize| {
        vec![
            (first, AgentLook::Call, Vec::new()),
            (first + 1, AgentLook::Call, done()),
            (first + 2, new, Vec::new()),
            (first + 3, old, Vec::new()),
        ]
    };
    assert_eq!(found(&transcript, &changes, 0..9), all(2));
    assert_eq!(found(&transcript, &changes, 4..5), all(2)[2..3]);
    assert_eq!(found(&transcript, &changes, 5..6), all(2)[3..]);
    assert_eq!(found(&transcript, &changes, 0..2), []);
    assert_eq!(found(&transcript, &changes, 9..12), []);
    changes.extend(transcript.extend(&Key::Text(1), " more\nand more"));
    changes.push(transcript.push(Key::Text(2), false, "after".to_owned()));
    assert_eq!(found(&transcript, &changes, 0..99), all(3));
    changes.extend(transcript.remove(&key));
    assert_eq!(found(&transcript, &changes, 0..99), all(3)[..1]);
}
