use glyph_agent::{
    ChangedFile, ChangedLine, Changes, Fate, History, Past, Piece, Reader, TakenBack,
};
use glyph_editor::{AgentLook, DiffMark, Resumed};

use super::progress::{asked, bash, call, helper_call, result};
use super::*;

const SHELL: &str = include_str!("../../../glyph-agent/tests/fixtures/shell-changes.out.jsonl");
const FAILED: &str =
    include_str!("../../../glyph-agent/tests/fixtures/shell-changes-failed.out.jsonl");

fn added(text: &str) -> ChangedLine {
    ChangedLine::Added(text.to_owned())
}

fn file(path: &str, lines: Vec<ChangedLine>) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        fate: Fate::Changed,
        pieces: vec![Piece {
            old: 7,
            new: 7,
            lines,
        }],
    }
}

/// `/w/x` with a line gone and one added.
fn one() -> Changes {
    of(vec![file(
        "/w/x",
        vec![ChangedLine::Removed("old".to_owned()), added("new")],
    )])
}

fn of(files: Vec<ChangedFile>) -> Changes {
    Changes {
        files,
        more: 0,
        shown: true,
    }
}

fn changed(call: &str, text: &str, changes: Changes) -> Event {
    Event::ToolResult(ToolResult {
        call: call.to_owned(),
        text: text.to_owned(),
        failed: false,
        changes: Some(changes),
        parent: None,
    })
}

fn edit(path: &str) -> Action {
    Action::Edit {
        path: path.to_owned(),
        old: "old".to_owned(),
        new: "new".to_owned(),
        all: true,
    }
}

impl Talk {
    /// The colored lines of the conversation.
    fn colored(&self) -> Vec<(String, DiffMark)> {
        let said = self.said();
        let lines: Vec<&str> = said.split('\n').collect();
        let view = self.view("Claude");
        let looks = self.editor.agent_looks(view, &(0..lines.len()));
        looks
            .into_iter()
            .filter_map(|look| match look.look {
                AgentLook::Changed(mark) => Some((lines[look.line].trim_start().to_owned(), mark)),
                _ => None,
            })
            .collect()
    }

    fn first_shown(&self) -> String {
        let view = self
            .editor
            .view(self.view("Claude"))
            .unwrap_or_else(|err| panic!("{err}"));
        let said = self.said();
        let count = said.split('\n').count();
        said.split('\n')
            .nth(view.top_row(count))
            .unwrap_or_default()
            .to_owned()
    }
}

fn old_and_new() -> Vec<(String, DiffMark)> {
    vec![
        ("7 -old".to_owned(), DiffMark::Old),
        ("7 +new".to_owned(), DiffMark::New),
    ]
}

#[test]
fn a_command_shows_what_ran_what_changed_and_how_it_ended() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make\nmake test", "Test it")));
    assert_eq!(
        talk.said(),
        "- Test it · running\n    $ make\n      make test"
    );
    let output: Vec<String> = (1..=8).map(|n| format!("\u{1b}[32m{n}\u{1b}[0m")).collect();
    talk.event(changed("a", &output.join("\n"), one()));
    let short = "- Test it · done 0:02 · +1 -1\n    $ make\n      make test\n    \
                 x +1 -1\n      7 -old\n      7 +new\n    \
                 … 3 lines before …\n    4\n    5\n    6\n    7\n    8";
    assert_eq!(talk.said(), short);
    assert_eq!(talk.colored(), old_and_new());
    talk.on_line(0);
    talk.keys("ret");
    assert_eq!(
        talk.said(),
        "- Test it · done 0:02 · +1 -1\n    Command:\n      make\n      make test\n    \
         It says: Test it\n    Changed while it ran:\n      x +1 -1\n        7 -old\n        \
         7 +new\n    Output:\n      1\n      2\n      3\n      4\n      5\n      6\n      7\n      8"
    );
    assert_eq!(talk.colored(), old_and_new());
    talk.keys("ret");
    assert_eq!(talk.said(), short);
    assert_eq!(talk.colored(), old_and_new());
}

#[test]
fn a_recorded_command_shows_its_files() {
    let mut talk = Talk::started();
    talk.plays(SHELL);
    let said = talk.said();
    assert!(
        said.starts_with(
            "- Replace blue, append line, create added.txt, remove gone.txt · done 0:04 · \
             4 files +3 -2\n    $ sed -i 's/blue/green/' colors.txt && printf 'three\\n' >> \
             numbers.txt && printf 'new\\n' > added.txt && rm gone.txt\n    \
             /work/colors/added.txt +1 -0 · created\n      1 +new\n    \
             /work/colors/colors.txt +1 -1\n      1 -blue\n      1 +green\n      2  white\n      \
             3  red\n    /work/colors/gone.txt +0 -1 · deleted\n      1 -old\n    \
             /work/colors/numbers.txt +1 -0\n      1  one\n      2  two\n      3 +three\n\
             - List directory contents · done 0:02\n    $ ls\n    added.txt\n"
        ),
        "{said}"
    );
    assert_eq!(talk.colored().len(), 5);
}

#[test]
fn a_command_that_failed_has_no_changes_to_show() {
    let mut talk = Talk::started();
    talk.plays(FAILED);
    let said = talk.said();
    let rows: Vec<&str> = said.lines().take(4).collect();
    assert!(rows[0].ends_with(" · failed 0:04"), "{said}");
    assert_eq!(rows[2..], ["    Exit code 3", "    broken"]);
}

#[test]
fn an_edit_counts_what_really_changed() {
    let mut talk = Talk::started();
    talk.event(call("a", edit("/w/x")));
    assert_eq!(talk.said(), "- edit `x` +1 -1 · running");
    let lines = vec![
        ChangedLine::Removed("old".to_owned()),
        added("new"),
        added("new"),
    ];
    talk.event(changed("a", "updated", of(vec![file("/w/x", lines)])));
    assert_eq!(
        talk.said(),
        "- edit `x` +2 -1 · done 0:02\n    7 -old\n    7 +new\n    8 +new"
    );
    talk.on_line(0);
    talk.keys("ret");
    assert_eq!(
        talk.said(),
        "- edit `x` +2 -1 · done 0:02\n    File: x\n    Change, at every such place:\n      \
         7 -old\n      7 +new\n      8 +new\n    Output:\n      updated"
    );
    assert_eq!(talk.colored().len(), 3);
}

#[test]
fn an_edit_without_a_report_is_as_it_was_asked_for() {
    let mut talk = Talk::started();
    talk.event(call("a", edit("/w/x")));
    talk.event(result("a", "updated", false));
    assert_eq!(talk.said(), "- edit `x` +1 -1 · done 0:02");
    talk.on_line(0);
    talk.keys("ret");
    assert!(
        talk.said()
            .contains("every such place:\n      - old\n      + new\n"),
        "{}",
        talk.said()
    );
    assert_eq!(talk.colored(), []);
}

#[test]
fn a_new_file_shows_its_first_lines() {
    let mut talk = Talk::started();
    let text = "line\n".repeat(12);
    let write = Action::Write {
        path: "/w/x".to_owned(),
        text: text.clone(),
    };
    talk.event(call("a", write));
    let lines = ChangedFile {
        fate: Fate::Created,
        pieces: vec![Piece {
            old: 0,
            new: 1,
            lines: text.lines().map(added).collect(),
        }],
        ..file("/w/x", Vec::new())
    };
    talk.event(changed("a", "created", of(vec![lines])));
    let said = talk.said();
    assert!(
        said.starts_with("- write `x` +12 · done 0:02\n     1 +line\n"),
        "{said}"
    );
    assert!(
        said.ends_with("\n    10 +line\n    … 2 more lines, ret shows all"),
        "{said}"
    );
    talk.on_line(0);
    talk.keys("ret");
    assert!(
        talk.said().contains("    Change:\n       1 +line\n"),
        "{}",
        talk.said()
    );
    assert_eq!(talk.colored().len(), 12);
}

#[test]
fn only_what_changes_files_shows_changes() {
    let mut talk = Talk::started();
    let read = Action::Read {
        path: "/w/x".to_owned(),
    };
    talk.event(call("a", read));
    talk.event(changed("a", "text", one()));
    assert_eq!(talk.said(), "- read `x` · done 0:02");
}

#[test]
fn a_call_of_a_helper_agent_has_one_row_until_asked() {
    let mut talk = Talk::started();
    let helper = Action::Other {
        name: "Agent".to_owned(),
        input: r#"{"description":"Find it"}"#.to_owned(),
    };
    talk.event(call("a", helper));
    talk.event(helper_call("b", bash("make", "Make it"), Some("a")));
    talk.after(0, changed("b", "made", one()));
    let row = "  - Make it · done · +1 -1";
    assert!(talk.said().ends_with(row), "{}", talk.said());
    talk.event(helper_call("c", bash("false", "Fail"), Some("a")));
    talk.after(0, result("c", "broken", true));
    assert!(
        talk.said().ends_with("\n  - Fail · failed"),
        "{}",
        talk.said()
    );
    talk.on_line(1);
    talk.keys("ret");
    let said = talk.said();
    assert!(
        said.contains("\n        x +1 -1\n          7 -old\n"),
        "{said}"
    );
    assert_eq!(talk.colored(), old_and_new());
}

#[test]
fn what_did_not_run_shows_no_command() {
    let mut talk = Talk::started();
    talk.event(asked("q", "a", bash("make", "One")));
    talk.keys("n n o ret");
    talk.event(result("a", "no", true));
    assert_eq!(talk.said(), "- One · refused: no");
}

#[test]
fn what_is_in_the_background_shows_no_word_about_its_start() {
    let mut talk = Talk::started();
    let serve = Action::Command {
        command: "serve".to_owned(),
        note: Some("Serve it".to_owned()),
        background: true,
        unsandboxed: false,
        more: Vec::new(),
    };
    talk.event(call("a", serve));
    talk.event(result("a", "Command running in background", false));
    assert_eq!(
        talk.said(),
        "- Serve it · started in the background\n    $ serve"
    );
}

#[test]
fn an_output_that_looks_like_a_diff_has_no_colors() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("git diff", "Compare")));
    talk.event(result("a", "1 -old\n1 +new\n- **x** · done\n```", false));
    assert!(
        talk.said()
            .ends_with("\n    1 +new\n    - **x** · done\n    ```")
    );
    assert_eq!(talk.colored(), []);
}

#[test]
fn a_diff_writes_nothing_into_the_conversation() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "Make it")));
    let lines = ["```", "**b**", "\u{1b}[31mred", "- y · done\n\nDone."].map(added);
    talk.event(changed("a", "", of(vec![file("/w/x", lines.to_vec())])));
    talk.event(whole(1, "after"));
    assert_eq!(
        talk.said(),
        "- Make it · done 0:02 · +4 -0\n    $ make\n    x +4 -0\n       7 +```\n       \
         8 +**b**\n       9 +\\u{1b}[31mred\n      10 +- y · done\\n\\nDone.\n\nafter"
    );
    assert_eq!(talk.colored().len(), 4);
}

#[test]
fn colors_move_and_go_with_their_call() {
    let mut talk = Talk::started();
    talk.event(piece(1, "first"));
    talk.event(call("a", edit("/w/x")));
    talk.event(changed("a", "", one()));
    talk.event(call("b", bash("make", "Make it")));
    talk.event(piece(1, "\nand\nmore"));
    assert_eq!(talk.colored(), old_and_new());
    talk.event(Event::TakenBack(TakenBack {
        texts: vec![1],
        ..TakenBack::default()
    }));
    assert_eq!(talk.colored(), old_and_new());
    let view = talk.view("Claude");
    let looks = |talk: &Talk, lines| {
        let looks = talk.editor.agent_looks(view, &lines).into_iter();
        looks.map(|look| (look.line, look.look)).collect::<Vec<_>>()
    };
    assert_eq!(looks(&talk, 1..2), [(1, AgentLook::Changed(DiffMark::Old))]);
    assert_eq!(
        looks(&talk, 3..9),
        [(3, AgentLook::Call), (4, AgentLook::Command)]
    );
}

#[test]
fn a_comment_on_a_changed_line_stays_and_keeps_the_row() {
    let mut talk = Talk::started();
    talk.event(call("a", edit("/w/x")));
    talk.event(changed("a", "", one()));
    talk.on_line(2);
    run(&mut talk.editor, "agent_comment", 1, talk.now);
    talk.keys("w h y ret");
    let said = talk.said();
    talk.on_line(0);
    talk.keys("ret");
    assert_eq!(talk.said(), said);
    assert_eq!(
        talk.editor.message(),
        Some("comments are on these lines, delete them first")
    );
}

#[test]
fn the_oldest_changes_are_given_up_and_their_short_form_stays() {
    let mut talk = Talk::started();
    let line = "x".repeat(8 << 20);
    for id in ["a", "b", "c"] {
        talk.event(call(id, bash("make", id)));
        let lines = vec![added("first"), added(&line)];
        talk.event(changed(id, "", of(vec![file("/w/x", lines)])));
    }
    let said = talk.said();
    let rows: Vec<&str> = said.lines().collect();
    assert_eq!(rows.len(), 15);
    assert!(
        rows[0].starts_with("- a · done 0:02 · +2 -0"),
        "{}",
        rows[0]
    );
    assert_eq!(rows[1..5], rows[11..15]);
    assert_eq!(rows[3], "      7 +first");
    assert_eq!(rows[4].chars().count(), 6 + 3 + 400 + 1);
    talk.on_line(0);
    talk.keys("ret");
    let said = talk.said();
    assert!(
        said.contains("\n    Changes: no longer kept\n"),
        "{}",
        &said[..200]
    );
    assert_eq!(talk.colored().len(), 4);
    talk.keys("ret");
    assert_eq!(talk.colored().len(), 6);
}

#[test]
fn a_view_at_the_end_follows_and_one_above_holds_still() {
    let mut talk = Talk::started();
    talk.size(10);
    for id in ["a", "b", "c"] {
        talk.event(call(id, bash("make", id)));
    }
    let many = || of(vec![file("/w/x", vec![added("new"); 20])]);
    talk.event(changed("c", "", many()));
    let view = talk.view("Claude");
    assert!(
        talk.first_shown().contains("+new"),
        "{}",
        talk.first_shown()
    );
    talk.editor
        .scroll_view(view, -18)
        .unwrap_or_else(|err| panic!("{err}"));
    let read = talk.first_shown();
    assert_eq!(read, "- b · running", "{}", talk.said());
    talk.event(changed("a", "", many()));
    assert_eq!(talk.first_shown(), read);
    talk.event(call("d", bash("make", "d")));
    talk.event(changed("d", "", many()));
    assert_eq!(talk.first_shown(), read);
    talk.event(changed("b", "", many()));
    assert!(
        talk.first_shown().starts_with("- b · done"),
        "{}",
        talk.first_shown()
    );
}

#[test]
fn a_conversation_taken_up_again_shows_the_same() {
    let mut live = Talk::started();
    live.plays(SHELL);
    let mut history = History::new();
    let past: Vec<Past> = SHELL
        .lines()
        .flat_map(|line| history.line(line.replace("tool_use_result", "toolUseResult").as_bytes()))
        .collect();
    let mut talk = Talk::resumes(Ok(Resumed {
        past: Some(past),
        ..Resumed::default()
    }));
    let rows = |said: &str| said.replace(" 0:04", "").replace(" 0:02", "");
    let said = rows(&live.said());
    let (said, _) = said.rsplit_once("\n\nDone in").unwrap_or_default();
    assert_eq!(talk.said(), said);
    assert_eq!(talk.colored(), live.colored());
    for talk in [&mut live, &mut talk] {
        talk.on_line(0);
        talk.keys("ret");
    }
    let whole = rows(&live.said());
    assert!(whole.contains("Changed while it ran:"), "{whole}");
    assert!(whole.starts_with(&talk.said()), "{}", talk.said());
    talk.keys("ret");
    assert_eq!(talk.said(), said);
}

#[test]
fn a_conversation_taken_up_again_keeps_to_the_limit() {
    let text = "x".repeat(250 << 10);
    let past = (0..70).flat_map(|n| {
        let id = n.to_string();
        let call = call(&id, bash("make", &format!("Step {n}")));
        [call, changed(&id, &text, one())].map(Past::Said)
    });
    let mut talk = Talk::resumes(Ok(Resumed {
        past: Some(past.collect()),
        ..Resumed::default()
    }));
    let said = talk.said();
    assert!(said.starts_with("- Step 0 · done · +1 -1 · output no longer kept\n    $ make\n"));
    assert!(said.contains("\n- Step 69 · done · +1 -1\n"));
    assert_eq!(talk.colored().len(), 140);
    talk.on_line(0);
    talk.keys("ret");
    assert!(talk.said().contains("Changes: no longer kept"));
}

#[test]
fn a_recording_without_reports_has_rows_without_changes() {
    let mut events = Reader::new().feed(SHELL.as_bytes());
    let mut talk = Talk::started();
    for event in &mut events {
        if let Event::ToolResult(result) = event {
            result.changes = None;
        }
        talk.event(event.clone());
    }
    let said = talk.said();
    assert!(
        said.contains("remove gone.txt · done 0:04\n    $ sed"),
        "{said}"
    );
    assert_eq!(talk.colored(), []);
}
