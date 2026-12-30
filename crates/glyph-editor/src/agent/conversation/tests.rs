use super::*;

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

fn question(action: &Action) -> String {
    asked(action, Path::new("/w"), None, None)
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
        asked(&action, Path::new("/w"), Some("a\u{1b}rule"), Some("/etc")),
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
fn a_call_is_one_row() {
    let row = |action: &Action| call_row(action, Path::new("/w"), false);
    assert_eq!(row(&edit("a\nb", "a\nc\nd")), "- edit `src/net.rs` +2 -1");
    assert_eq!(row(&command("make\nmake test")), "- run `make…`");
    assert_eq!(row(&command("echo `date`")), "- run echo `date`");
    let long = row(&command(&"x".repeat(500)));
    assert_eq!(long.chars().count(), "- run ``".len() + ROW_CHARS + 1);
    let read = Action::Read {
        path: "/w/a".to_owned(),
    };
    assert_eq!(call_row(&read, Path::new("/w"), true), "  - read `a`");
    assert_eq!(failed("no such file\nat all"), " (failed: no such file…)");
    assert_eq!(failed("  "), " (failed)");
}

#[test]
fn prose_keeps_its_signs_but_moves_nothing() {
    assert_eq!(
        prose("a\tb\r\n👩‍💻\u{1b}[2J\u{202e}"),
        "a\tb\n👩‍💻\\u{1b}[2J\\u{202e}"
    );
    assert_eq!(quoted("a\nb"), "> a\n> b");
}
