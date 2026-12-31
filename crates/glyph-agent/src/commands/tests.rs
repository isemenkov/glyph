use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::{End, FailureKind, Part, Reader, Step};

const COMMANDS: &str = include_str!("../../tests/fixtures/commands.out.jsonl");

fn commands(stream: &str) -> Vec<SlashCommand> {
    let mut events = Reader::new().feed(format!("{stream}\n").as_bytes());
    assert_eq!(events.len(), 1, "{events:?}");
    match events.remove(0) {
        Event::Commands(commands) => commands,
        other => panic!("{other:?}"),
    }
}

fn answer(response: &Value) -> String {
    json!({"type": "control_response", "response": {"subtype": "success",
        "request_id": "glyph-commands-1", "response": response}})
    .to_string()
}

#[test]
fn the_commands_as_recorded() {
    let first = COMMANDS.lines().next().unwrap_or_default();
    let commands = commands(first);
    let names: Vec<&str> = commands
        .iter()
        .map(|command| command.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "compact",
            "clear",
            "usage",
            "code-review",
            "context",
            "model",
            "__remote-workflow",
            "ops:go"
        ]
    );
    assert_eq!(
        commands[3],
        SlashCommand {
            name: "code-review".to_owned(),
            description: "Review the current diff for correctness bugs".to_owned(),
            short: "Review the current diff or a PR for bugs".to_owned(),
            takes: Some("[low|medium|high] [<path>]".to_owned()),
            aliases: vec!["review".to_owned()],
            builtin: true,
        }
    );
    assert_eq!(commands[4].takes, None);
    assert_eq!(commands[4].short, commands[4].description);
    assert!(!commands[7].builtin);
}

#[test]
fn a_session_with_commands() {
    let events = Reader::new().feed(COMMANDS.as_bytes());
    assert_eq!(events[1], Event::Reset);
    let said: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            Event::Text(text) => match &text.part {
                Part::Whole(text) => Some(text.as_str()),
                Part::Piece(_) => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(
        said,
        [
            "/help isn't available in this environment.",
            "## Context Usage",
            "Not enough messages to compact."
        ]
    );
    let sessions: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            Event::Started(session) => Some(session.id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(sessions.len(), 5);
    let reset: Value = serde_json::from_str(COMMANDS.lines().nth(1).unwrap_or_default())
        .unwrap_or_else(|err| panic!("{err}"));
    assert!(sessions.iter().all(|id| reset["session_id"] != *id));
    assert!(events.contains(&Event::Step(Step::Compacts)));
    let ends: Vec<&End> = events
        .iter()
        .filter_map(|event| match event {
            Event::End(end) => Some(end),
            _ => None,
        })
        .collect();
    assert_eq!(ends[..4], [&End::Done; 4]);
    assert!(matches!(
        ends[4],
        End::Failed {
            kind: FailureKind::Login,
            ..
        }
    ));
}

#[test]
fn a_command_needs_its_name_only() {
    let read = commands(&answer(&json!({"commands": [
        {"name": "a"},
        {"name": "b", "description": null, "aliases": null, "argumentHint": " ", "builtin": null},
        {"description": "no name"},
        {"name": 7},
        {"name": ""},
        {"name": "two\nlines"},
        "c",
        {"name": "d (MCP)", "aliases": ["e", "", "f\u{1b}"], "menuDescription": ""},
    ]})));
    let named = |name: &str| SlashCommand {
        name: name.to_owned(),
        ..SlashCommand::default()
    };
    assert_eq!(
        read,
        [
            named("a"),
            named("b"),
            SlashCommand {
                aliases: vec!["e".to_owned()],
                ..named("d (MCP)")
            }
        ]
    );
}

#[test]
fn an_answer_that_cannot_be_read_names_none() {
    for response in [
        json!(null),
        json!(7),
        json!({}),
        json!({"commands": 7}),
        json!({"commands": null}),
    ] {
        assert_eq!(commands(&answer(&response)), [], "{response}");
    }
    let error = json!({"type": "control_response", "response": {"subtype": "error",
        "request_id": "glyph-commands-1", "error": "not now"}});
    assert_eq!(commands(&error.to_string()), []);
}

#[test]
fn a_changed_list_is_told_too() {
    let changed = json!({"type": "system", "subtype": "commands_changed",
        "commands": [{"name": "tidy", "description": "Tidy up", "argumentHint": ""}]});
    let read = commands(&changed.to_string());
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].name, "tidy");
}

proptest! {
    #[test]
    fn any_split_gives_the_same(at in 0..COMMANDS.len()) {
        let mut reader = Reader::new();
        let mut events = reader.feed(&COMMANDS.as_bytes()[..at]);
        events.extend(reader.feed(&COMMANDS.as_bytes()[at..]));
        prop_assert_eq!(events, Reader::new().feed(COMMANDS.as_bytes()));
    }
}
