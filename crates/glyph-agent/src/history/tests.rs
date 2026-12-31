use super::*;
use crate::event::{Action, Part, Text, ToolCall};

fn read(lines: &str) -> (Vec<Past>, History) {
    let mut history = History::new();
    let past = lines
        .lines()
        .flat_map(|line| history.line(line.as_bytes()))
        .collect();
    (past, history)
}

fn prompt(text: &str) -> Past {
    Past::Prompt(text.to_owned())
}

fn said(past: &Past) -> Option<&str> {
    match past {
        Past::Said(Event::Text(Text {
            part: Part::Whole(text),
            ..
        })) => Some(text),
        _ => None,
    }
}

#[test]
fn a_command_cut_off_by_a_crash_has_no_known_end() {
    let (past, history) = read(include_str!("../../tests/fixtures/kept-crash.jsonl"));
    assert!(!history.in_terminal());
    assert_eq!(history.folder(), Some("/w"));
    let [
        first,
        Past::Said(Event::ToolCall(ToolCall {
            id,
            action: Action::Command { command, .. },
            ..
        })),
        Past::Lost(lost),
        second,
        answer,
    ] = past.as_slice()
    else {
        panic!("{past:#?}");
    };
    assert_eq!(id, lost);
    assert_eq!(command, "sleep 6; echo blue >> a.txt");
    assert!(matches!(first, Past::Prompt(text) if text.starts_with("Run exactly")));
    assert!(matches!(second, Past::Prompt(text) if text.starts_with("Without")));
    assert!(said(answer).is_some_and(|text| text.starts_with("I can't tell")));
}

#[test]
fn a_conversation_from_the_terminal_is_told_apart() {
    let (past, history) = read(include_str!("../../tests/fixtures/kept-terminal.jsonl"));
    assert!(history.in_terminal());
    assert_eq!(
        past.first(),
        Some(&prompt("Remember the word HERON. Answer only with OK."))
    );
    let answers: Vec<&str> = past.iter().filter_map(said).collect();
    assert_eq!(answers, ["OK", "HERON"]);
}

fn user(content: &str, more: &str) -> String {
    format!(r#"{{"type":"user","message":{{"role":"user","content":{content}}}{more}}}"#)
}

#[test]
fn only_what_was_typed_is_a_prompt() {
    let lines = [
        user(r#""<command-name>/clear</command-name>""#, ""),
        user(r#""a note""#, r#","isMeta":true"#),
        user(r#""a summary""#, r#","isCompactSummary":true"#),
        user(r#""for a helper""#, r#","isSidechain":true"#),
        user(
            r#"[{"type":"text","text":"<system-reminder>x</system-reminder>"},{"type":"text","text":"real"}]"#,
            "",
        ),
        user(r#"[{"type":"image"}]"#, ""),
        user(r#""  ""#, ""),
        user(
            r#"[{"type":"text","text":"[Request interrupted by user for tool use]"}]"#,
            "",
        ),
    ];
    assert_eq!(read(&lines.join("\n")).0, [prompt("real"), Past::Stopped]);
}

#[test]
fn what_is_not_known_is_passed_over() {
    let lines = [
        "nonsense",
        "{}",
        "[]",
        r#"{"type":"user"}"#,
        r#"{"type":"user","message":7}"#,
        r#"{"type":"assistant","message":{"content":"x"}}"#,
        r#"{"type":"new-kind","message":{"content":"x"}}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"new"},{"type":"text","text":"still"}]}}"#,
    ];
    let (past, _) = read(&lines.join("\n"));
    assert_eq!(past.iter().filter_map(said).collect::<Vec<_>>(), ["still"]);
    assert_eq!(past.len(), 1);
}

#[test]
fn a_made_up_text_is_shown_only_for_an_error() {
    let line = |error: &str| {
        format!(
            r#"{{"type":"assistant","message":{{"model":"<synthetic>","content":[{{"type":"text","text":"made up"}}]}}{error}}}"#
        )
    };
    assert_eq!(read(&line("")).0, []);
    let (past, mut history) = read(&line(r#","error":"rate_limit""#));
    assert_eq!(said(&past[0]), Some("made up"));
    assert_eq!(history.line(line("").as_bytes()), []);
}
