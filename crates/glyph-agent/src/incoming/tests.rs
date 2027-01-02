use proptest::prelude::*;
use serde_json::json;

use super::*;
use crate::lines::MAX_LINE;

const TEXT: &str = include_str!("../../tests/fixtures/text.out.jsonl");
const EDIT: &str = include_str!("../../tests/fixtures/edit.out.jsonl");
const EDIT_WHOLE: &str = include_str!("../../tests/fixtures/edit-whole.out.jsonl");
const SHELL: &str = include_str!("../../tests/fixtures/shell.out.jsonl");
const FAILURE: &str = include_str!("../../tests/fixtures/failure.out.jsonl");
const INTERRUPT: &str = include_str!("../../tests/fixtures/interrupt.out.jsonl");
const BACKGROUND: &str = include_str!("../../tests/fixtures/background.out.jsonl");
const BACKGROUND_ASKS: &str = include_str!("../../tests/fixtures/background-asks.out.jsonl");
const STOP_TASK: &str = include_str!("../../tests/fixtures/stop-task.out.jsonl");
const INTERRUPT_SPARE: &str = include_str!("../../tests/fixtures/interrupt-spare.out.jsonl");
const RULE: &str = include_str!("../../tests/fixtures/rule.out.jsonl");
const RULE_KEPT: &str = include_str!("../../tests/fixtures/rule-kept.out.jsonl");
const PLANNED: &str = include_str!("../../tests/fixtures/plan.out.jsonl");
const CHOSEN: &str = include_str!("../../tests/fixtures/choice.out.jsonl");
const LOGIN_NONE: &str = include_str!("../../tests/fixtures/login-none.out.jsonl");
const LOGIN_WRONG_KEY: &str = include_str!("../../tests/fixtures/login-wrong-key.out.jsonl");
const USAGE: &str = include_str!("../../tests/fixtures/usage.out.jsonl");
const CONTEXT: &str = include_str!("../../tests/fixtures/context.out.jsonl");
const FILE: &str = "/work/colors/colors.txt";
const PLAN_FILE: &str = "/home/user/.claude/plans/plan.md";

fn read_all(stream: &str) -> Vec<Event> {
    let mut reader = Reader::new();
    let mut events = reader.feed(stream.as_bytes());
    events.extend(reader.finish());
    events
}

/// The events but for the steps and the changes of files, which have tests
/// of their own.
fn read(stream: &str) -> Vec<Event> {
    let mut events = read_all(stream);
    events.retain(|event| !matches!(event, Event::Step(_)));
    for event in &mut events {
        if let Event::ToolResult(result) = event {
            result.changes = None;
        }
    }
    events
}

fn steps(stream: &str) -> Vec<Step> {
    let steps = read_all(stream).into_iter();
    steps
        .filter_map(|event| match event {
            Event::Step(step) => Some(step),
            _ => None,
        })
        .collect()
}

fn one(message: &Value) -> Event {
    let mut events = read(&message.to_string());
    assert_eq!(events.len(), 1, "{events:?}");
    events.remove(0)
}

fn recorded_id(number: u32) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn started(mode: Mode) -> Event {
    Event::Started(Session {
        id: recorded_id(1),
        model: "claude-haiku-5-5".to_owned(),
        folder: "/work/colors".to_owned(),
        version: "2.1.358".to_owned(),
        mode,
    })
}

fn text(block: u64, part: Part) -> Event {
    Event::Text(Text {
        block,
        part,
        parent: None,
    })
}

fn piece(block: u64, piece: &str) -> Event {
    text(block, Part::Piece(piece.to_owned()))
}

fn whole(block: u64, whole: &str) -> Event {
    text(block, Part::Whole(whole.to_owned()))
}

fn call(id: &str, action: Action) -> Event {
    Event::ToolCall(ToolCall {
        id: id.to_owned(),
        action,
        parent: None,
    })
}

fn result(call: &str, text: &str, failed: bool) -> Event {
    Event::ToolResult(ToolResult {
        call: call.to_owned(),
        text: text.to_owned(),
        failed,
        changes: None,
        parent: None,
    })
}

fn question(id: u32, call: &str, action: Action, path: Option<&str>) -> Event {
    let calls = match &action {
        Action::Command { command, .. } => match command.strip_suffix(" >> colors.txt") {
            Some(echo) if !echo.contains("&&") => Some(format!("{echo} *")),
            _ if command == "echo pink > other.txt" => Some("echo pink *".to_owned()),
            _ => Some(command.clone()),
        },
        _ => None,
    };
    let keeps = calls.is_some().then_some(Keep::Own);
    let rules = calls.map(|calls| rule("Bash", Some(&calls)));
    Event::Question(Question {
        id: recorded_id(id),
        call: call.to_owned(),
        action,
        reason: None,
        path: path.map(ToOwned::to_owned),
        careful: false,
        rules: rules.into_iter().collect(),
        keeps,
    })
}

fn command(command: &str, note: &str) -> Action {
    Action::Command {
        command: command.to_owned(),
        note: Some(note.to_owned()),
        background: false,
        unsandboxed: false,
        more: Vec::new(),
    }
}

fn read_colors() -> Action {
    Action::Read {
        path: FILE.to_owned(),
    }
}

fn blue_to_green() -> Action {
    Action::Edit {
        path: FILE.to_owned(),
        old: "blue".to_owned(),
        new: "green".to_owned(),
        all: false,
    }
}

fn window(span: Span) -> Window {
    Window {
        span,
        used: Some(0.25),
        resets: Some(1_800_000_000),
        state: Some(LimitState::Allowed),
    }
}

fn recorded_limits() -> Event {
    Event::Limits(Limits {
        state: LimitState::Allowed,
        windows: vec![window(Span::FiveHours), window(Span::Week)],
        extra: false,
    })
}

fn failed(kind: FailureKind, message: &str) -> Event {
    Event::End(End::Failed {
        kind,
        message: message.to_owned(),
    })
}

fn malformed(event: &Event) -> (&str, Option<&str>) {
    match event {
        Event::Malformed {
            reason, request, ..
        } => (reason, request.as_deref()),
        event => panic!("{event:?}"),
    }
}

#[test]
fn a_session_of_text_in_pieces() {
    assert_eq!(
        read(TEXT),
        vec![
            started(Mode::Ask),
            piece(0, "Hello there"),
            piece(0, ", fri"),
            piece(0, "end"),
            piece(0, "ly human"),
            piece(0, "!"),
            whole(0, "Hello there, friendly human!"),
            recorded_limits(),
            Event::End(End::Done),
            started(Mode::Ask),
            piece(1, "Red\nBl"),
            piece(1, "ue\nGreen"),
            whole(1, "Red\nBlue\nGreen"),
            Event::End(End::Done),
        ]
    );
}

const UPDATED: &str = "The file /work/colors/colors.txt has been updated successfully. (file state is current in your context — no need to Read it back)";

#[test]
fn a_session_with_an_edit_in_pieces() {
    assert_eq!(
        read(EDIT),
        vec![
            started(Mode::Ask),
            call("toolu_1", read_colors()),
            recorded_limits(),
            result("toolu_1", "1\tblue\n2\twhite\n3\t", false),
            call("toolu_2", blue_to_green()),
            question(39, "toolu_2", blue_to_green(), None),
            recorded_limits(),
            result("toolu_2", UPDATED, false),
            piece(0, "Done."),
            whole(0, "Done."),
            Event::End(End::Done),
        ]
    );
}

#[test]
fn a_session_with_an_edit_in_whole_messages() {
    assert_eq!(
        read(EDIT_WHOLE),
        vec![
            started(Mode::Ask),
            call("toolu_1", read_colors()),
            recorded_limits(),
            result("toolu_1", "1\tblue\n2\twhite\n3\t", false),
            call("toolu_2", blue_to_green()),
            question(8, "toolu_2", blue_to_green(), None),
            result("toolu_2", UPDATED, false),
            whole(0, "Done."),
            Event::End(End::Done),
        ]
    );
}

#[test]
fn a_session_with_a_command_run_and_one_refused() {
    let red = command("echo red >> colors.txt", "Append \"red\" to colors.txt");
    let pink = command(
        "echo pink > other.txt",
        "Write \"pink\" to other.txt, overwriting it",
    );
    let events = read(SHELL);
    let expected = [
        started(Mode::Ask),
        call("toolu_1", red.clone()),
        question(4, "toolu_1", red, Some(FILE)),
        recorded_limits(),
        result("toolu_1", "", false),
        whole(
            0,
            "I ran `echo red >> colors.txt`. It completed with no output, so \"red\" should now be appended as a new line at the end of `colors.txt` in the working directory.",
        ),
        Event::End(End::Done),
        started(Mode::Ask),
        call("toolu_2", pink.clone()),
        question(11, "toolu_2", pink, Some("/work/colors/other.txt")),
        result("toolu_2", "Do not make new files.", true),
    ];
    assert_eq!(events[..expected.len()], expected);
    match &events[expected.len()..] {
        [
            Event::Text(Text {
                block: 1,
                part: Part::Whole(text),
                parent: None,
            }),
            Event::End(End::Done),
        ] => assert!(text.starts_with("The command didn't run."), "{text}"),
        rest => panic!("{rest:?}"),
    }
}

#[test]
fn a_session_with_a_command_that_fails() {
    let ls = command(
        "ls missing.txt && touch never.txt",
        "Run the specified ls and touch command once",
    );
    assert_eq!(
        read(FAILURE),
        vec![
            started(Mode::Ask),
            call("toolu_1", ls.clone()),
            question(4, "toolu_1", ls, Some("/work/colors/never.txt")),
            recorded_limits(),
            result(
                "toolu_1",
                "Exit code 2\nls: cannot access 'missing.txt': No such file or directory",
                true
            ),
            whole(
                0,
                "The command exited with code **2**. `ls missing.txt` failed because the file doesn't exist, so the `&&` short-circuited and `touch never.txt` never ran."
            ),
            Event::End(End::Done),
        ]
    );
}

#[test]
fn a_session_that_is_interrupted() {
    let sleep = command(
        "sleep 40 && touch late.txt",
        "Sleep 40 seconds then create late.txt",
    );
    let mut events = read(INTERRUPT);
    match events.remove(5) {
        Event::ToolResult(result) => {
            assert_eq!(result.call, "toolu_1");
            assert!(result.failed);
            assert!(result.text.contains("stopped while running"));
        }
        event => panic!("{event:?}"),
    }
    assert_eq!(
        events,
        vec![
            started(Mode::Ask),
            call("toolu_1", sleep.clone()),
            question(15, "toolu_1", sleep, Some("/work/colors/late.txt")),
            recorded_limits(),
            Event::Answered {
                id: "glyph-1".to_owned(),
                error: None
            },
            Event::End(End::Stopped),
            started(Mode::Ask),
            piece(0, "ok"),
            whole(0, "ok"),
            Event::End(End::Done),
        ]
    );
}

const FIRST_PLAN: &str = "**Context:** add yellow to `colors.txt`, which lists `blue` and `white`, one per line.\n**Change:** append the line `yellow` to the end of `colors.txt`, keeping the trailing newline.\n**Verify:** `cat colors.txt` shows `blue`, `white`, `yellow`.\n";
const SECOND_PLAN: &str = "**Context:** add yellow to `colors.txt`, which lists `blue` and `white`, one per line.\n**Change:** insert `yellow` as the first line of `colors.txt`, above `blue`, keeping the trailing newline.\n**Verify:** `cat colors.txt` shows `yellow`, `blue`, `white`.\n";

#[test]
fn a_session_with_a_plan_refused_and_one_accepted() {
    let write = |text: &str| Action::Write {
        path: PLAN_FILE.to_owned(),
        text: text.to_owned(),
    };
    let plan = |id, call: &str, text: &str| {
        Event::Plan(Plan {
            id: recorded_id(id),
            call: call.to_owned(),
            text: text.to_owned(),
            more: Vec::new(),
        })
    };
    let written = "(file state is current in your context — no need to Read it back)";
    let insert = command(
        "sed -i '1i yellow' colors.txt && cat -A colors.txt",
        "Insert yellow as first line of colors.txt and show result",
    );
    assert_eq!(
        read(PLANNED),
        vec![
            started(Mode::Plan),
            call(
                "toolu_1",
                command(
                    "cat -A colors.txt; git log --oneline | head -5",
                    "Show file contents and recent commits"
                )
            ),
            recorded_limits(),
            result(
                "toolu_1",
                "blue$\nwhite$\nfatal: your current branch 'master' does not have any commits yet",
                false
            ),
            call("toolu_2", write(FIRST_PLAN)),
            result(
                "toolu_2",
                &format!("File created successfully at: {PLAN_FILE} {written}"),
                false
            ),
            call(
                "toolu_3",
                Action::Other {
                    name: "ToolSearch".to_owned(),
                    input: "{\"query\":\"select:ExitPlanMode\"}".to_owned()
                }
            ),
            result("toolu_3", "", false),
            plan(11, "toolu_4", FIRST_PLAN),
            result("toolu_4", "Put yellow on the first line.", true),
            call("toolu_5", write(SECOND_PLAN)),
            result(
                "toolu_5",
                &format!("The file {PLAN_FILE} has been updated successfully. {written}"),
                false
            ),
            plan(17, "toolu_6", SECOND_PLAN),
            Event::Mode(Mode::Ask),
            result(
                "toolu_6",
                &format!(
                    "User has approved your plan. You can now start coding. Start with updating your todo list if applicable\n\nYour plan has been saved to: {PLAN_FILE}\nYou can refer back to it if needed during implementation.\n\n## Approved Plan:\n{SECOND_PLAN}"
                ),
                false
            ),
            call("toolu_7", insert.clone()),
            question(24, "toolu_7", insert, Some(FILE)),
            result("toolu_7", "yellow$\nblue$\nwhite$", false),
            whole(
                0,
                "I added `yellow` as the first line of `colors.txt`, above `blue` and `white`. The file now reads `yellow`, `blue`, `white`, each on its own line with a trailing newline."
            ),
            Event::End(End::Done),
        ]
    );
}

#[test]
fn a_plan_carries_what_comes_with_it() {
    let event = one(&json!({"type": "control_request", "request_id": "r",
        "request": {"subtype": "can_use_tool", "tool_name": "ExitPlanMode", "tool_use_id": "t",
            "input": {"plan": "Do it", "planFilePath": PLAN_FILE, "allowed": ["ls"]}}}));
    assert_eq!(
        event,
        Event::Plan(Plan {
            id: "r".to_owned(),
            call: "t".to_owned(),
            text: "Do it".to_owned(),
            more: vec![("allowed".to_owned(), "[\"ls\"]".to_owned())],
        })
    );
}

#[test]
fn modes_told_are_answered_and_said() {
    let taken = |n| Event::Answered {
        id: format!("glyph-mode-{n}"),
        error: None,
    };
    assert_eq!(
        read(include_str!("../../tests/fixtures/mode.out.jsonl")),
        [
            taken(1),
            Event::Mode(Mode::Plan),
            taken(2),
            Event::Mode(Mode::Ask),
        ]
    );
}

fn modes_of(session: &str) -> Vec<Event> {
    let mut events = read(session);
    events.retain(|event| {
        matches!(
            event,
            Event::Answered { .. }
                | Event::Mode(_)
                | Event::Question(_)
                | Event::Plan(_)
                | Event::Withdrawn(_)
                | Event::ToolResult(_)
                | Event::End(_)
        )
    });
    events
}

fn taken(n: u32) -> Event {
    Event::Answered {
        id: format!("glyph-mode-{n}"),
        error: None,
    }
}

#[test]
fn a_mode_told_during_a_turn_holds_for_the_next_step() {
    let step = |color: &str| {
        command(
            &format!("sleep 2 && echo {color} >> colors.txt"),
            &format!("Append {color} to colors.txt after 2 seconds"),
        )
    };
    let done = |call| result(call, "", false);
    assert_eq!(
        modes_of(include_str!("../../tests/fixtures/mode-during.out.jsonl")),
        [
            question(4, "toolu_1", step("red"), Some(FILE)),
            taken(1),
            Event::Mode(Mode::Auto),
            done("toolu_1"),
            done("toolu_2"),
            taken(2),
            Event::Mode(Mode::Ask),
            question(12, "toolu_3", step("pink"), Some(FILE)),
            done("toolu_3"),
            Event::End(End::Done),
        ]
    );
}

#[test]
fn a_question_waits_on_when_the_mode_changes() {
    let green = command("echo green >> colors.txt", "Append green to colors.txt");
    assert_eq!(
        modes_of(include_str!("../../tests/fixtures/mode-waits.out.jsonl")),
        [
            question(4, "toolu_1", green, Some(FILE)),
            taken(1),
            Event::Mode(Mode::Edit),
            result("toolu_1", "", false),
            Event::End(End::Done),
        ]
    );
}

#[test]
fn a_mode_refused_says_why() {
    let why = "Cannot set permission mode to auto: auto mode disabled by settings";
    assert_eq!(
        modes_of(include_str!("../../tests/fixtures/mode-refused.out.jsonl")),
        [
            taken(1),
            Event::Mode(Mode::Edit),
            Event::Answered {
                id: "glyph-mode-2".to_owned(),
                error: Some(why.to_owned()),
            },
            taken(3),
            Event::Mode(Mode::Plan),
        ]
    );
}

#[test]
fn the_mode_told_before_the_yes_to_a_plan_holds_after_it() {
    let events = modes_of(include_str!("../../tests/fixtures/plan-auto.out.jsonl"));
    let modes: Vec<&Event> = events
        .iter()
        .filter(|event| matches!(event, Event::Mode(_) | Event::Plan(_) | Event::Question(_)))
        .collect();
    assert!(
        matches!(
            modes[..],
            [
                Event::Mode(Mode::Plan),
                Event::Plan(_),
                Event::Mode(Mode::Auto)
            ]
        ),
        "{modes:?}"
    );
}

#[test]
fn a_session_with_a_choice() {
    let option = |(label, description): (&str, &str)| ChoiceOption {
        label: label.to_owned(),
        description: description.to_owned(),
    };
    let mut events = read(CHOSEN);
    match events.remove(1) {
        Event::Choice(choice) => {
            assert_eq!(choice.id, recorded_id(4));
            assert_eq!(choice.call, "toolu_1");
            assert_eq!(
                choice.questions,
                vec![
                    ChoiceQuestion {
                        text: "Which color should I add, red or yellow?".to_owned(),
                        header: "Color".to_owned(),
                        options: [("Red (Recommended)", "Add red"), ("Yellow", "Add yellow")]
                            .map(option)
                            .to_vec(),
                        several: false,
                    },
                    ChoiceQuestion {
                        text: "Which shades do you like?".to_owned(),
                        header: "Shades".to_owned(),
                        options: [
                            ("Light", "Lighter tints"),
                            ("Medium", "Mid-tone shades"),
                            ("Dark", "Deeper shades"),
                            ("Pastel", "Soft, muted shades"),
                        ]
                        .map(option)
                        .to_vec(),
                        several: true,
                    },
                ]
            );
        }
        event => panic!("{event:?}"),
    }
    assert_eq!(
        events,
        vec![
            started(Mode::Ask),
            recorded_limits(),
            result(
                "toolu_1",
                "Your questions have been answered: \"Which color should I add, red or yellow?\"=\"Red (Recommended)\", \"Which shades do you like?\"=\"Light, Medium\". You can now continue with these answers in mind.",
                false
            ),
            whole(0, "Color: Red. Shades: Light, Medium."),
            Event::End(End::Done),
        ]
    );
}

fn message_start(message: &str, parent: Option<&str>) -> String {
    json!({"type": "stream_event", "parent_tool_use_id": parent,
        "event": {"type": "message_start", "message": {"id": message}}})
    .to_string()
}

fn streamed(event: &Value, parent: Option<&str>) -> String {
    json!({"type": "stream_event", "parent_tool_use_id": parent, "event": event}).to_string()
}

fn text_start(parent: Option<&str>) -> String {
    streamed(
        &json!({"type": "content_block_start", "content_block": {"type": "text", "text": ""}}),
        parent,
    )
}

fn text_delta(text: &str, parent: Option<&str>) -> String {
    streamed(
        &json!({"type": "content_block_delta", "delta": {"type": "text_delta", "text": text}}),
        parent,
    )
}

fn stop(kind: &str, parent: Option<&str>) -> String {
    streamed(&json!({"type": kind}), parent)
}

fn assistant(message: &str, parent: Option<&str>, texts: &[&str]) -> String {
    let content: Vec<Value> = texts
        .iter()
        .map(|text| json!({"type": "text", "text": text}))
        .collect();
    json!({"type": "assistant", "parent_tool_use_id": parent,
        "message": {"id": message, "content": content}})
    .to_string()
}

#[test]
fn whole_texts_find_their_pieces_also_after_the_blocks_end() {
    let stream = [
        message_start("a", None),
        text_start(None),
        text_delta("on", None),
        stop("content_block_stop", None),
        text_delta("lost", None),
        text_start(None),
        text_delta("tw", None),
        stop("content_block_stop", None),
        stop("message_stop", None),
        assistant("a", None, &["one", "two", "three"]),
    ]
    .join("\n");
    assert_eq!(
        read(&stream),
        vec![
            piece(0, "on"),
            piece(1, "tw"),
            whole(0, "one"),
            whole(1, "two"),
            whole(2, "three"),
        ]
    );
}

#[test]
fn a_whole_text_of_another_message_is_a_block_of_its_own() {
    let stream = [
        message_start("a", None),
        text_start(None),
        text_delta("on", None),
        assistant("b", None, &["other"]),
        assistant("a", None, &["one"]),
    ]
    .join("\n");
    assert_eq!(
        read(&stream),
        vec![piece(0, "on"), whole(1, "other"), whole(0, "one")]
    );
}

#[test]
fn a_finished_message_is_forgotten() {
    let mut reader = Reader::new();
    let stream = [
        message_start("a", None),
        text_start(None),
        assistant("a", None, &["one"]),
        stop("content_block_stop", None),
        stop("message_stop", None),
    ]
    .join("\n");
    reader.feed(stream.as_bytes());
    assert_eq!(reader.finish(), Vec::new());
    assert!(reader.streams.is_empty());
}

#[test]
fn a_helper_agents_text_stays_apart() {
    let helper = Some("toolu_9");
    let within = |block, part| {
        Event::Text(Text {
            block,
            part,
            parent: helper.map(ToOwned::to_owned),
        })
    };
    let stream = [
        message_start("a", None),
        text_start(None),
        message_start("b", helper),
        text_start(helper),
        text_delta("in", helper),
        text_delta("out", None),
        assistant("b", helper, &["inner"]),
        assistant("a", None, &["outer"]),
        json!({"type": "assistant", "parent_tool_use_id": "toolu_9", "message": {"content": [
            {"type": "tool_use", "id": "toolu_10", "name": "Read", "input": {"file_path": FILE}},
        ]}})
        .to_string(),
        json!({"type": "user", "parent_tool_use_id": "toolu_9", "message": {"content": [
            {"type": "tool_result", "tool_use_id": "toolu_10"},
        ]}})
        .to_string(),
    ]
    .join("\n");
    assert_eq!(
        read(&stream),
        vec![
            within(1, Part::Piece("in".to_owned())),
            piece(0, "out"),
            within(1, Part::Whole("inner".to_owned())),
            whole(0, "outer"),
            Event::ToolCall(ToolCall {
                id: "toolu_10".to_owned(),
                action: read_colors(),
                parent: Some("toolu_9".to_owned()),
            }),
            Event::ToolResult(ToolResult {
                call: "toolu_10".to_owned(),
                text: String::new(),
                failed: false,
                changes: None,
                parent: Some("toolu_9".to_owned()),
            }),
        ]
    );
}

#[test]
fn a_bad_message_gives_an_event_and_the_next_is_read() {
    let stream = [
        r#"{"type":"news","a":1}"#,
        r#"{"type":"system","subtype":"news"}"#,
        r#"{"type":"assistant","message":{"id":"a"}}"#,
        "no json",
        &assistant("a", None, &["still read"]),
    ]
    .join("\n");
    let events = read(&stream);
    assert_eq!(events.len(), 5, "{events:?}");
    assert_eq!(
        events[..2],
        [
            Event::Unknown {
                kind: "news".to_owned(),
                raw: r#"{"type":"news","a":1}"#.to_owned(),
                request: None
            },
            Event::Unknown {
                kind: "system/news".to_owned(),
                raw: r#"{"type":"system","subtype":"news"}"#.to_owned(),
                request: None
            },
        ]
    );
    let (reason, request) = malformed(&events[2]);
    assert!(reason.starts_with("missing field `content`"), "{reason}");
    assert_eq!(request, None);
    match &events[3] {
        Event::Malformed { raw, .. } => assert_eq!(raw, "no json"),
        event => panic!("{event:?}"),
    }
    assert_eq!(events[4], whole(0, "still read"));
}

#[test]
fn bytes_that_are_no_text_are_malformed() {
    let mut reader = Reader::new();
    match reader.feed(b"{\"type\":\"\xff\"}\n").as_slice() {
        [Event::Malformed { raw, .. }] => assert_eq!(raw, "{\"type\":\"\u{fffd}\"}"),
        events => panic!("{events:?}"),
    }
}

#[test]
fn a_line_too_long_is_skipped() {
    let mut reader = Reader::new();
    assert_eq!(
        reader.feed(&vec![b' '; MAX_LINE + 1]),
        vec![Event::TooLong { request: None }]
    );
    let next = format!("\n{}\n", assistant("a", None, &["next"]));
    assert_eq!(reader.feed(next.as_bytes()), vec![whole(0, "next")]);
}

#[test]
fn a_question_too_long_keeps_its_id_and_the_next_message_is_read() {
    let mut stream = br#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Write","input":{"content":""#.to_vec();
    stream.resize(MAX_LINE, b'x');
    stream.extend_from_slice(br#""},"tool_use_id":"t"}}"#);
    stream.push(b'\n');
    stream.extend_from_slice(assistant("a", None, &["next"]).as_bytes());
    stream.push(b'\n');
    let expected = vec![
        Event::TooLong {
            request: Some("r1".to_owned()),
        },
        whole(0, "next"),
    ];
    for at in [0, 45, 5000, MAX_LINE, MAX_LINE + 1] {
        let mut reader = Reader::new();
        let mut events = reader.feed(&stream[..at]);
        events.extend(reader.feed(&stream[at..]));
        assert_eq!(events, expected, "split at {at}");
    }
}

fn cut(start: &str) -> Option<String> {
    cut_request(start.as_bytes().to_vec())
}

#[test]
fn every_recorded_question_cut_short_keeps_its_id() {
    let mut questions = 0;
    for stream in [
        EDIT,
        EDIT_WHOLE,
        SHELL,
        FAILURE,
        INTERRUPT,
        PLANNED,
        CHOSEN,
        BACKGROUND,
        BACKGROUND_ASKS,
        STOP_TASK,
        INTERRUPT_SPARE,
    ] {
        for line in stream.lines() {
            let message: Value = serde_json::from_str(line).unwrap();
            let asks = message["type"] == "control_request";
            questions += usize::from(asks);
            let id = asks.then(|| message["request_id"].as_str().unwrap().to_owned());
            assert_eq!(cut(&line[..line.floor_char_boundary(200)]), id, "{line}");
        }
    }
    assert_eq!(questions, 12);
}

#[test]
fn a_start_cut_at_any_byte_gives_the_id_or_none() {
    let id = "\"r\\\"\\ud83d\\ude00\u{e9}\"";
    for start in [
        format!(r#"{{"type":"control_request","request_id":{id},"request":{{"a":["#),
        format!(
            r#" {{"n":-1.5e3,"é":[{{"request_id":"no"}}],"request_id":{id},"type":"control_request","#
        ),
    ] {
        let known = if start.starts_with(' ') {
            start.rfind(',').unwrap()
        } else {
            start.find(",\"request\"").unwrap()
        };
        for at in 0..=start.len() {
            let expected = (at >= known).then(|| "r\"\u{1f600}\u{e9}".to_owned());
            assert_eq!(
                cut_request(start.as_bytes()[..at].to_vec()),
                expected,
                "cut at {at}"
            );
        }
    }
}

#[test]
fn only_a_request_of_its_own_gives_an_id() {
    let request = r#"{"type":"control_request","request_id":"r"}"#;
    let quoted = Value::from(request);
    for start in [
        format!(r#"{{"type":"user","message":{{"content":{quoted}}},"x"#),
        format!(r#"{{"type":"user","message":{request},"x"#),
        format!(r#"{{"message":{request},"type":"control_request","x"#),
        format!(r#"{{"message":{request},"x"#),
        format!("{{\"message\":\"{request}"),
        format!("[{request},"),
        format!("{quoted},"),
        r#"{"type":"control_response","request_id":"r","x"#.to_owned(),
        r#"{"type":"control_request","request":{"request_id":"r"},"x"#.to_owned(),
        r#"{"type":"control_request","request_id":7,"x"#.to_owned(),
        r#"{"type":"control_request","request_id":"r","request_id":"s","x"#.to_owned(),
        r#"{"type":"control_request","request_id":"r","type":"user","x"#.to_owned(),
    ] {
        assert_eq!(cut(&start), None, "{start}");
    }
}

#[test]
fn an_id_past_the_start_is_not_known() {
    let mut line = br#"{"type":"control_request","text":""#.to_vec();
    line.resize(4096, b'x');
    line.extend_from_slice(br#"","request_id":"r","request":""#);
    line.resize(MAX_LINE + 1, b'x');
    assert_eq!(
        Reader::new().feed(&line),
        vec![Event::TooLong { request: None }]
    );
}

#[test]
fn a_request_that_cannot_be_read_keeps_its_id() {
    let unknown = json!({"type": "control_request", "request_id": "r1",
        "request": {"subtype": "news"}});
    assert_eq!(
        one(&unknown),
        Event::Unknown {
            kind: "control_request/news".to_owned(),
            raw: unknown.to_string(),
            request: Some("r1".to_owned()),
        }
    );
    let event = one(&json!({"type": "control_request", "request_id": "r2",
        "request": {"subtype": "can_use_tool", "tool_name": "Bash"}}));
    let (reason, request) = malformed(&event);
    assert!(reason.starts_with("missing field `input`"), "{reason}");
    assert_eq!(request, Some("r2"));
    let event = one(&json!({"type": "control_request", "request_id": "r3",
        "request": {"subtype": "can_use_tool", "tool_name": "ExitPlanMode",
            "tool_use_id": "t", "input": {}}}));
    let (reason, request) = malformed(&event);
    assert!(reason.starts_with("missing field `plan`"), "{reason}");
    assert_eq!(request, Some("r3"));
    let event = one(&json!({"type": "control_response", "request_id": "r4"}));
    assert_eq!(malformed(&event).1, None);
}

#[test]
fn unknown_blocks_are_kept_beside_known_ones() {
    let block = json!({"type": "news"});
    let unknown = |kind: &str| Event::Unknown {
        kind: kind.to_owned(),
        raw: block.to_string(),
        request: None,
    };
    let message = json!({"type": "assistant", "message": {"content": [
        {"type": "thinking", "thinking": ""},
        {"type": "redacted_thinking"},
        block,
        {"type": "text", "text": "a"},
    ]}});
    assert_eq!(
        read(&message.to_string()),
        vec![unknown("assistant/news"), whole(0, "a")]
    );
    let message = json!({"type": "user", "message": {"content": [
        {"type": "text", "text": "a"}, {"type": "image"}, {"type": "document"}, block,
    ]}});
    assert_eq!(one(&message), unknown("user/news"));
    let message = json!({"type": "user", "message": {"content": "a prompt"}});
    assert_eq!(read(&message.to_string()), Vec::new());
    let message = json!({"type": "stream_event", "event": {"type": "news"}});
    assert_eq!(
        one(&message),
        Event::Unknown {
            kind: "stream_event/news".to_owned(),
            raw: message.to_string(),
            request: None
        }
    );
    for quiet in ["ping", "message_delta"] {
        assert_eq!(read(&stop(quiet, None)), Vec::new());
    }
}

#[test]
fn a_results_texts_are_joined() {
    let message = json!({"type": "user", "message": {"content": [
        {"type": "tool_result", "tool_use_id": "t", "content": [
            {"type": "text", "text": "a"}, {"type": "image"}, {"type": "text", "text": "b"},
        ]},
    ]}});
    assert_eq!(one(&message), result("t", "a\nb", false));
}

#[test]
fn a_question_carries_all_that_a_yes_allows() {
    let event = one(&json!({"type": "control_request", "request_id": "r",
        "request": {"subtype": "can_use_tool", "tool_name": "Bash", "tool_use_id": "t",
            "input": {"command": "make", "run_in_background": true,
                "dangerouslyDisableSandbox": true, "timeout": 5, "allowed_domains": ["a.b"]},
            "decision_reason": "why", "default_to_no": true}}));
    assert_eq!(
        event,
        Event::Question(Question {
            id: "r".to_owned(),
            call: "t".to_owned(),
            action: Action::Command {
                command: "make".to_owned(),
                note: None,
                background: true,
                unsandboxed: true,
                more: vec![
                    ("allowed_domains".to_owned(), "[\"a.b\"]".to_owned()),
                    ("timeout".to_owned(), "5".to_owned()),
                ],
            },
            reason: Some("why".to_owned()),
            path: None,
            careful: true,
            rules: Vec::new(),
            keeps: None,
        })
    );
}

#[test]
fn a_call_with_other_arguments_is_kept_as_it_came() {
    for name in ["Read", "Edit", "Write", "Bash", "mcp__a__b"] {
        let event = one(&json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": "t", "name": name, "input": {"x": 1}},
        ]}}));
        let action = Action::Other {
            name: name.to_owned(),
            input: "{\"x\":1}".to_owned(),
        };
        assert_eq!(event, call("t", action));
    }
    let event = one(&json!({"type": "assistant", "message": {"content": [
        {"type": "tool_use", "id": "t", "name": "Edit", "input": {"file_path": FILE,
            "old_string": "blue", "new_string": "green", "replace_all": true}},
    ]}}));
    let action = Action::Edit {
        path: FILE.to_owned(),
        old: "blue".to_owned(),
        new: "green".to_owned(),
        all: true,
    };
    assert_eq!(event, call("t", action));
}

#[test]
fn a_withdrawn_question_and_a_refused_request() {
    assert_eq!(
        one(&json!({"type": "control_cancel_request", "request_id": "r"})),
        Event::Withdrawn("r".to_owned())
    );
    let answered = |error: Option<&str>| Event::Answered {
        id: "r".to_owned(),
        error: error.map(ToOwned::to_owned),
    };
    assert_eq!(
        one(&json!({"type": "control_response",
            "response": {"subtype": "error", "request_id": "r", "error": "no"}})),
        answered(Some("no"))
    );
    assert_eq!(
        one(&json!({"type": "control_response",
            "response": {"subtype": "news", "request_id": "r"}})),
        answered(Some("news"))
    );
}

#[test]
fn modes() {
    for (name, mode) in [
        ("default", Mode::Ask),
        ("manual", Mode::Ask),
        ("acceptEdits", Mode::Edit),
        ("auto", Mode::Auto),
        ("plan", Mode::Plan),
        ("dontAsk", Mode::Refuse),
        ("bypassPermissions", Mode::Everything),
        ("news", Mode::Other("news".to_owned())),
    ] {
        let status = json!({"type": "system", "subtype": "status", "permissionMode": name});
        assert_eq!(one(&status), Event::Mode(mode));
    }
}

#[test]
fn limits_without_a_list_of_windows() {
    let event = |status: &str| {
        one(&json!({"type": "rate_limit_event", "rate_limit_info": {
            "status": status, "rateLimitType": "seven_day_opus", "utilization": 0.9,
            "resetsAt": 5, "isUsingOverage": true}}))
    };
    let limits = |state| {
        Event::Limits(Limits {
            state,
            windows: vec![Window {
                span: Span::WeekOf("Opus".to_owned()),
                used: Some(0.9),
                resets: Some(5),
                state: Some(state),
            }],
            extra: true,
        })
    };
    assert_eq!(event("allowed_warning"), limits(LimitState::Warning));
    assert_eq!(event("rejected"), limits(LimitState::Reached));
    assert_eq!(malformed(&event("news")).0, "unknown limit status \"news\"");
}

#[test]
fn the_window_a_warning_is_about_is_marked() {
    let event = one(&json!({"type": "rate_limit_event", "rate_limit_info": {
        "status": "allowed_warning", "rateLimitType": "five_hour", "unifiedWindows": {
            "five_hour": {"utilization": 0.8},
            "seven_day": {"utilization": 0.2, "status": "allowed"}}}}));
    let Event::Limits(limits) = event else {
        panic!("{event:?}");
    };
    let states: Vec<_> = limits.windows.iter().map(|window| window.state).collect();
    assert_eq!(
        states,
        [Some(LimitState::Warning), Some(LimitState::Allowed)]
    );
}

#[test]
fn a_failed_turn_says_why() {
    let after = |error: &str| {
        let stream = [
            json!({"type": "assistant", "error": error, "message": {"content": []}}).to_string(),
            json!({"type": "result", "subtype": "success", "is_error": true, "result": "no"})
                .to_string(),
        ]
        .join("\n");
        read(&stream)
    };
    for error in [
        "authentication_failed",
        "oauth_org_not_allowed",
        "account_on_hold",
        "verification_required",
    ] {
        assert_eq!(after(error), vec![failed(FailureKind::Login, "no")]);
    }
    for error in ["rate_limit", "billing_error"] {
        assert_eq!(after(error), vec![failed(FailureKind::Limit, "no")]);
    }
    assert_eq!(after("overloaded"), vec![failed(FailureKind::Other, "no")]);

    let end = |rest: Value| {
        let mut message = json!({"type": "result", "subtype": "error_max_turns"});
        if let (Some(message), Value::Object(rest)) = (message.as_object_mut(), rest) {
            message.extend(rest);
        }
        one(&message)
    };
    assert_eq!(
        end(json!({})),
        failed(FailureKind::Other, "error_max_turns")
    );
    assert_eq!(
        end(json!({"errors": ["a", "b"], "result": "c"})),
        failed(FailureKind::Other, "a\nb")
    );
    for reason in ["blocking_limit", "five_hour_line_reached"] {
        assert_eq!(
            end(json!({"terminal_reason": reason, "result": "c"})),
            failed(FailureKind::Limit, "c")
        );
    }
    assert_eq!(
        end(json!({"terminal_reason": "aborted_streaming"})),
        Event::End(End::Stopped)
    );
}

#[test]
fn a_failure_does_not_outlive_its_turn() {
    let result = json!({"type": "result", "subtype": "success", "is_error": true, "result": "no"});
    let stream = [
        json!({"type": "assistant", "error": "rate_limit", "message": {"content": []}}).to_string(),
        result.to_string(),
        result.to_string(),
    ]
    .join("\n");
    assert_eq!(
        read(&stream),
        vec![
            failed(FailureKind::Limit, "no"),
            failed(FailureKind::Other, "no")
        ]
    );
}

#[test]
fn sessions_without_a_login() {
    for (session, message) in [
        (LOGIN_NONE, "Not logged in · Please run /login"),
        (LOGIN_WRONG_KEY, "Invalid API key · Fix external API key"),
    ] {
        assert_eq!(
            read(session),
            vec![started(Mode::Ask), failed(FailureKind::Login, message)]
        );
    }
}

fn error_text(model: &str, error: &str, text: &str) -> String {
    json!({
        "type": "assistant",
        "error": error,
        "message": {"model": model, "content": [{"type": "text", "text": text}]}
    })
    .to_string()
}

#[test]
fn a_cut_answer_keeps_its_text() {
    let result = json!({"type": "result", "subtype": "success", "is_error": true, "result": "cut"});
    assert_eq!(
        read(&format!(
            "{}\n{result}",
            error_text("claude-haiku-5-5", "max_output_tokens", "cut")
        )),
        vec![whole(0, "cut"), failed(FailureKind::Other, "cut")]
    );
}

#[test]
fn a_made_up_text_the_end_does_not_repeat_is_given_once() {
    let error = error_text("<synthetic>", "server_error", "no service");
    let failure = |errors: Value| json!({"type": "result", "subtype": "error_during_execution", "is_error": true, "errors": errors});
    for (result, end) in [
        (
            json!({"type": "result", "subtype": "success"}),
            Event::End(End::Done),
        ),
        (
            json!({"type": "result", "subtype": "success", "terminal_reason": "aborted_tools"}),
            Event::End(End::Stopped),
        ),
        (
            failure(json!(["other"])),
            failed(FailureKind::Other, "other"),
        ),
    ] {
        assert_eq!(
            read(&format!("{error}\n{result}\n{result}")),
            vec![whole(0, "no service"), end.clone(), end]
        );
    }
    assert_eq!(
        read(&format!(
            "{error}\n{}",
            failure(json!(["other", "no service"]))
        )),
        vec![failed(FailureKind::Other, "other\nno service")]
    );
}

#[test]
fn a_made_up_text_without_an_end_is_given_when_the_stream_ends() {
    let mut reader = Reader::new();
    let error = error_text("<synthetic>", "server_error", "no service");
    assert_eq!(reader.feed(format!("{error}\n").as_bytes()), vec![]);
    assert_eq!(reader.finish(), vec![whole(0, "no service")]);
    assert_eq!(reader.finish(), vec![]);
}

#[test]
fn half_a_surrogate_pair_does_not_lose_the_message() {
    let stream = |text: &str| {
        format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"text","text":"{text}"}}]}}}}"#
        )
    };
    for (escaped, text) in [
        (r"cut \ud83d", "cut \u{fffd}"),
        (r"\ud83d\n", "\u{fffd}\n"),
        (r"\ud83d\ud83d\ude00", "\u{fffd}\u{1f600}"),
        (r"\uDE00 \uD83D\uDE00", "\u{fffd} \u{1f600}"),
        (r"\u00e9 \\ud83d", "é \\ud83d"),
    ] {
        assert_eq!(read(&stream(escaped)), vec![whole(0, text)], "{escaped}");
    }
    let mut cut = br"\ud83d\ud8".to_vec();
    mend_surrogates(&mut cut);
    assert_eq!(cut, br"\ufffd\ud8");
    let mut signed = br"\u+800 \".to_vec();
    mend_surrogates(&mut signed);
    assert_eq!(signed, br"\u+800 \");
}

proptest! {
    #[test]
    fn any_split_gives_the_same_events(
        session in proptest::sample::select(vec![
            TEXT.to_owned(), EDIT.to_owned(), EDIT_WHOLE.to_owned(), SHELL.to_owned(),
            FAILURE.to_owned(), INTERRUPT.to_owned(), PLANNED.to_owned(), CHOSEN.to_owned(),
            BACKGROUND.to_owned(), BACKGROUND_ASKS.to_owned(),
            STOP_TASK.to_owned(), INTERRUPT_SPARE.to_owned(),
            LOGIN_NONE.to_owned(), LOGIN_WRONG_KEY.to_owned(), USAGE.to_owned(),
            CONTEXT.to_owned(), refused_and_begun_again(),
        ]),
        cuts in proptest::collection::vec(any::<proptest::sample::Index>(), 0..12),
    ) {
        let bytes = session.trim_end().as_bytes();
        let mut cuts: Vec<usize> = cuts.iter().map(|cut| cut.index(bytes.len())).collect();
        cuts.extend([0, bytes.len()]);
        cuts.sort_unstable();
        let mut reader = Reader::new();
        let mut events = Vec::new();
        for pair in cuts.windows(2) {
            events.extend(reader.feed(&bytes[pair[0]..pair[1]]));
        }
        events.extend(reader.finish());
        prop_assert_eq!(events, read_all(&session));
    }
}

#[test]
fn every_recording_tells_the_steps_in_order() {
    use Step::{Prepares, Thinks, Waits, Writes};
    assert_eq!(steps(TEXT), [Waits, Writes, Waits, Writes]);
    assert_eq!(
        steps(EDIT),
        [
            Waits,
            Thinks(None),
            Prepares(Tool::Read),
            Waits,
            Prepares(Tool::Edit),
            Waits,
            Writes,
        ]
    );
    assert_eq!(
        steps(INTERRUPT),
        [Waits, Prepares(Tool::Command), Waits, Writes]
    );
    assert_eq!(steps(SHELL), [Thinks(Some(50)), Thinks(Some(297))]);
    assert_eq!(steps(PLANNED), [Thinks(Some(50)), Thinks(Some(262))]);
    for whole in [EDIT_WHOLE, FAILURE, CHOSEN, LOGIN_NONE, LOGIN_WRONG_KEY] {
        assert_eq!(steps(whole), []);
    }
}

fn block(block: &Value, parent: Option<&str>) -> String {
    let start = json!({ "type": "content_block_start", "index": 0, "content_block": block });
    streamed(&start, parent)
}

#[test]
fn a_call_is_named_before_its_arguments_are_there() {
    for (name, tool) in [
        ("Read", Tool::Read),
        ("Edit", Tool::Edit),
        ("Write", Tool::Write),
        ("Bash", Tool::Command),
        ("ExitPlanMode", Tool::Plan),
        ("AskUserQuestion", Tool::Choice),
        ("Agent", Tool::Helper),
        ("Task", Tool::Helper),
        ("Glob", Tool::Other("Glob".to_owned())),
    ] {
        let call = json!({ "type": "tool_use", "id": "a", "name": name, "input": {} });
        assert_eq!(steps(&block(&call, None)), [Step::Prepares(tool)]);
        assert_eq!(steps(&block(&call, Some("helper"))), []);
    }
    let hidden = json!({ "type": "redacted_thinking", "data": "" });
    assert_eq!(steps(&block(&hidden, None)), [Step::Thinks(None)]);
}

#[test]
fn a_status_may_tell_a_step_and_a_mode() {
    let status = |status: Value| {
        json!({
            "type": "system", "subtype": "status", "status": status, "permissionMode": "plan",
        })
        .to_string()
    };
    assert_eq!(
        read_all(&status(json!("compacting"))),
        [Event::Step(Step::Compacts), Event::Mode(Mode::Plan)]
    );
    for other in [json!(null), json!("news"), json!(7)] {
        assert_eq!(read_all(&status(other)), [Event::Mode(Mode::Plan)]);
    }
}

fn task(subtype: &str, more: &Value) -> String {
    let mut message = json!({ "type": "system", "subtype": subtype, "task_id": "t" });
    if let (Value::Object(message), Value::Object(more)) = (&mut message, more) {
        message.extend(more.clone());
    }
    format!("{message}\n")
}

#[test]
fn a_call_that_goes_on_in_the_background_is_told() {
    let started = |background: bool| {
        let more = json!({ "tool_use_id": "a", "is_backgrounded": background });
        task("task_started", &more)
    };
    let moved = task(
        "task_updated",
        &json!({ "patch": { "is_backgrounded": true } }),
    );
    let ended = task("task_notification", &json!({ "status": "completed" }));
    let background = [goes_on("t", Some("a"))];
    assert_eq!(read_all(&started(true)), background);
    assert_eq!(read_all(&started(false)), []);
    assert_eq!(read_all(&format!("{}{moved}", started(false))), background);
    assert_eq!(read_all(&format!("{}{ended}{moved}", started(false))), []);
    assert_eq!(read_all(&moved), []);
    let alone = json!({ "is_backgrounded": true, "ambient": true });
    let ambient = Task {
        id: "t".to_owned(),
        what: String::new(),
        ambient: true,
    };
    assert_eq!(
        read_all(&task("task_started", &alone)),
        [Event::Background {
            task: ambient,
            call: None
        }]
    );
}

fn goes_on(task: &str, call: Option<&str>) -> Event {
    Event::Background {
        task: listed(task),
        call: call.map(ToOwned::to_owned),
    }
}

fn listed(id: &str) -> Task {
    Task {
        id: id.to_owned(),
        what: String::new(),
        ambient: false,
    }
}

fn task_ended(task: &str, call: Option<&str>, how: Option<TaskEnd>) -> Event {
    Event::TaskEnded {
        task: task.to_owned(),
        call: call.map(ToOwned::to_owned),
        how,
    }
}

/// The events about tasks in the background, without what those are for.
fn about_tasks(stream: &str) -> Vec<Event> {
    let mut events = read_all(stream);
    events.retain(|event| {
        matches!(
            event,
            Event::Background { .. } | Event::Tasks(_) | Event::TaskEnded { .. }
        )
    });
    for event in &mut events {
        match event {
            Event::Background { task, .. } => task.what.clear(),
            Event::Tasks(tasks) => tasks.iter_mut().for_each(|task| task.what.clear()),
            _ => {}
        }
    }
    events
}

#[test]
fn tasks_say_what_they_are_for() {
    let told = read_all(BACKGROUND)
        .into_iter()
        .find_map(|event| match event {
            Event::Tasks(tasks) => tasks.first().map(|task| task.what.clone()),
            _ => None,
        });
    assert_eq!(told.as_deref(), Some("sleep 12"));
    let started = read_all(BACKGROUND)
        .into_iter()
        .find_map(|event| match event {
            Event::Background { task, .. } => Some(task.what),
            _ => None,
        });
    assert_eq!(started.as_deref(), Some("sleep 12"));
}

#[test]
fn stopped_tasks_as_recorded() {
    let list = |ids: &[&str]| Event::Tasks(ids.iter().map(|id| listed(id)).collect());
    let gone = |task, call| task_ended(task, Some(call), Some(TaskEnd::Stopped));
    assert_eq!(
        about_tasks(STOP_TASK)[6..],
        [
            gone("task_1", "toolu_1"),
            list(&["task_2", "task_3"]),
            gone("task_3", "toolu_3"),
            list(&["task_2"]),
        ]
    );
    let answers: Vec<Event> = read_all(STOP_TASK)
        .into_iter()
        .filter(|event| matches!(event, Event::Answered { .. }))
        .collect();
    let taken = |n: u32| Event::Answered {
        id: format!("glyph-task-{n}"),
        error: None,
    };
    assert_eq!(answers, [taken(1), taken(2), taken(3), taken(4)]);
}

#[test]
fn an_interrupt_that_spares_the_background_as_recorded() {
    let events = about_tasks(INTERRUPT_SPARE);
    assert_eq!(events.len(), 6, "{events:?}");
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Event::TaskEnded { .. }))
    );
    assert_eq!(
        read_all(INTERRUPT_SPARE).pop(),
        Some(Event::End(End::Stopped))
    );
}

#[test]
fn tasks_in_the_background_as_recorded() {
    let list = |ids: &[&str]| Event::Tasks(ids.iter().map(|id| listed(id)).collect());
    assert_eq!(
        about_tasks(BACKGROUND),
        [
            list(&["task_1"]),
            goes_on("task_1", Some("toolu_1")),
            list(&["task_1", "task_2"]),
            goes_on("task_2", Some("toolu_2")),
            task_ended("task_1", Some("toolu_1"), Some(TaskEnd::Done)),
            list(&["task_2"]),
            task_ended("task_2", Some("toolu_2"), Some(TaskEnd::Failed)),
            list(&[]),
            list(&["task_3"]),
            goes_on("task_3", Some("toolu_3")),
            task_ended("task_3", Some("toolu_3"), Some(TaskEnd::Done)),
            list(&[]),
        ]
    );
    assert_eq!(
        about_tasks(BACKGROUND_ASKS),
        [
            list(&["task_1"]),
            goes_on("task_1", Some("toolu_1")),
            task_ended("task_1", Some("toolu_1"), Some(TaskEnd::Done)),
            list(&[]),
        ]
    );
    for stream in [BACKGROUND, BACKGROUND_ASKS] {
        let odd = read_all(stream)
            .into_iter()
            .find(|event| matches!(event, Event::Unknown { .. } | Event::Malformed { .. }));
        assert_eq!(odd, None);
    }
}

#[test]
fn the_end_of_a_task_is_told_in_glyphs_words() {
    let started = task(
        "task_started",
        &json!({ "tool_use_id": "a", "is_backgrounded": true }),
    );
    for (status, how) in [
        ("completed", Some(TaskEnd::Done)),
        ("failed", Some(TaskEnd::Failed)),
        ("stopped", Some(TaskEnd::Stopped)),
        ("killed", Some(TaskEnd::Stopped)),
        ("news", None),
    ] {
        let ended = task("task_notification", &json!({ "status": status }));
        assert_eq!(
            read_all(&format!("{started}{ended}")),
            [goes_on("t", Some("a")), task_ended("t", Some("a"), how)]
        );
    }
}

#[test]
fn the_end_of_a_task_nobody_told_of_names_its_call() {
    let ended = |more: Value| {
        let mut said = json!({ "status": "stopped", "tool_use_id": "a" });
        for (name, value) in more.as_object().into_iter().flatten() {
            said[name] = value.clone();
        }
        read_all(&task("task_notification", &said))
    };
    assert_eq!(
        ended(json!({})),
        [task_ended("t", Some("a"), Some(TaskEnd::Stopped))]
    );
    assert_eq!(ended(json!({ "reason": "unfinished_at_resume" })), []);
}

#[test]
fn a_task_may_pause_and_go_on() {
    let update = |status: &str| task("task_updated", &json!({ "patch": { "status": status } }));
    let started = |background: bool| {
        let more = json!({ "tool_use_id": "a", "is_backgrounded": background });
        task("task_started", &more)
    };
    let (paused, running) = (update("paused"), update("running"));
    let goes_on = goes_on("t", Some("a"));
    assert_eq!(
        read_all(&format!(
            "{}{running}{paused}{paused}{running}{running}",
            started(true)
        )),
        [
            goes_on.clone(),
            task_ended("t", Some("a"), Some(TaskEnd::Paused)),
            goes_on
        ]
    );
    assert_eq!(
        read_all(&format!("{}{paused}{running}", started(false))),
        []
    );
}

#[test]
fn what_a_helper_agent_does_as_recorded() {
    for (stream, task, what) in [
        (BACKGROUND, "task_3", "Running Sleep for 15 seconds"),
        (
            BACKGROUND_ASKS,
            "task_1",
            "Running Run sleep 5 then exit with status 3",
        ),
        (STOP_TASK, "task_3", "Running Sleep for 90 seconds"),
    ] {
        let mut events = read_all(stream);
        events.retain(|event| matches!(event, Event::TaskStep { .. }));
        let step = Event::TaskStep {
            task: task.to_owned(),
            what: what.to_owned(),
        };
        assert_eq!(events, [step]);
    }
}

#[test]
fn a_step_without_a_text_is_none() {
    for more in [
        json!({}),
        json!({ "description": null }),
        json!({ "description": " " }),
        json!({ "description": 7 }),
    ] {
        assert_eq!(read_all(&task("task_progress", &more)), [], "{more}");
    }
}

#[test]
fn a_list_of_tasks_names_the_ambient_ones() {
    let list = |tasks: Value| {
        let message = json!({
            "type": "system", "subtype": "background_tasks_changed", "tasks": tasks,
        });
        read_all(&message.to_string())
    };
    let tasks = json!([
        { "task_id": "t" },
        { "task_id": "u", "ambient": true, "description": "Watch it" },
    ]);
    let ambient = Task {
        id: "u".to_owned(),
        what: "Watch it".to_owned(),
        ambient: true,
    };
    assert_eq!(list(tasks), [Event::Tasks(vec![listed("t"), ambient])]);
    assert_eq!(list(json!([])), [Event::Tasks(Vec::new())]);
    assert_eq!(list(json!([{ "task_id": "t" }, { "task_id": 7 }])), []);
    assert_eq!(list(json!(null)), []);
}

#[test]
fn a_call_under_way_says_for_how_long() {
    let progress = json!({
        "type": "tool_progress", "tool_use_id": "a", "tool_name": "Bash",
        "parent_tool_use_id": null, "elapsed_time_seconds": 2.5,
    });
    let runs = Event::Runs {
        call: "a".to_owned(),
        took: Duration::from_millis(2500),
    };
    assert_eq!(one(&progress), runs);
}

#[test]
fn progress_that_cannot_be_read_is_passed_over() {
    for message in [
        json!({ "type": "system", "subtype": "thinking_tokens", "estimated_tokens": -1 }),
        json!({ "type": "system", "subtype": "thinking_tokens" }),
        json!({ "type": "system", "subtype": "task_started", "task_id": 7 }),
        json!({ "type": "system", "subtype": "task_progress", "description": "x" }),
        json!({ "type": "tool_progress", "tool_use_id": "a", "elapsed_time_seconds": -1 }),
        json!({ "type": "tool_progress" }),
    ] {
        assert_eq!(read_all(&message.to_string()), [], "{message}");
    }
}

#[test]
fn known_tools_say_what_a_call_is_for() {
    let purpose = |name: &str, input: Value| {
        let action = Action::Other {
            name: name.to_owned(),
            input: input.to_string(),
        };
        action.purpose()
    };
    let text = || "x".to_owned();
    let pattern = json!({ "pattern": "x", "path": "src" });
    assert_eq!(
        purpose("Grep", pattern.clone()),
        Some(Purpose::Search(text()))
    );
    assert_eq!(purpose("Glob", pattern), Some(Purpose::Files(text())));
    assert_eq!(
        purpose("WebFetch", json!({ "url": "x", "prompt": "y" })),
        Some(Purpose::Fetch(text()))
    );
    assert_eq!(
        purpose("WebSearch", json!({ "query": "x" })),
        Some(Purpose::Web(text()))
    );
    for helper in ["Agent", "Task"] {
        let task = json!({ "description": "x", "prompt": "y" });
        assert_eq!(purpose(helper, task), Some(Purpose::Helper(text())));
    }
    assert_eq!(
        purpose("ToolSearch", json!({ "query": "x" })),
        Some(Purpose::Tools)
    );
    assert_eq!(purpose("Grep", json!({ "pattern": 7 })), None);
    assert_eq!(purpose("Other", json!({ "pattern": "x" })), None);
    assert_eq!(read_colors().purpose(), None);
}

fn rule(tool: &str, calls: Option<&str>) -> Rule {
    Rule {
        tool: tool.to_owned(),
        calls: calls.map(ToOwned::to_owned),
    }
}

fn offers(stream: &str) -> Vec<(Vec<Rule>, Option<Keep>)> {
    let events = read(stream).into_iter();
    events
        .filter_map(|event| match event {
            Event::Question(question) => Some((question.rules, question.keeps)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_rules_offered_as_recorded() {
    let own = |calls| (vec![rule("Bash", Some(calls))], Some(Keep::Own));
    assert_eq!(offers(RULE), [own("mkdir blue *"), own("mkdir bluest *")]);
    assert_eq!(offers(RULE_KEPT), [own("touch red.txt")]);
    assert_eq!(offers(SHELL), [own("echo red *"), own("echo pink *")]);
    assert_eq!(offers(FAILURE), [own("ls missing.txt && touch never.txt")]);
    assert_eq!(offers(EDIT), [(Vec::new(), None)]);
}

fn offer(suggestions: &Value, more: &Value) -> (Vec<Rule>, Option<Keep>) {
    let mut request = json!({"subtype": "can_use_tool", "tool_name": "Bash", "tool_use_id": "t",
        "input": {"command": "make"}, "permission_suggestions": suggestions});
    for (name, value) in more.as_object().into_iter().flatten() {
        request[name] = value.clone();
    }
    let message = json!({"type": "control_request", "request_id": "r", "request": request});
    offers(&message.to_string()).remove(0)
}

fn add(rules: &Value, behavior: &str, destination: &str) -> Value {
    json!({"type": "addRules", "rules": rules, "behavior": behavior, "destination": destination})
}

#[test]
fn only_rules_that_allow_are_offered() {
    let make = json!([{"toolName": "Bash", "ruleContent": "make"}]);
    let suggestions = json!([
        add(&make, "deny", "localSettings"),
        add(&make, "ask", "localSettings"),
        {"type": "replaceRules", "rules": make, "behavior": "allow", "destination": "session"},
        {"type": "removeRules", "rules": make, "behavior": "allow", "destination": "session"},
        {"type": "addDirectories", "directories": ["/"], "destination": "session"},
        {"type": "setMode", "mode": "acceptEdits", "destination": "session"},
        {"type": "addRules", "rules": 1, "behavior": "allow", "destination": "session"},
        add(&json!([{"toolName": "Bash", "ruleContent": " "}]), "allow", "localSettings"),
        7,
    ]);
    assert_eq!(offer(&suggestions, &json!({})), (Vec::new(), None));
    assert_eq!(offer(&json!("news"), &json!({})), (Vec::new(), None));
}

#[test]
fn a_rule_is_not_offered_when_a_yes_holds_once() {
    let rules = json!([{"toolName": "Bash", "ruleContent": "make"}, {"toolName": "WebFetch"}]);
    let suggestions = json!([add(&rules, "allow", "projectSettings")]);
    let all = vec![rule("Bash", Some("make")), rule("WebFetch", None)];
    assert_eq!(offer(&suggestions, &json!({})), (all, Some(Keep::Shared)));
    for once in [
        "default_to_no",
        "suppress_always_allow_rule",
        "auto_mode_unchecked",
    ] {
        assert_eq!(
            offer(&suggestions, &json!({once: true})),
            (Vec::new(), None),
            "{once}"
        );
    }
}

#[test]
fn rules_are_kept_in_the_project_only_when_all_are_offered_there() {
    let one = json!([{"toolName": "Bash", "ruleContent": "one"}]);
    let two = json!([{"toolName": "Bash", "ruleContent": "two"}]);
    let both = vec![rule("Bash", Some("one")), rule("Bash", Some("two"))];
    for (first, second, keeps) in [
        ("localSettings", "localSettings", Some(Keep::Own)),
        ("localSettings", "projectSettings", None),
        ("localSettings", "session", None),
        ("userSettings", "userSettings", None),
    ] {
        let suggestions = json!([add(&one, "allow", first), add(&two, "allow", second)]);
        assert_eq!(
            offer(&suggestions, &json!({})),
            (both.clone(), keeps),
            "{first} {second}"
        );
    }
}

// No recording has an answer taken back: the messages below are made up
// after the types of `@anthropic-ai/claude-agent-sdk` 0.3.355.

/// `message` with the ids Claude Code gives it and those it replaces.
fn sent_as(message: &str, id: &str, supersedes: &[&str]) -> String {
    let mut message: Value = serde_json::from_str(message).unwrap();
    message["uuid"] = json!(id);
    if !supersedes.is_empty() {
        message["supersedes"] = json!(supersedes);
    }
    message.to_string()
}

fn calls(message: &str, call: &str) -> String {
    json!({"type": "assistant", "message": {"id": message, "content": [
        {"type": "tool_use", "id": call, "name": "Read", "input": {"file_path": FILE}},
    ]}})
    .to_string()
}

fn gives_back(call: &str) -> String {
    json!({"type": "user", "message": {"content": [
        {"type": "tool_result", "tool_use_id": call, "content": "blue"},
    ]}})
    .to_string()
}

fn fallback(ids: &[&str]) -> String {
    json!({"type": "system", "subtype": "model_refusal_fallback", "trigger": "refusal",
        "direction": "retry", "original_model": "a", "fallback_model": "b", "request_id": null,
        "retracted_message_uuids": ids, "content": "Another model answers."})
    .to_string()
}

fn turn_end() -> String {
    json!({"type": "result", "subtype": "success", "is_error": false}).to_string()
}

fn back(texts: &[u64], calls: &[&str], results: &[&str]) -> Event {
    let owned = |ids: &[&str]| ids.iter().map(|&id| id.to_owned()).collect();
    Event::TakenBack(TakenBack {
        texts: texts.to_vec(),
        calls: owned(calls),
        results: owned(results),
    })
}

fn notice() -> Event {
    Event::Notice("Another model answers.".to_owned())
}

/// A text, a call with its result and a text cut off, all replaced.
fn refused_and_begun_again() -> String {
    [
        message_start("a", None),
        text_start(None),
        text_delta("I wi", None),
        sent_as(&assistant("a", None, &["I will."]), "u1", &[]),
        stop("content_block_stop", None),
        sent_as(&calls("a", "toolu_1"), "u2", &[]),
        sent_as(&gives_back("toolu_1"), "u3", &[]),
        text_start(None),
        text_delta("It is", None),
        message_start("b", None),
        text_start(None),
        text_delta("Bl", None),
        sent_as(&assistant("b", None, &["Blue."]), "u4", &["u1", "u2", "u3"]),
        stop("content_block_stop", None),
        stop("message_stop", None),
        fallback(&["u1", "u2", "u3"]),
        turn_end(),
    ]
    .join("\n")
}

#[test]
fn a_refused_answer_is_taken_back_once() {
    let events = read(&refused_and_begun_again());
    assert_eq!(
        events,
        vec![
            piece(0, "I wi"),
            whole(0, "I will."),
            call("toolu_1", read_colors()),
            result("toolu_1", "blue", false),
            piece(1, "It is"),
            piece(2, "Bl"),
            back(&[0, 1], &["toolu_1"], &["toolu_1"]),
            whole(2, "Blue."),
            notice(),
            Event::End(End::Done),
        ]
    );
}

#[test]
fn the_notice_alone_takes_back_too() {
    let stream = [
        message_start("a", None),
        text_start(None),
        sent_as(&assistant("a", None, &["one"]), "u1", &[]),
        text_start(None),
        text_delta("tw", None),
        fallback(&["u1", "u1", "unknown"]),
        text_delta("o", None),
        fallback(&["u1"]),
    ]
    .join("\n");
    assert_eq!(
        read(&stream),
        vec![
            whole(0, "one"),
            piece(1, "tw"),
            back(&[0, 1], &[], &[]),
            notice(),
            notice(),
        ]
    );
}

#[test]
fn only_the_messages_named_are_taken_back() {
    let stream = [
        sent_as(&assistant("a", None, &["one", "two"]), "u1", &[]),
        sent_as(&assistant("b", None, &["three"]), "u2", &[]),
        sent_as(&assistant("c", None, &["four"]), "u3", &["u1"]),
    ]
    .join("\n");
    assert_eq!(
        read(&stream),
        vec![
            whole(0, "one"),
            whole(1, "two"),
            whole(2, "three"),
            back(&[0, 1], &[], &[]),
            whole(3, "four"),
        ]
    );
}

#[test]
fn a_helper_agents_text_stays_when_the_answer_is_taken_back() {
    let helper = Some("toolu_9");
    let stream = [
        message_start("a", None),
        text_start(None),
        message_start("h", helper),
        text_start(helper),
        sent_as(&assistant("a", None, &["outer"]), "u1", &[]),
        fallback(&["u1"]),
        text_delta("in", helper),
        sent_as(&assistant("h", helper, &["inner"]), "u2", &[]),
    ]
    .join("\n");
    let within = |part| {
        Event::Text(Text {
            block: 1,
            part,
            parent: helper.map(ToOwned::to_owned),
        })
    };
    assert_eq!(
        read(&stream),
        vec![
            whole(0, "outer"),
            back(&[0], &[], &[]),
            notice(),
            within(Part::Piece("in".to_owned())),
            within(Part::Whole("inner".to_owned())),
        ]
    );
}

#[test]
fn nothing_of_an_earlier_turn_is_taken_back() {
    let mut reader = Reader::new();
    let turn = [
        message_start("a", None),
        text_start(None),
        message_start("b", None),
        sent_as(&assistant("b", None, &["one"]), "u1", &[]),
        sent_as(&gives_back("toolu_1"), "u2", &[]),
        turn_end(),
    ]
    .join("\n");
    reader.feed(format!("{turn}\n").as_bytes());
    assert!(reader.given.is_empty());
    assert!(reader.cut_off.is_empty());
    let late = format!("{}\n", fallback(&["u1", "u2"]));
    assert_eq!(reader.feed(late.as_bytes()), [notice()]);
}

#[test]
fn a_held_error_taken_back_is_never_given() {
    let error = error_text(MADE_UP, "server_error", "Broken.");
    let stream = [
        sent_as(&error, "u1", &[]),
        sent_as(&assistant("b", None, &["Fine."]), "u2", &["u1"]),
        turn_end(),
    ]
    .join("\n");
    assert_eq!(
        read(&stream),
        vec![whole(1, "Fine."), Event::End(End::Done)]
    );
}

#[test]
fn a_refusal_without_another_try_is_told() {
    let refusal = json!({"type": "system", "subtype": "model_refusal_no_fallback",
        "original_model": "a", "request_id": null, "content": "The model refused."});
    assert_eq!(
        one(&refusal),
        Event::Notice("The model refused.".to_owned())
    );
    let silent = json!({"type": "system", "subtype": "model_refusal_no_fallback", "content": " "});
    assert_eq!(read(&silent.to_string()), []);
}

#[test]
fn lists_of_another_shape_do_not_lose_the_message() {
    for ids in [json!(null), json!("u1"), json!(7), json!([7, null])] {
        let mut answer: Value = serde_json::from_str(&assistant("a", None, &["one"])).unwrap();
        answer["supersedes"] = ids.clone();
        assert_eq!(one(&answer), whole(0, "one"), "{ids}");
        let mut told: Value = serde_json::from_str(&fallback(&[])).unwrap();
        told["retracted_message_uuids"] = ids;
        assert_eq!(one(&told), notice());
    }
}
