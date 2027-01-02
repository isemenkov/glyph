use glyph_agent::{Past, Reader, Task, TaskEnd};
use glyph_editor::{Found, Resumed};

use super::progress::{asked, bash, call, helper_call, result};
use super::several::{HALF_HOUR, session};
use super::*;

const BACKGROUND: &str = include_str!("../../../glyph-agent/tests/fixtures/background.out.jsonl");
const ASKS: &str = include_str!("../../../glyph-agent/tests/fixtures/background-asks.out.jsonl");

pub(super) fn task(id: &str) -> Task {
    Task {
        id: id.to_owned(),
        what: String::new(),
        ambient: false,
    }
}

/// The task `id`, started by the call of the same name.
pub(super) fn goes_on(id: &str) -> Event {
    Event::Background {
        task: task(id),
        call: Some(id.to_owned()),
    }
}

pub(super) fn tasks(ids: &[&str]) -> Event {
    Event::Tasks(ids.iter().map(|id| task(id)).collect())
}

pub(super) fn ended(id: &str, how: TaskEnd) -> Event {
    Event::TaskEnded {
        task: id.to_owned(),
        call: Some(id.to_owned()),
        how: Some(how),
    }
}

pub(super) fn helper() -> Action {
    Action::Other {
        name: "Agent".to_owned(),
        input: r#"{"description":"Find it","prompt":"p"}"#.to_owned(),
    }
}

pub(super) fn gone() -> AgentEnd {
    AgentEnd::Ended {
        reason: "gone".to_owned(),
        stderr: Vec::new(),
    }
}

impl Talk {
    /// Starts the call `id` in the background, with a list of what runs
    /// there then.
    pub(super) fn starts(&mut self, id: &str, action: Action, live: &[&str]) {
        self.after(0, call(id, action));
        self.after(0, tasks(live));
        self.after(0, goes_on(id));
        self.after(0, result(id, "started", false));
    }

    /// A turn that started `serve` in the background and is over.
    fn serving() -> Self {
        let mut talk = Self::started();
        talk.starts("a", bash("serve", "Serve it"), &["a"]);
        talk.after(0, Event::End(End::Done));
        talk
    }

    fn doing(&mut self) -> String {
        self.later(0)
    }

    fn first_row(&self) -> String {
        self.said().lines().next().unwrap_or_default().to_owned()
    }
}

#[test]
fn a_command_in_the_background_is_not_done() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("serve", "Serve it")));
    talk.event(goes_on("a"));
    talk.event(result("a", "id 1", false));
    assert_eq!(
        talk.said(),
        "- Serve it · started in the background\n    $ serve"
    );
    talk.event(call("b", bash("serve", "Again")));
    talk.event(result("b", "id 2", false));
    talk.event(goes_on("b"));
    assert!(
        talk.said()
            .ends_with("- Again · started in the background\n    $ serve")
    );
}

#[test]
fn the_count_goes_up_and_down() {
    let mut talk = Talk::started();
    talk.starts("a", bash("serve", "Serve it"), &["a"]);
    assert_eq!(talk.doing(), "waiting for the model · 1 in background");
    talk.starts("b", bash("watch", "Watch it"), &["a", "b"]);
    talk.after(0, call("c", bash("make", "Make it")));
    talk.after(0, call("d", bash("test", "Test it")));
    assert_eq!(talk.later(12), "Make it 0:12 +1 · 2 in background");
    talk.after(0, Event::End(End::Done));
    assert_eq!(talk.doing(), "ready · 2 in background");
    talk.after(0, ended("a", TaskEnd::Done));
    talk.after(0, tasks(&["b"]));
    assert_eq!(talk.doing(), "ready · 1 in background");
    talk.after(0, failed(FailureKind::Other, "x"));
    assert_eq!(talk.doing(), "failed · 1 in background");
    talk.after(0, tasks(&[]));
    assert_eq!(talk.doing(), "failed");
}

#[test]
fn a_question_waiting_says_the_count_too() {
    let mut talk = Talk::started();
    talk.starts("a", bash("serve", "Serve it"), &["a"]);
    talk.asks("q", "make");
    assert_eq!(talk.doing(), "asks · 1 in background");
}

#[test]
fn ambient_tasks_do_not_count_but_keep_the_process() {
    let mut talk = Talk::started();
    talk.keys("o n e ret");
    talk.sent();
    let ambient = Task {
        ambient: true,
        ..task("w")
    };
    talk.event(Event::Tasks(vec![ambient]));
    talk.event(Event::End(End::Done));
    assert_eq!(talk.doing(), "ready");
    assert_eq!(talk.editor.deadline(), None);
}

#[test]
fn without_a_list_starts_and_ends_are_counted() {
    let mut talk = Talk::started();
    for id in ["a", "b"] {
        talk.after(0, call(id, bash("serve", "Serve it")));
        talk.after(0, goes_on(id));
        talk.after(0, result(id, "", false));
    }
    let alone = Event::Background {
        task: task("c"),
        call: None,
    };
    talk.after(0, alone);
    talk.after(0, Event::End(End::Done));
    assert_eq!(talk.doing(), "ready · 3 in background");
    talk.after(0, ended("a", TaskEnd::Done));
    assert_eq!(talk.doing(), "ready · 2 in background");
    talk.after(0, tasks(&["b"]));
    assert_eq!(talk.doing(), "ready · 1 in background");
    talk.after(0, goes_on("d"));
    assert_eq!(talk.doing(), "ready · 1 in background", "the list counts");
}

#[test]
fn rows_say_how_a_task_ended() {
    for (how, row) in [
        (TaskEnd::Done, "done in the background 1:42"),
        (TaskEnd::Failed, "failed in the background 1:42"),
        (TaskEnd::Stopped, "stopped"),
        (TaskEnd::Paused, "paused in the background"),
    ] {
        let mut talk = Talk::serving();
        talk.after(102, ended("a", how));
        talk.after(5, tasks(&[]));
        assert_eq!(talk.first_row(), format!("- Serve it · {row}"));
    }
}

#[test]
fn a_task_that_leaves_without_a_word_has_ended() {
    let mut talk = Talk::serving();
    talk.after(7, tasks(&[]));
    assert_eq!(talk.first_row(), "- Serve it · ended in the background");
    assert_eq!(talk.doing(), "ready");
    talk.after(9, ended("a", TaskEnd::Done));
    assert_eq!(talk.first_row(), "- Serve it · done in the background 0:07");
}

#[test]
fn an_end_before_the_result_of_the_call_stays() {
    let mut talk = Talk::started();
    talk.after(0, call("a", bash("true", "Be quick")));
    talk.after(0, goes_on("a"));
    talk.after(3, ended("a", TaskEnd::Failed));
    talk.after(1, result("a", "started", false));
    assert_eq!(
        talk.said(),
        "- Be quick · failed in the background 0:03\n    $ true"
    );
}

#[test]
fn a_start_told_after_the_lists_is_known_to_be_over() {
    let mut talk = Talk::started();
    talk.after(0, call("a", bash("true", "Be quick")));
    talk.after(0, tasks(&["a"]));
    talk.after(0, tasks(&[]));
    talk.after(0, goes_on("a"));
    talk.after(0, result("a", "started", false));
    assert_eq!(
        talk.said(),
        "- Be quick · ended in the background\n    $ true"
    );
}

#[test]
fn a_task_that_begins_again_says_so() {
    let mut talk = Talk::serving();
    talk.after(5, ended("a", TaskEnd::Paused));
    talk.after(0, tasks(&[]));
    talk.after(5, tasks(&["a"]));
    assert_eq!(talk.first_row(), "- Serve it · started in the background");
    talk.after(5, ended("a", TaskEnd::Done));
    talk.after(0, tasks(&[]));
    assert_eq!(talk.first_row(), "- Serve it · done in the background 0:15");
    talk.after(5, goes_on("a"));
    talk.after(0, tasks(&["a"]));
    assert_eq!(talk.first_row(), "- Serve it · started in the background");
    talk.after(4, ended("a", TaskEnd::Done));
    assert_eq!(talk.first_row(), "- Serve it · done in the background 0:04");
}

#[test]
fn tasks_go_with_their_process() {
    let mut talk = Talk::serving();
    talk.starts("b", bash("make", "Make it"), &["a", "b"]);
    talk.after(0, ended("b", TaskEnd::Done));
    talk.editor.agent_ended(1, gone());
    let said = talk.said();
    assert!(said.starts_with("- Serve it · may have run\n"), "{said}");
    assert!(
        said.contains("- Make it · done in the background"),
        "{said}"
    );
    assert_eq!(talk.doing(), "failed");
    talk.keys("m o r e ret");
    talk.event(session("s"));
    assert!(!talk.doing().contains("in background"));
}

#[test]
fn a_helper_agent_in_the_background_needs_no_turn() {
    let mut talk = Talk::started();
    talk.starts("h", helper(), &["h"]);
    talk.after(0, helper_call("x", bash("make", "Make it"), Some("h")));
    assert_eq!(
        talk.later(3),
        "waiting for the model 0:03 · 1 in background"
    );
    talk.after(0, Event::End(End::Done));
    assert!(
        talk.said().contains("- Make it · running"),
        "{}",
        talk.said()
    );
    assert_eq!(talk.doing(), "ready · 1 in background");
    talk.after(1, result("x", "", false));
    talk.after(1, helper_call("y", bash("test", "Test it"), Some("h")));
    talk.after(
        0,
        helper_call(
            "z",
            Action::Read {
                path: "/w/x".to_owned(),
            },
            Some("h"),
        ),
    );
    assert_eq!(talk.doing(), "ready · 1 in background");
    talk.after(1, ended("h", TaskEnd::Done));
    talk.after(0, tasks(&[]));
    let said = talk.said();
    for row in [
        "- helper agent: Find it · 3 calls · done in the background 0:06",
        "  - Make it · done 0:04",
        "  - Test it · may have run",
        "  - read `x` · stopped",
    ] {
        assert!(said.lines().any(|line| line == row), "{row}\n{said}");
    }
    assert_eq!(talk.doing(), "ready");
}

#[test]
fn a_task_of_a_helper_agent_goes_on_without_it() {
    let mut talk = Talk::started();
    talk.starts("h", helper(), &["h"]);
    talk.after(0, helper_call("s", bash("serve", "Serve it"), Some("h")));
    talk.after(0, goes_on("s"));
    talk.after(0, tasks(&["h", "s"]));
    talk.after(0, ended("h", TaskEnd::Done));
    talk.after(0, tasks(&["s"]));
    talk.after(0, result("s", "started", false));
    assert!(
        talk.said()
            .contains("  - Serve it · started in the background")
    );
    assert_eq!(talk.doing(), "waiting for the model · 1 in background");
}

#[test]
fn a_question_of_a_helper_agent_outlives_the_turn() {
    let mut talk = Talk::started();
    talk.starts("h", helper(), &["h"]);
    talk.event(helper_call("x", bash("make", "Make it"), Some("h")));
    talk.event(asked("q", "x", bash("make", "Make it")));
    talk.event(asked("r", "y", bash("test", "Test it")));
    talk.event(Event::End(End::Done));
    assert_eq!(talk.doing(), "asks · 1 in background");
    assert!(talk.said().contains("- Test it · not answered"));
    assert!(!talk.said().contains("Make it · not answered"));
    assert!(talk.question_is_open());
    talk.requests();
    talk.keys("y");
    assert_eq!(talk.sent().len(), 1);
    assert_eq!(talk.doing(), "ready · 1 in background");
    assert!(talk.said().contains("  - Make it · allowed · running"));
}

#[test]
fn a_question_of_a_helper_agent_goes_with_the_process() {
    let mut talk = Talk::started();
    talk.starts("h", helper(), &["h"]);
    talk.after(0, Event::End(End::Done));
    talk.event(helper_call("x", bash("make", "Make it"), Some("h")));
    talk.event(asked("q", "x", bash("make", "Make it")));
    assert_eq!(talk.doing(), "asks · 1 in background");
    talk.editor.agent_ended(1, gone());
    assert!(!talk.question_is_open());
    assert_eq!(talk.doing(), "failed");
}

#[test]
fn each_conversation_has_its_own_count() {
    let mut talk = Talk::started();
    talk.keys("o n e ret");
    talk.another();
    talk.keys("t w o ret");
    talk.event_in(1, tasks(&["a", "b"]));
    talk.event_in(1, Event::End(End::Done));
    talk.event_in(2, tasks(&["c"]));
    talk.event_in(2, Event::End(End::Done));
    talk.keys("esc");
    run(&mut talk.editor, "agent_list", 1, talk.now);
    let count = |talk: &Talk, prompt: &str| {
        let rows = talk.listed().into_iter();
        rows.filter(|(_, first)| first == prompt)
            .map(|(state, _)| state)
            .collect::<Vec<_>>()
    };
    assert_eq!(count(&talk, "one"), ["ready · 2 in background"]);
    assert_eq!(count(&talk, "two"), ["ready · 1 in background"]);
    talk.event_in(1, tasks(&["b"]));
    talk.requests();
    assert_eq!(count(&talk, "one"), ["ready · 1 in background"]);
    talk.event_in(1, tasks(&[]));
    talk.requests();
    assert_eq!(count(&talk, "one"), ["ready"]);
}

#[test]
fn the_process_stays_while_a_task_runs() {
    for action in [bash("make", "Make it"), helper()] {
        let mut talk = Talk::started();
        talk.keys("o n e ret");
        talk.sent();
        talk.event(call("a", action));
        talk.event(goes_on("a"));
        talk.event(tasks(&["a"]));
        talk.event(result("a", "started", false));
        talk.event(Event::End(End::Done));
        talk.sent();
        assert_eq!(talk.editor.deadline(), None);
        talk.now += HALF_HOUR * 2;
        talk.editor.tick(talk.now);
        assert_eq!(talk.requests(), []);
        talk.event(ended("a", TaskEnd::Done));
        talk.event(tasks(&[]));
        let last = talk.now;
        assert_eq!(talk.editor.deadline(), Some(last + HALF_HOUR));
        talk.editor.tick(last + HALF_HOUR);
        assert_eq!(talk.requests(), [AgentRequest::End { conversation: 1 }]);
    }
}

#[test]
fn a_task_of_an_earlier_process_may_have_run() {
    let mut talk = Talk::new();
    run(&mut talk.editor, "agent_list", 1, talk.now);
    let ask = talk
        .all_requests()
        .into_iter()
        .find_map(|request| match request {
            AgentRequest::List { ask, .. } => Some(ask),
            _ => None,
        });
    let found = Found {
        session: "s".to_owned(),
        first: "one".to_owned(),
        used: 0,
        edited: None,
        kept: None,
        resumable: true,
        account: None,
    };
    talk.editor
        .agent_conversations(ask.unwrap_or_default(), Ok(vec![found]));
    talk.keys("ret");
    talk.editor.agent_trust(Path::new(ROOT), true);
    let serve = Action::Command {
        command: "serve".to_owned(),
        note: None,
        background: true,
        unsandboxed: false,
        more: Vec::new(),
    };
    let past = vec![
        Past::Said(call("a", serve)),
        Past::Said(result("a", "started", false)),
    ];
    let resumed = Resumed {
        review: None,
        past: Some(past),
        cut: false,
    };
    talk.editor.agent_resumed(1, Ok(resumed));
    assert_eq!(talk.said(), "- run `serve` · may have run");
}

/// What the status said at each end of a turn; the questions are answered
/// right before the results of their calls.
fn ends(talk: &mut Talk, recording: &str) -> Vec<String> {
    let mut states = Vec::new();
    for event in Reader::new().feed(recording.as_bytes()) {
        if matches!(&event, Event::ToolResult(_)) && talk.question_is_open() {
            talk.keys("y");
        }
        let over = matches!(event, Event::End(_));
        talk.event(event);
        if over {
            states.push(talk.doing());
        }
    }
    states
}

fn rows(talk: &Talk) -> Vec<String> {
    let said = talk.said();
    let rows = said.lines().filter(|line| line.trim().starts_with("- "));
    rows.map(|row| {
        row.trim_end_matches(|c: char| c.is_ascii_digit() || c == ':')
            .to_owned()
    })
    .collect()
}

#[test]
fn tasks_as_recorded() {
    let mut talk = Talk::started();
    assert_eq!(
        ends(&mut talk, BACKGROUND),
        [
            "ready · 2 in background",
            "ready · 1 in background",
            "ready",
            "ready · 1 in background",
            "ready",
        ]
    );
    assert_eq!(
        rows(&talk),
        [
            "- run `sleep 12` · done in the background ",
            "- run `sleep 20; exit 3` · allowed · failed in the background ",
            "- helper agent: Run sleep 15 and reply · 1 call · done in the background ",
            "  - Sleep for 15 seconds · done ",
        ]
    );
}

#[test]
fn a_recorded_question_outlives_another_turn() {
    let mut talk = Talk::started();
    assert_eq!(
        ends(&mut talk, ASKS),
        ["ready · 1 in background", "asks · 1 in background", "ready",]
    );
    let rows = rows(&talk);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows[0].ends_with("done in the background "), "{rows:?}");
    assert!(rows[1].contains(" · allowed · failed"), "{rows:?}");
}
