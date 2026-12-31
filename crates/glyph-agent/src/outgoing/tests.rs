use super::*;
use crate::{Event, Reader};

macro_rules! session {
    ($name:literal) => {
        (
            include_str!(concat!("../../tests/fixtures/", $name, ".in.jsonl")),
            include_str!(concat!("../../tests/fixtures/", $name, ".out.jsonl")),
        )
    };
}

fn parsed(line: &[u8]) -> Value {
    let first_break = line.iter().position(|&byte| byte == b'\n');
    assert_eq!(first_break, Some(line.len() - 1));
    serde_json::from_slice(line).unwrap_or_default()
}

fn recorded(sent: &str) -> Vec<Value> {
    sent.lines()
        .map(|line| serde_json::from_str(line).unwrap_or_default())
        .collect()
}

/// The ids and calls of what waits for an answer, in order.
fn waiting(session: &str) -> Vec<(String, String)> {
    Reader::new()
        .feed(session.as_bytes())
        .into_iter()
        .filter_map(|event| match event {
            Event::Question(question) => Some((question.id, question.call)),
            Event::Plan(plan) => Some((plan.id, plan.call)),
            _ => None,
        })
        .collect()
}

#[test]
fn prompts_and_a_yes_as_recorded() {
    let edit = "In colors.txt change the word blue to green with the Edit tool. Then say done.";
    let run = "Run exactly this shell command once and tell me its exit code: ls missing.txt && touch never.txt";
    for ((sent, received), text) in [
        (session!("edit"), edit),
        (session!("edit-whole"), edit),
        (session!("failure"), run),
    ] {
        let (id, call) = &waiting(received)[0];
        assert_eq!(
            [parsed(&prompt(text)), parsed(&allow(id, call))],
            recorded(sent)[..]
        );
    }
}

#[test]
fn a_no_as_recorded() {
    let (sent, received) = session!("shell");
    let (id, call) = &waiting(received)[1];
    assert_eq!(
        parsed(&deny(id, call, "Do not make new files.")),
        recorded(sent)[3]
    );
}

#[test]
fn an_answered_plan_as_recorded() {
    let (sent, received) = session!("plan");
    let waiting = waiting(received);
    let sent = recorded(sent);
    assert_eq!(
        parsed(&deny(
            &waiting[0].0,
            &waiting[0].1,
            "Put yellow on the first line."
        )),
        sent[1]
    );
    assert_eq!(parsed(&allow(&waiting[1].0, &waiting[1].1)), sent[2]);
}

#[test]
fn an_interrupt_as_recorded() {
    let (sent, _) = session!("interrupt");
    assert_eq!(parsed(&interrupt("glyph-1")), recorded(sent)[2]);
}

#[test]
fn stops_as_recorded() {
    let (sent, _) = session!("interrupt-spare");
    assert_eq!(parsed(&stop_turn("glyph-1")), recorded(sent)[2]);
    let (sent, _) = session!("stop-task");
    let asked = [("glyph-task-1", "task_1"), ("glyph-task-2", "task_3")];
    assert_eq!(
        asked.map(|(id, task)| parsed(&stop_task(id, task))),
        recorded(sent)[1..3]
    );
}

#[test]
fn modes_as_recorded() {
    let (sent, _) = session!("mode");
    let told = [("glyph-mode-1", Mode::Plan), ("glyph-mode-2", Mode::Ask)];
    assert_eq!(
        told.map(|(id, mode)| parsed(&set_mode(id, &mode))),
        recorded(sent)[..]
    );
}

#[test]
fn every_mode_is_told_as_it_is_read() {
    for mode in [
        Mode::Ask,
        Mode::Edit,
        Mode::Auto,
        Mode::Plan,
        Mode::Refuse,
        Mode::Everything,
        Mode::Other("news".to_owned()),
    ] {
        let told = parsed(&set_mode("m", &mode));
        let status = json!({"type": "system", "subtype": "status",
            "permissionMode": told["request"]["mode"]});
        let read = Reader::new().feed(format!("{status}\n").as_bytes());
        assert_eq!(read, [Event::Mode(mode)]);
    }
}

#[test]
fn a_choice_as_recorded() {
    let (sent, received) = session!("choice");
    let choice = Reader::new()
        .feed(received.as_bytes())
        .into_iter()
        .find_map(|event| match event {
            Event::Choice(choice) => Some(choice),
            _ => None,
        });
    let Some(choice) = choice else {
        panic!("no choice recorded");
    };
    let mut answers = vec![
        vec!["Red (Recommended)".to_owned()],
        vec!["Light".to_owned(), "Medium".to_owned()],
    ];
    assert_eq!(parsed(&choose(&choice, &answers)), recorded(sent)[1]);

    answers[0].clear();
    assert_eq!(
        parsed(&choose(&choice, &answers))["response"]["response"]["updatedInput"]["answers"],
        json!({"Which shades do you like?": "Light, Medium"})
    );
}

#[test]
fn a_refused_request() {
    assert_eq!(
        parsed(&refuse("r", "not known")),
        json!({"type": "control_response",
            "response": {"subtype": "error", "request_id": "r", "error": "not known"}})
    );
}

#[test]
fn a_prompt_of_several_lines_is_one_line() {
    assert_eq!(
        parsed(&prompt("a\n\"b\"\r\né"))["message"]["content"],
        "a\n\"b\"\r\né"
    );
}

#[test]
fn what_is_asked_about_usage_as_recorded() {
    let (sent, _) = session!("usage");
    assert_eq!(
        [
            parsed(&login("1")),
            parsed(&usage("limits", false)),
            parsed(&usage("causes", true))
        ],
        recorded(sent).as_slice()
    );
    let (sent, _) = session!("context");
    assert_eq!([parsed(&context("1"))], recorded(sent).as_slice());
}

#[test]
fn what_is_asked_about_commands_as_recorded() {
    let (sent, _) = session!("commands");
    let told = [commands("1"), prompt("/clear"), prompt("/help")];
    assert_eq!(told.map(|line| parsed(&line)), recorded(sent)[..3]);
}

fn rule(tool: &str, calls: Option<&str>) -> Rule {
    Rule {
        tool: tool.to_owned(),
        calls: calls.map(ToOwned::to_owned),
    }
}

#[test]
fn rules_taken_as_recorded() {
    for ((sent, received), calls, keep) in [
        (session!("rule"), "mkdir blue *", Keep::Process),
        (session!("rule-kept"), "touch red.txt", Keep::Own),
    ] {
        let (id, call) = &waiting(received)[0];
        let rules = [rule("Bash", Some(calls))];
        assert_eq!(
            parsed(&allow_from_now_on(id, call, &rules, keep)),
            recorded(sent)[1]
        );
    }
}

#[test]
fn a_rule_for_every_call_shared_with_the_project() {
    let answer = parsed(&allow_from_now_on(
        "r",
        "t",
        &[rule("WebFetch", None)],
        Keep::Shared,
    ));
    let update = &answer["response"]["response"]["updatedPermissions"][0];
    assert_eq!(update["rules"], json!([{"toolName": "WebFetch"}]));
    assert_eq!(update["destination"], "projectSettings");
}

#[test]
fn a_new_process_is_given_only_rules_that_stay_whole() {
    assert_eq!(allowed_tools(&[]), None);
    let cut = [
        rule("Bash", Some("echo (a)")),
        rule("Bash", Some("echo a, b")),
        rule("Bash", Some("ls \\*")),
        rule("Bash", Some("ls\nrm *")),
        rule("Bash", Some(" ")),
        rule("Bash Edit", None),
        rule("", None),
    ];
    assert_eq!(allowed_tools(&cut), None);
    let whole = [
        rule("Bash", Some("mkdir blue *")),
        rule("Bash", Some("echo (a)")),
        rule("mcp__a__b-c", None),
    ];
    assert_eq!(
        allowed_tools(&whole).as_deref(),
        Some("Bash(mkdir blue *),mcp__a__b-c")
    );
}
