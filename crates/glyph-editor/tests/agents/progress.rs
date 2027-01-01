use glyph_agent::{Reader, Step, TakenBack, Tool};

use super::*;

const SHELL: &str = include_str!("../../../glyph-agent/tests/fixtures/shell.out.jsonl");
const INTERRUPT: &str = include_str!("../../../glyph-agent/tests/fixtures/interrupt.out.jsonl");
const EDIT: &str = include_str!("../../../glyph-agent/tests/fixtures/edit.out.jsonl");
const FAILURE: &str = include_str!("../../../glyph-agent/tests/fixtures/failure.out.jsonl");

pub(super) fn bash(command: &str, note: &str) -> Action {
    Action::Command {
        command: command.to_owned(),
        note: Some(note.to_owned()),
        background: false,
        unsandboxed: false,
        more: Vec::new(),
    }
}

pub(super) fn call(id: &str, action: Action) -> Event {
    helper_call(id, action, None)
}

pub(super) fn helper_call(id: &str, action: Action, parent: Option<&str>) -> Event {
    Event::ToolCall(ToolCall {
        id: id.to_owned(),
        action,
        parent: parent.map(ToOwned::to_owned),
    })
}

pub(super) fn result(call: &str, text: &str, failed: bool) -> Event {
    Event::ToolResult(ToolResult {
        call: call.to_owned(),
        text: text.to_owned(),
        failed,
        changes: None,
        parent: None,
    })
}

pub(super) fn asked(id: &str, call: &str, action: Action) -> Event {
    Event::Question(Question {
        id: id.to_owned(),
        call: call.to_owned(),
        action,
        reason: Some("a rule".to_owned()),
        path: None,
        careful: false,
        rules: Vec::new(),
        keeps: None,
    })
}

impl Talk {
    /// `event` that comes `seconds` after the last thing that happened.
    pub(super) fn after(&mut self, seconds: u64, event: Event) {
        self.now += Duration::from_secs(seconds);
        self.editor.agent_events(1, vec![event], self.now);
    }

    /// The status once `seconds` went by without a message.
    pub(super) fn later(&mut self, seconds: u64) -> String {
        self.now += Duration::from_secs(seconds);
        self.editor.tick_activities(self.now);
        let state = self.state();
        state
            .strip_prefix("Claude · manual · ")
            .unwrap_or(&state)
            .to_owned()
    }

    /// Puts the cursor of the conversation on its line, in normal mode.
    pub(super) fn on_line(&mut self, line: usize) {
        if self.editor.mode() == Mode::Insert {
            self.keys("esc");
        }
        let view = self.view("Claude");
        self.editor
            .focus(view)
            .unwrap_or_else(|err| panic!("{err}"));
        self.keys("g g");
        for _ in 0..line {
            self.keys("j");
        }
    }

    fn cursor(&self) -> usize {
        let view = self
            .editor
            .view(self.view("Claude"))
            .unwrap_or_else(|err| panic!("{err}"));
        let head = view.selection().primary().from();
        self.said()
            .chars()
            .take(head)
            .filter(|&c| c == '\n')
            .count()
    }

    /// The line the first comment is on.
    fn comment_line(&mut self) -> Option<usize> {
        let rows = self.comment_rows();
        let (line, _) = rows.first()?.split_once('│')?;
        line.parse::<usize>().ok()?.checked_sub(1)
    }

    /// What the agent said in a recording, its questions answered and its
    /// turn stopped as they were there.
    pub(super) fn plays(&mut self, recording: &str) {
        let mut reader = Reader::new();
        for event in reader.feed(recording.as_bytes()) {
            if matches!(event, Event::Answered { .. }) {
                run(&mut self.editor, "agent_stop", 1, self.now);
            }
            let asks = match &event {
                Event::Question(question) => Some(question.call.clone()),
                _ => None,
            };
            self.event(event);
            if let Some(call) = asks {
                let refused = recording == SHELL && call == "toolu_2";
                self.keys(if refused { "n n o ret" } else { "y" });
            }
        }
    }
}

#[test]
fn the_status_line_tells_each_step_and_its_time() {
    let mut talk = Talk::started();
    talk.keys("h i ret");
    assert_eq!(talk.later(0), "saves the project's state");
    talk.sent();
    assert_eq!(talk.later(3), "waiting for the model 0:03");
    talk.after(1, Event::Step(Step::Thinks(None)));
    assert_eq!(talk.later(0), "thinking");
    talk.after(5, Event::Step(Step::Thinks(Some(297))));
    assert_eq!(talk.later(3), "thinking 0:08 · 297 tokens");
    talk.after(1, Event::Step(Step::Writes));
    assert_eq!(talk.later(2), "writing 0:02");
    talk.after(1, Event::Step(Step::Prepares(Tool::Write)));
    assert_eq!(talk.later(65), "preparing to write a file 1:05");
    talk.after(1, Event::Step(Step::Compacts));
    assert_eq!(talk.later(3600), "shortening the conversation 1:00:00");
    talk.after(1, call("a", bash("make test", "Run the tests again")));
    assert_eq!(talk.later(17), "Run the tests again 0:17");
    talk.after(0, call("b", bash("true", "Another")));
    assert_eq!(talk.later(1), "Run the tests again 0:18 +1");
    talk.after(0, result("a", "", false));
    assert_eq!(talk.later(1), "Another 0:02");
    talk.after(0, result("b", "", false));
    assert_eq!(talk.later(1), "waiting for the model 0:01");
    talk.after(0, Event::End(End::Done));
    assert_eq!(talk.later(9), "ready");
}

#[test]
fn the_time_waiting_for_the_user_is_not_counted() {
    let mut talk = Talk::started();
    let test = || bash("make", "Test it");
    talk.after(0, call("a", test()));
    talk.after(0, asked("q", "a", test()));
    assert_eq!(talk.later(100), "asks");
    assert_eq!(talk.editor.activity_deadline(talk.now), None);
    talk.keys("y");
    assert_eq!(talk.later(5), "Test it 0:05");
    talk.after(2, result("a", "", false));
    assert_eq!(talk.said(), "- Test it · allowed · done 0:07\n    $ make");
    talk.after(1, Event::End(End::Done));
    assert!(talk.said().ends_with("\n\nDone in 0:08 · 1 call"));
}

#[test]
fn a_frame_is_asked_for_once_a_second_of_a_turn_in_view() {
    let mut talk = Talk::started();
    assert_eq!(talk.editor.activity_deadline(talk.now), None);
    talk.after(0, call("a", bash("make", "Test it")));
    let second = |n| Duration::from_secs(n);
    let start = talk.now;
    let half = Duration::from_millis(500);
    assert_eq!(
        talk.editor.activity_deadline(start + half),
        Some(start + second(1))
    );
    assert!(!talk.editor.tick_activities(start + half));
    assert!(talk.editor.tick_activities(start + second(1)));
    assert!(!talk.editor.tick_activities(start + second(1) + half));
    assert_eq!(
        talk.editor.activity_deadline(start + second(1)),
        Some(start + second(2))
    );
    talk.now = start + second(2);
    talk.keys("esc");
    let other = talk.editor.open_document("x".into(), None);
    talk.editor
        .open_view(other)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.editor.close_other_views();
    assert_eq!(talk.editor.activity_deadline(talk.now), None);
    assert!(!talk.editor.tick_activities(talk.now + second(9)));
    run(&mut talk.editor, "agent_list", 1, talk.now);
    assert!(talk.editor.activity_deadline(talk.now).is_some());
    assert!(talk.editor.tick_activities(talk.now + second(20)));
    let row = talk.editor.picker().and_then(|picker| picker.row(0));
    let state = row.map(|(item, _)| item.cells[0].text.to_string());
    assert!(state.is_some_and(|state| state.starts_with("Test it 0:2")));
    talk.after(30, Event::End(End::Done));
    assert_eq!(talk.editor.activity_deadline(talk.now), None);
}

#[test]
fn a_question_becomes_the_row_of_its_call() {
    let mut talk = Talk::started();
    let build = || bash("make\nmake install", "Build it");
    talk.event(whole(1, "I build it."));
    talk.event(call("a", build()));
    talk.event(asked("q", "a", build()));
    assert!(talk.said().contains("- Build it · asks\n\n**Claude asks"));
    talk.event(call("b", bash("true", "Next")));
    talk.keys("y");
    assert_eq!(
        talk.said(),
        "I build it.\n\n- Build it · allowed · running\n    $ make\n      make install\n- Next · running\n    $ true"
    );
    talk.on_line(2);
    talk.keys("ret");
    let said = talk.said();
    assert!(
        said.contains("Command:\n      make\n      make install\n"),
        "{said}"
    );
    assert!(said.contains("Why it asked: a rule"), "{said}");
    assert!(said.contains("Output: comes when it ends"), "{said}");
}

#[test]
fn two_questions_are_answered_in_either_order() {
    let mut talk = Talk::started();
    for (id, call, name) in [("q", "a", "One"), ("r", "b", "Two")] {
        talk.event(asked(id, call, bash("make", name)));
    }
    talk.event(Event::Withdrawn("r".to_owned()));
    assert!(talk.said().ends_with("\n\n- Two · not answered"));
    talk.keys("n n o ret");
    assert_eq!(talk.said(), "- One · refused: no\n- Two · not answered");
    talk.event(result("a", "no", true));
    talk.event(result("b", "taken back", true));
    assert_eq!(talk.said(), "- One · refused: no\n- Two · not answered");
}

#[test]
fn a_call_run_without_the_answer_says_so() {
    let mut talk = Talk::started();
    talk.event(asked("q", "a", bash("make", "One")));
    talk.event(Event::Withdrawn("q".to_owned()));
    talk.event(Event::Runs {
        call: "a".to_owned(),
        took: Duration::from_secs(3),
    });
    assert_eq!(talk.said(), "- One · not answered · running\n    $ make");
    talk.after(2, result("a", "", false));
    assert_eq!(talk.said(), "- One · not answered · done 0:05\n    $ make");
}

#[test]
fn a_question_with_a_comment_stays_whole() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "One")));
    talk.event(asked("q", "a", bash("make", "One")));
    talk.keys("esc");
    talk.on_line(4);
    run(&mut talk.editor, "agent_comment", 1, talk.now);
    talk.keys("w h y ret");
    talk.keys("ret");
    assert!(talk.question_is_open());
    talk.keys("y");
    let said = talk.said();
    assert!(
        said.starts_with("- One · allowed · running\n    $ make\n\n**Claude asks"),
        "{said}"
    );
    assert!(said.ends_with("You allowed it."), "{said}");
}

#[test]
fn a_cursor_in_a_question_goes_to_the_row_of_its_call() {
    let mut talk = Talk::started();
    talk.event(whole(1, "a\nb\nc"));
    talk.event(call("a", bash("make", "One")));
    talk.event(asked("q", "a", bash("make", "One")));
    talk.event(whole(2, "below\nit"));
    talk.keys("esc");
    talk.on_line(8);
    talk.keys("ret");
    talk.keys("y");
    assert_eq!(
        talk.said().lines().nth(4),
        Some("- One · allowed · running")
    );
    assert_eq!(talk.cursor(), 4);
}

#[test]
fn a_failed_command_shows_the_end_of_its_output() {
    let mut talk = Talk::started();
    let lines: Vec<String> = (1..=12).map(|n| n.to_string()).collect();
    talk.event(call("a", bash("make", "One")));
    talk.event(result("a", &lines.join("\n"), true));
    let tail: Vec<String> = (3..=12).map(|n| format!("    {n}")).collect();
    let hidden = format!(
        "- One · failed 0:02\n    $ make\n    … 2 lines before …\n{}",
        tail.join("\n")
    );
    assert_eq!(talk.said(), hidden);
    talk.on_line(0);
    talk.keys("ret");
    assert!(talk.said().contains("    Output:\n      1\n      2\n"));
    talk.keys("ret");
    assert_eq!(talk.said(), hidden);
}

#[test]
fn details_come_and_go_and_leave_the_rest_in_place() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "One")));
    talk.event(result("a", "\u{1b}[31mred\u{1b}[0m\u{7}", false));
    talk.event(whole(1, "after"));
    talk.event(piece(2, "goes "));
    let before = talk.said();
    talk.on_line(4);
    run(&mut talk.editor, "agent_comment", 1, talk.now);
    talk.keys("w h y ret");
    talk.on_line(0);
    talk.keys("ret");
    assert_eq!(talk.cursor(), 0);
    assert_eq!(
        talk.said(),
        "- One · done 0:02\n    Command:\n      make\n    It says: One\n    \
         Output:\n      red\\u{7}\n\nafter\n\ngoes "
    );
    assert_eq!(talk.comment_line(), Some(7));
    talk.event(piece(2, "on"));
    assert_eq!(talk.cursor(), 0);
    talk.keys("ret");
    assert_eq!(talk.said(), format!("{before}on"));
    assert_eq!(talk.comment_line(), Some(4));
    talk.on_line(4);
    talk.keys("ret");
    assert_eq!(talk.said(), format!("{before}on"));
}

#[test]
fn details_with_a_comment_are_not_hidden() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "One")));
    talk.on_line(0);
    talk.keys("ret");
    talk.on_line(2);
    run(&mut talk.editor, "agent_comment", 1, talk.now);
    talk.keys("w h y ret");
    let shown = talk.said();
    talk.on_line(0);
    talk.keys("ret");
    assert_eq!(talk.said(), shown);
    assert_eq!(
        talk.editor.message(),
        Some("comments are on these lines, delete them first")
    );
}

#[test]
fn a_question_waiting_comes_before_the_details() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "One")));
    talk.event(asked("q", "b", bash("make", "Two")));
    talk.keys("esc");
    talk.on_line(0);
    let said = talk.said();
    talk.keys("ret");
    assert!(talk.question_is_open());
    assert_eq!(talk.said(), said);
}

#[test]
fn a_helper_agents_calls_are_counted_on_its_row() {
    let mut talk = Talk::started();
    let helper = Action::Other {
        name: "Agent".to_owned(),
        input: r#"{"description":"Find it","prompt":"p"}"#.to_owned(),
    };
    let read = |path: &str| Action::Read {
        path: path.to_owned(),
    };
    talk.event(call("a", helper));
    talk.event(helper_call("b", read("/w/x"), Some("a")));
    talk.event(helper_call("c", read("/w/y"), Some("a")));
    for id in ["b", "c", "a"] {
        talk.after(0, result(id, "", false));
    }
    assert_eq!(
        talk.said(),
        "- helper agent: Find it · 2 calls · done 0:04\n  \
         - read `x` · done 0:02\n  - read `y` · done"
    );
    talk.after(0, Event::End(End::Done));
    assert!(talk.said().ends_with("Done in 0:04 · 1 call"));
}

#[test]
fn no_row_runs_after_the_end_of_a_turn() {
    type Ends = fn(&mut Talk);
    let ends: [(&str, Ends); 4] = [
        ("may have run", |talk| talk.event(Event::End(End::Done))),
        ("stopped", |talk| talk.event(Event::End(End::Stopped))),
        ("may have run", |talk| {
            talk.event(failed(FailureKind::Other, "x"));
        }),
        ("may have run", |talk| {
            talk.editor.agent_ended(1, AgentEnd::Missing);
        }),
    ];
    for (said, end) in ends {
        let mut talk = Talk::started();
        talk.event(call("a", bash("make", "One")));
        talk.event(asked("q", "b", bash("make", "Two")));
        end(&mut talk);
        let text = talk.said();
        assert!(
            text.starts_with(&format!(
                "- One · {said}\n    $ make\n- Two · not answered\n"
            )),
            "{text}"
        );
        assert!(!text.contains("running"), "{text}");
    }
}

#[test]
fn recordings_leave_plain_rows() {
    for (recording, rows) in [
        (
            SHELL,
            vec![
                "- Append \"red\" to colors.txt · allowed · done 0:04",
                "    $ echo red >> colors.txt",
                "- Write \"pink\" to other.txt, overwriting it · refused: no",
            ],
        ),
        (
            INTERRUPT,
            vec![
                "- Sleep 40 seconds then create late.txt · allowed · stopped",
                "    $ sleep 40 && touch late.txt",
            ],
        ),
        (
            EDIT,
            vec![
                "- read `/work/colors/colors.txt` · done 0:04",
                "- edit `/work/colors/colors.txt` +1 -1 · allowed · done 0:04",
                "    1 -blue",
                "    1 +green",
                "    2  white",
            ],
        ),
        (
            FAILURE,
            vec![
                "- Run the specified ls and touch command once · allowed · failed 0:04",
                "    $ ls missing.txt && touch never.txt",
                "    Exit code 2",
                "    ls: cannot access 'missing.txt': No such file or directory",
            ],
        ),
    ] {
        let mut talk = Talk::started();
        talk.plays(recording);
        let said = talk.said();
        let shown: Vec<&str> = said
            .lines()
            .filter(|line| line.starts_with("- ") || line.starts_with("    "))
            .collect();
        assert_eq!(shown, rows, "{said}");
    }
}

#[test]
fn the_oldest_outputs_are_given_up() {
    let mut talk = Talk::started();
    let output = "x".repeat(250 << 10);
    for n in 0..70 {
        let id = n.to_string();
        talk.after(0, call(&id, bash("make", &format!("Step {n}"))));
        talk.after(0, result(&id, &output, false));
    }
    let said = talk.said();
    assert!(
        said.starts_with("- Step 0 · done · output no longer kept\n    $ make\n    xxx"),
        "{said}"
    );
    let last = said.lines().rev().nth(2);
    assert_eq!(last, Some("- Step 69 · done"));
    let given_up = said.matches("output no longer kept").count();
    assert_eq!(given_up, 70 - (16 << 20) / (250 << 10));
    talk.on_line(0);
    talk.keys("ret");
    let said = talk.said();
    assert!(said.contains("Command:\n      make\n"), "{said}");
    assert!(said.contains("Output: no longer kept"), "{said}");
}

#[test]
fn a_result_before_the_question_is_taken_back_stays() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "One")));
    talk.event(asked("q", "a", bash("make", "One")));
    talk.event(result("a", "", false));
    talk.event(Event::Withdrawn("q".to_owned()));
    assert_eq!(talk.said(), "- One · not answered · done\n    $ make");
}

fn taken_back(texts: &[u64], calls: &[&str]) -> Event {
    Event::TakenBack(TakenBack {
        texts: texts.to_vec(),
        calls: calls.iter().map(|&id| id.to_owned()).collect(),
        results: Vec::new(),
    })
}

fn read_x() -> Action {
    Action::Read {
        path: "/w/x".to_owned(),
    }
}

#[test]
fn text_taken_back_goes_and_the_new_answer_stands_alone() {
    let mut talk = Talk::started();
    talk.event(whole(0, "Before."));
    talk.event(whole(1, "I will"));
    talk.event(piece(2, "no"));
    talk.event(taken_back(&[1, 2, 9], &["unknown"]));
    assert_eq!(talk.said(), "Before.");
    talk.event(whole(3, "Again."));
    talk.event(Event::Notice(" Another model answers.\n".to_owned()));
    assert_eq!(
        talk.said(),
        "Before.\n\nAgain.\n\n**Claude Code:** Another model answers."
    );
}

#[test]
fn a_call_taken_back_keeps_its_row_when_it_may_have_changed_something() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "Make it")));
    talk.after(0, result("a", "", false));
    talk.event(call("b", bash("touch x", "Touch it")));
    talk.event(call("c", read_x()));
    talk.event(taken_back(&[], &["a", "b", "c"]));
    assert_eq!(
        talk.said(),
        "- Make it · done · taken back\n    $ make\n- Touch it · may have run · taken back\n    $ touch x"
    );
    assert_eq!(talk.later(0), "waiting for the model");
    talk.after(0, result("c", "text", false));
    talk.after(0, result("b", "", false));
    assert_eq!(
        talk.said(),
        "- Make it · done · taken back\n    $ make\n- Touch it · done · taken back\n    $ touch x"
    );
    talk.event(Event::End(End::Done));
    assert!(talk.said().ends_with(" · 2 calls"), "{}", talk.said());
}

#[test]
fn a_refused_call_taken_back_loses_its_row() {
    let mut talk = Talk::started();
    talk.event(asked("q", "a", bash("make", "Make it")));
    talk.keys("n n o ret");
    assert!(talk.said().contains("refused: no"), "{}", talk.said());
    talk.event(taken_back(&[], &["a"]));
    assert_eq!(talk.said(), "");
}

#[test]
fn a_question_about_a_call_taken_back_waits_for_its_answer() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "Make it")));
    talk.event(asked("q", "a", bash("make", "Make it")));
    talk.event(taken_back(&[], &["a"]));
    assert!(talk.question_is_open());
    talk.event(Event::Withdrawn("q".to_owned()));
    assert!(!talk.question_is_open());
    assert_eq!(talk.said(), "- Make it · not answered · taken back");
}
