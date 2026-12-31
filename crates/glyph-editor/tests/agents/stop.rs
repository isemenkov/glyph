use glyph_agent::{Reader, Task, TaskEnd};
use glyph_editor::PickerKind;

use super::progress::{bash, call, helper_call, result};
use super::*;
use crate::common::bind;

const STOPPED: &str = include_str!("../../../glyph-agent/tests/fixtures/stop-task.out.jsonl");
const SPARED: &str = include_str!("../../../glyph-agent/tests/fixtures/interrupt-spare.out.jsonl");

fn task(id: &str) -> Task {
    Task {
        id: id.to_owned(),
        what: format!("What {id} does"),
        ambient: false,
    }
}

fn tasks(ids: &[&str]) -> Event {
    Event::Tasks(ids.iter().map(|id| task(id)).collect())
}

fn stopped(id: &str) -> Event {
    Event::TaskEnded {
        task: id.to_owned(),
        call: None,
        how: Some(TaskEnd::Stopped),
    }
}

fn stop(n: u64) -> Vec<u8> {
    glyph_agent::stop_turn(&format!("glyph-stop-{n}"))
}

fn nothing() -> Vec<Vec<u8>> {
    Vec::new()
}

impl Talk {
    /// A turn under way.
    fn at_work() -> Self {
        let mut talk = Self::started();
        talk.event(piece(1, "a"));
        talk
    }

    /// `Serve it` and `Watch it` in the background, the turn over.
    fn with_tasks() -> Self {
        let mut talk = Self::started();
        for (id, note, live) in [
            ("a", "Serve it", &["a"][..]),
            ("b", "Watch it", &["a", "b"]),
        ] {
            talk.after(0, call(id, bash("x", note)));
            talk.after(0, tasks(live));
            talk.after(
                0,
                Event::Background {
                    task: task(id),
                    call: Some(id.to_owned()),
                },
            );
            talk.after(3, result(id, "started", false));
        }
        talk.after(0, Event::End(End::Done));
        talk
    }

    fn hints_now(&self) -> String {
        self.editor
            .agent_status(self.document("prompt to Claude"))
            .map_or_default(|status| status.hints)
    }

    fn title(&self) -> String {
        let title = self.editor.picker().and_then(glyph_editor::Picker::title);
        title.map_or_default(|parts| parts.into_iter().map(|part| part.text).collect())
    }

    fn asks_to_stop(&self) -> Option<String> {
        let prompt = self.editor.prompt()?;
        matches!(prompt.kind(), PromptKind::AgentTaskStop { .. }).then(|| prompt.label().to_owned())
    }
}

fn listed(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows.iter()
        .map(|(what, time)| ((*what).to_owned(), (*time).to_owned()))
        .collect()
}

#[test]
fn a_key_stops_the_turn_once_and_keeps_the_text() {
    let mut talk = Talk::at_work();
    talk.keys("h i C-c");
    assert_eq!(talk.sent(), [stop(1)]);
    assert_eq!(talk.typed(), "hi");
    assert_eq!(talk.editor.mode(), Mode::Insert);
    assert_eq!(talk.state(), "Claude · manual · stopping");
    talk.keys("C-c esc C-c");
    assert_eq!(talk.sent(), nothing());
    talk.command("exp_agents_stop");
    assert_eq!(talk.sent(), [stop(2)]);
    talk.event(Event::End(End::Stopped));
    talk.event(piece(2, "b"));
    talk.keys("C-c");
    assert_eq!(talk.sent(), [stop(3)], "in normal mode of the prompt");
}

#[test]
fn the_key_stops_from_the_conversation_too() {
    let mut talk = Talk::at_work();
    let conversation = talk.view("Claude");
    talk.keys("esc");
    talk.editor
        .focus(conversation)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.keys("C-c");
    assert_eq!(talk.sent(), [stop(1)]);
}

#[test]
fn the_key_is_the_users_when_nothing_is_to_stop() {
    let mut talk = Talk::started();
    bind(&mut talk.editor, "[insert]\nC-c = \"normal_mode\"\n");
    talk.keys("C-c");
    assert_eq!(talk.editor.mode(), Mode::Normal);
    talk.event(piece(1, "a"));
    talk.keys("i C-c");
    assert_eq!(talk.editor.mode(), Mode::Insert);
    assert_eq!(talk.sent(), [stop(1)]);
}

#[test]
fn the_key_stops_nothing_from_another_document() {
    let mut talk = Talk::at_work();
    talk.keys("esc");
    talk.show("/w/a.rs", "a\n");
    talk.keys("C-c i C-c");
    assert_eq!(talk.sent(), nothing());
    assert!(!talk.state().contains("stopping"));
}

#[test]
fn an_open_question_is_left_first() {
    let mut talk = Talk::at_work();
    talk.asks("q", "make");
    assert!(talk.question_is_open());
    talk.keys("C-c");
    assert!(!talk.question_is_open());
    assert_eq!(talk.sent(), nothing());
    assert_eq!(talk.hints_now(), "C-c stop · ret answer");
    talk.keys("C-c");
    assert_eq!(talk.sent(), [stop(1)]);
}

#[test]
fn the_hint_is_there_during_a_turn_only() {
    let rest = "ret send · S-tab edits unasked · A-ret new line · @ file";
    let mut talk = Talk::started();
    assert_eq!(talk.hints_now(), rest);
    talk.event(piece(1, "a"));
    assert_eq!(
        talk.hints_now(),
        "C-c stop · ret send · A-ret new line · @ file"
    );
    talk.keys("C-c");
    assert!(!talk.hints_now().contains("C-c"));
    talk.event(Event::End(End::Stopped));
    assert_eq!(talk.hints_now(), rest);
}

#[test]
fn the_list_keeps_up_with_the_tasks() {
    let mut talk = Talk::with_tasks();
    talk.command("exp_agents_tasks");
    assert_eq!(talk.title(), "What Claude runs in the background");
    assert_eq!(
        talk.listed(),
        listed(&[("Serve it", "0:06"), ("Watch it", "0:03")])
    );
    let next = talk.editor.activity_deadline(talk.now);
    assert!(next.is_some_and(|next| next <= talk.now + Duration::from_secs(1)));
    talk.later(60);
    assert_eq!(
        talk.listed(),
        listed(&[("Serve it", "1:06"), ("Watch it", "1:03")])
    );
    talk.after(0, tasks(&["b", "c"]));
    talk.requests();
    assert_eq!(
        talk.listed(),
        listed(&[("Watch it", "1:03"), ("What c does", "0:00")])
    );
    talk.after(0, tasks(&[]));
    talk.requests();
    assert_eq!(talk.listed(), []);
    assert_eq!(talk.title(), "Claude runs nothing in the background");
    talk.keys("A-d");
    assert_eq!(talk.asks_to_stop(), None);
}

#[test]
fn without_tasks_no_list_opens() {
    let mut talk = Talk::new();
    talk.command("exp_agents_tasks");
    assert_eq!(talk.editor.message(), Some("no conversation is open"));
    let mut talk = Talk::started();
    let ambient = Task {
        ambient: true,
        ..task("w")
    };
    talk.event(Event::Tasks(vec![ambient]));
    talk.command("exp_agents_tasks");
    assert_eq!(
        talk.editor.message(),
        Some("Claude runs nothing in the background")
    );
    assert!(talk.editor.picker().is_none());
}

#[test]
fn starts_alone_are_listed_in_their_order() {
    let mut talk = Talk::started();
    for id in ["b", "a", "c"] {
        talk.after(
            1,
            Event::Background {
                task: task(id),
                call: None,
            },
        );
    }
    talk.after(0, stopped("a"));
    talk.command("exp_agents_tasks");
    assert_eq!(
        talk.listed(),
        listed(&[("What b does", "0:02"), ("What c does", "0:00")])
    );
}

#[test]
fn a_yes_stops_the_task_chosen() {
    let mut talk = Talk::with_tasks();
    for no in ["n", "esc", "x"] {
        talk.command("exp_agents_tasks");
        talk.keys("down A-d");
        assert_eq!(
            talk.asks_to_stop().as_deref(),
            Some("stop Watch it? y yes, n no ")
        );
        talk.keys(no);
        assert_eq!(
            (talk.asks_to_stop(), talk.sent()),
            (None, nothing()),
            "{no}"
        );
    }
    talk.command("exp_agents_tasks");
    talk.keys("down A-d y");
    assert_eq!(talk.sent(), [glyph_agent::stop_task("glyph-task-1-b", "b")]);
    assert!(
        talk.said()
            .contains("- Watch it · started in the background")
    );
    talk.after(0, stopped("b"));
    talk.after(0, tasks(&["a"]));
    talk.after(
        0,
        Event::Answered {
            id: "glyph-task-1-b".to_owned(),
            error: None,
        },
    );
    assert!(talk.said().contains("- Watch it · stopped"));
    assert!(
        talk.said()
            .contains("- Serve it · started in the background")
    );
    assert_eq!(talk.later(0), "ready · 1 in background");
}

#[test]
fn a_task_that_ends_while_it_is_asked_about_is_not_stopped() {
    let mut talk = Talk::with_tasks();
    talk.command("exp_agents_tasks");
    talk.keys("A-d");
    talk.after(0, tasks(&["b"]));
    talk.keys("y");
    assert_eq!(talk.sent(), nothing());
    assert_eq!(talk.editor.message(), Some("it has ended already"));
}

#[test]
fn a_task_not_stopped_says_why() {
    let mut talk = Talk::with_tasks();
    talk.command("exp_agents_tasks");
    talk.keys("A-d y");
    talk.event(Event::Answered {
        id: "glyph-task-1-a".to_owned(),
        error: Some("busy".to_owned()),
    });
    assert_eq!(
        talk.editor.message(),
        Some("Serve it was not stopped: busy")
    );
    assert!(
        talk.said()
            .contains("- Serve it · started in the background")
    );
}

#[test]
fn a_task_chosen_shows_its_row() {
    let mut talk = Talk::with_tasks();
    talk.command("exp_agents_tasks");
    talk.keys("down ret");
    let conversation = talk.view("Claude");
    assert_eq!(talk.editor.focused(), conversation);
    assert_eq!(talk.editor.mode(), Mode::Normal);
    let text = talk.said();
    let view = talk
        .editor
        .view(conversation)
        .unwrap_or_else(|err| panic!("{err}"));
    let head = view.selection().primary().from();
    let line = text.chars().take(head).filter(|&c| c == '\n').count();
    assert_eq!(
        text.lines().nth(line),
        Some("- Watch it · started in the background")
    );
}

#[test]
fn a_task_without_a_row_leads_to_the_conversation() {
    let mut talk = Talk::started();
    talk.event(tasks(&["c"]));
    talk.command("exp_agents_tasks");
    talk.keys("ret");
    assert_eq!(
        talk.editor.message(),
        Some("the conversation has no row for it")
    );
    assert_eq!(talk.editor.focused(), talk.view("prompt to Claude"));
}

#[test]
fn the_list_is_of_the_conversation_it_was_opened_in() {
    let mut talk = Talk::with_tasks();
    talk.keys("o n e ret");
    talk.command("exp_agents_tasks");
    let kind = talk.editor.picker().map(|picker| picker.kind().clone());
    assert_eq!(kind, Some(PickerKind::AgentTasks { conversation: 1 }));
    talk.keys("esc");
    talk.another();
    talk.command("exp_agents_tasks");
    assert!(talk.editor.picker().is_none());
    assert_eq!(
        talk.editor.message(),
        Some("Claude runs nothing in the background")
    );
}

#[test]
fn a_helper_in_the_background_is_not_marked_stopped_with_the_turn() {
    let mut talk = Talk::started();
    let helper = Action::Other {
        name: "Agent".to_owned(),
        input: r#"{"description":"Find it","prompt":"p"}"#.to_owned(),
    };
    talk.after(0, call("h", helper));
    talk.after(0, tasks(&["h"]));
    talk.after(
        0,
        Event::Background {
            task: task("h"),
            call: Some("h".to_owned()),
        },
    );
    talk.after(0, result("h", "started", false));
    talk.after(0, helper_call("i", bash("make", "Make it"), Some("h")));
    talk.keys("C-c");
    talk.after(0, result("i", "broken", true));
    assert!(
        talk.said().contains("- Make it · failed"),
        "{}",
        talk.said()
    );
}

#[test]
fn a_task_stopped_as_recorded() {
    let mut talk = Talk::started();
    for event in Reader::new().feed(STOPPED.as_bytes()) {
        talk.after(1, event);
    }
    let said = talk.said();
    assert!(said.contains("- run `sleep 100` · stopped"), "{said}");
    assert!(
        said.contains("- run `sleep 101` · started in the background"),
        "{said}"
    );
    assert!(
        said.contains("- helper agent: Run sleep 90 then reply · 1 call · stopped"),
        "{said}"
    );
    assert_eq!(talk.later(0), "ready · 1 in background");
}

#[test]
fn a_turn_stopped_as_recorded_spares_the_background() {
    let mut talk = Talk::started();
    for event in Reader::new().feed(SPARED.as_bytes()) {
        talk.after(1, event);
    }
    let said = talk.said();
    assert_eq!(
        said.matches("started in the background").count(),
        3,
        "{said}"
    );
    assert!(
        said.contains("- Sleep 40 seconds in foreground · "),
        "{said}"
    );
    assert!(
        said.contains("- Sleep for 90 seconds in foreground · running"),
        "{said}"
    );
    assert_eq!(talk.later(0), "ready · 3 in background");
}
