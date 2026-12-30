#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::Case;
use glyph_agent::{Action, End, Event, Part, Question, Text, ToolCall};
use glyph_config::{EXPERIMENTS, Experiments};
use glyph_editor::Invocation;
use insta::assert_snapshot;

const SIZE: (f32, f32) = (560.0, 460.0);

/// A conversation in `/w/net`, in a trusted folder with `trusted`.
fn conversation(trusted: bool) -> Case {
    let mut case = Case::sized("", None, SIZE).wrapped();
    case.editor.set_soft_wrap(false);
    let mut experiments = Experiments::none(EXPERIMENTS);
    experiments.set("agents", true);
    case.editor.set_experiments(experiments);
    let root = PathBuf::from("/w/net");
    case.editor.set_directories(root.clone(), root);
    case.editor
        .run("exp_agents_new", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    case.editor.agent_trust(Path::new("/w/net"), trusted);
    case.resize();
    case
}

fn events(case: &mut Case, events: Vec<Event>) {
    let now = Instant::now() + Duration::from_secs(5);
    case.editor.agent_events(1, events, now);
}

fn edit() -> Action {
    Action::Edit {
        path: "/w/net/src/net.rs".to_owned(),
        old: "let tries = 3;\nsend(tries);".to_owned(),
        new: "let tries = config.retry;\nsend(tries);".to_owned(),
        all: false,
    }
}

fn answered() -> Vec<Event> {
    vec![
        Event::ToolCall(ToolCall {
            id: "a".to_owned(),
            action: Action::Read {
                path: "/w/net/src/net.rs".to_owned(),
            },
            parent: None,
        }),
        Event::ToolCall(ToolCall {
            id: "b".to_owned(),
            action: edit(),
            parent: None,
        }),
        Event::Text(Text {
            block: 1,
            part: Part::Whole(
                "The count comes from the settings now, three when none is given.".to_owned(),
            ),
            parent: None,
        }),
        Event::End(End::Done),
    ]
}

fn type_text(case: &mut Case, text: &str) {
    case.editor
        .insert_text(text, Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
}

#[test]
fn the_folder_is_asked_about_before_the_start() {
    assert_snapshot!(conversation(false).snapshot(true));
}

#[test]
fn a_conversation_with_the_prompt_below() {
    let mut case = conversation(true);
    type_text(&mut case, "Read the retry count from the settings.");
    let mut case = case.keys("ret");
    events(&mut case, answered());
    type_text(&mut case, "And test it");
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn a_question_shows_the_whole_change() {
    let mut case = conversation(true);
    let question = Event::Question(Question {
        id: "q".to_owned(),
        call: "b".to_owned(),
        action: edit(),
        reason: None,
        path: None,
        careful: false,
    });
    events(&mut case, vec![question]);
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn a_long_command_wraps_with_wrapping_off() {
    let mut case = conversation(true);
    let command = format!("echo {}; rm -rf build", "word ".repeat(30));
    let question = Event::Question(Question {
        id: "q".to_owned(),
        call: "b".to_owned(),
        action: Action::Command {
            command,
            note: None,
            background: false,
            unsandboxed: true,
            more: Vec::new(),
        },
        reason: None,
        path: None,
        careful: false,
    });
    events(&mut case, vec![question]);
    assert_snapshot!(case.snapshot(true));
}
