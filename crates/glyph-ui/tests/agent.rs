#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::Case;
use glyph_agent::{
    Action, ChangedFile, ChangedLine, Changes as FileChanges, End, Event, FailureKind, Fate, Fill,
    Keep, LimitState, Limits, Login, Mode, Part, Piece, Plan, PlanUse, Question, Reader, Rule,
    Session, Span, Step, Task, TaskEnd, Text, Tool, ToolCall, ToolResult, Usage, Window,
};
use glyph_config::{AgentAccount, Key, KeyCode, Modifiers};
use glyph_core::Rope;
use glyph_editor::{
    AccountReport, AgentAccounts, AgentReport, AgentRequest, Changes, Closed, ConversationReport,
    Editor, FileFacts, FileText, Found, GitRequest, Invocation, KeyPress, LimitReport, LimitSpan,
    OnDisk, Place, Request, Standing, Terminal, TerminalStand, ViewId, WholeQuestion,
};
use glyph_ui::Hit;
use insta::assert_snapshot;

const CHOICE: &str = concat!(
    r#"{"type":"control_request","request_id":"c","request":{"subtype":"can_use_tool","#,
    r#""tool_name":"AskUserQuestion","tool_use_id":"c","input":{"questions":[{"#,
    r#""question":"Where should the retry count come from when the settings name none?","#,
    r#""header":"Default","multiSelect":false,"options":["#,
    r#"{"label":"Three","description":"As it is now"},"#,
    r#"{"label":"An error","description":"Says which setting is missing"}]}]}}}"#,
    "\n"
);
const SIZE: (f32, f32) = (560.0, 460.0);

/// A conversation in `/w/net`, in a trusted folder with `trusted`.
fn conversation(trusted: bool) -> Case {
    if trusted {
        conversation_in(SIZE)
    } else {
        conversation_of(SIZE, false)
    }
}

/// The same in a trusted folder, the window of another size, in the mode
/// `manual` with the prompt in insert mode.
fn conversation_in(size: (f32, f32)) -> Case {
    let mut case = conversation_of(size, true);
    type_in_manual(&mut case);
    case
}

/// Goes from the mode a conversation begins in to `manual`, the prompt to
/// insert mode.
fn type_in_manual(case: &mut Case) {
    for _ in 0..2 {
        case.editor
            .run("agent_mode", Invocation::new(Instant::now()))
            .unwrap_or_else(|err| panic!("{err}"));
    }
    case.editor.set_message("");
    case.editor.set_mode(glyph_editor::Mode::Insert);
}

fn conversation_of(size: (f32, f32), trusted: bool) -> Case {
    let mut case = Case::sized("", None, size).wrapped();
    case.editor.set_soft_wrap(false);
    let root = PathBuf::from("/w/net");
    case.editor.set_directories(root.clone(), root);
    case.editor
        .run("agent_new", Invocation::new(Instant::now()))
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
        Event::ToolResult(ToolResult {
            call: "a".to_owned(),
            text: String::new(),
            failed: false,
            changes: None,
            parent: None,
        }),
        Event::ToolResult(ToolResult {
            call: "b".to_owned(),
            text: String::new(),
            failed: false,
            changes: None,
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
fn a_conversation_as_it_begins() {
    assert_snapshot!(conversation_of(SIZE, true).snapshot(true));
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
        rules: Vec::new(),
        keeps: None,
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
        rules: Vec::new(),
        keeps: None,
    });
    events(&mut case, vec![question]);
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn a_rule_is_shown_whole_before_it_is_taken() {
    let mut case = conversation(true);
    let question = Event::Question(Question {
        id: "q".to_owned(),
        call: "b".to_owned(),
        action: Action::Command {
            command: "mkdir blue\u{202e}".to_owned(),
            note: None,
            background: false,
            unsandboxed: false,
            more: Vec::new(),
        },
        reason: None,
        path: None,
        careful: false,
        rules: vec![Rule {
            tool: "Bash".to_owned(),
            calls: Some("mkdir blue\u{202e} *".to_owned()),
        }],
        keeps: Some(Keep::Own),
    });
    events(&mut case, vec![question]);
    let a = KeyPress::new(Key::new(KeyCode::Char('a'), Modifiers::NONE));
    case.editor
        .key(&a, Instant::now() + Duration::from_secs(10))
        .unwrap_or_else(|err| panic!("{err}"));
    case.resize();
    assert_snapshot!(case.snapshot(true));
}

/// Files added to the conversation: a link, two lines and an unsaved text.
fn with_files() -> Case {
    let mut case = conversation(true);
    let text = "fn retry() {\n    again();\n}\n";
    case = case.keys("esc C-w k");
    for (n, path) in [
        "/w/net/src/net.rs",
        "/w/net/src/net/retry.rs",
        "/w/net/src/config.rs",
    ]
    .into_iter()
    .enumerate()
    {
        let file = FileText::new(Rope::from_str(text));
        case.editor
            .open_file(PathBuf::from(path), file, Place::Focused);
        if n > 0 {
            case = case.keys(["x x", "i a esc"][n - 1]);
        }
        case.editor
            .run("agent_add", Invocation::new(Instant::now()))
            .unwrap_or_else(|err| panic!("{err}"));
        for request in case.editor.take_requests() {
            if let Request::Agent(AgentRequest::LookAt { ask, paths, .. }) = request {
                let facts = paths.into_iter().map(|path| FileFacts {
                    path,
                    on_disk: OnDisk::Text,
                    ignored: n == 0,
                    real: None,
                    outside: false,
                });
                case.editor.agent_files(ask, Ok(facts.collect()));
            }
        }
    }
    let mut case = case.keys("n");
    case.editor
        .run("agent_new", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    case.editor.take_requests();
    case.editor.set_mode(glyph_editor::Mode::Insert);
    case.resize();
    case
}

#[test]
fn a_line_above_the_prompt_names_the_files() {
    let mut case = with_files();
    type_text(&mut case, "Take the count from the settings.");
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn up_opens_a_row_for_each_file() {
    let mut case = with_files().keys("up");
    case.editor.take_requests();
    assert_snapshot!(case.snapshot(true));
}

fn asks() -> Event {
    Event::Question(Question {
        id: "q".to_owned(),
        call: "b".to_owned(),
        action: edit(),
        reason: None,
        path: None,
        careful: false,
        rules: Vec::new(),
        keeps: None,
    })
}

/// A second conversation in view, the first one waiting.
fn two() -> Case {
    let mut case = conversation(true);
    type_text(&mut case, "Read the retry count from the settings.");
    let mut case = case.keys("ret");
    case.editor
        .run("agent_new", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    case.editor.agent_trust(Path::new("/w/net"), true);
    type_in_manual(&mut case);
    case.resize();
    type_text(&mut case, "Write the docs.");
    let mut case = case.keys("ret");
    events(&mut case, vec![asks()]);
    case
}

#[test]
fn the_status_line_names_the_one_that_waits() {
    assert_snapshot!(two().keys("esc C-w k").snapshot(true));
}

#[test]
fn the_list_of_conversations() {
    let mut case = two().with_picker();
    case.editor.take_requests();
    case.editor
        .run("agent_list", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    let ask = case
        .editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Agent(AgentRequest::List { ask, .. }) => Some(ask),
            _ => None,
        });
    let three_days_ago = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .saturating_sub(Duration::from_hours(3 * 24 + 1));
    let earlier = Found {
        session: "s".to_owned(),
        first: "Rename the module.".to_owned(),
        used: i64::try_from(three_days_ago.as_secs()).unwrap_or_default(),
        edited: None,
        kept: None,
        resumable: true,
        account: None,
    };
    case.editor
        .agent_conversations(ask.unwrap_or_default(), Ok(vec![earlier]));
    case.resize();
    assert_snapshot!(case.snapshot(true));
}

/// A conversation of the account `personal`, a second one named.
fn with_accounts() -> Case {
    let mut case = conversation(true).with_picker();
    let account = |name: &str, folder: &str| AgentAccount {
        name: name.to_owned(),
        folder: PathBuf::from(folder),
    };
    case.editor.set_home(Some(PathBuf::from("/h")));
    case.editor.set_agent_accounts(AgentAccounts {
        named: vec![
            account("personal", "/h/.claude"),
            account("work", "/h/.claude-2"),
        ],
        own: Some(PathBuf::from("/h/.claude")),
        default: Some(PathBuf::from("/h/.claude")),
        login: None,
    });
    case
}

#[test]
fn the_accounts_with_the_one_in_use() {
    let mut case = with_accounts();
    case.editor
        .run("agent_account", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    case.resize();
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn the_list_of_conversations_names_their_accounts() {
    let mut case = with_accounts();
    case.editor.take_requests();
    case.editor
        .run("agent_list", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    let ask = case
        .editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Agent(AgentRequest::List { ask, .. }) => Some(ask),
            _ => None,
        });
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let earlier = Found {
        session: "s".to_owned(),
        first: "Rename the module.".to_owned(),
        used: i64::try_from(now.as_secs()).unwrap_or_default(),
        edited: None,
        kept: None,
        resumable: true,
        account: Some(PathBuf::from("/h/.claude-2")),
    };
    case.editor
        .agent_conversations(ask.unwrap_or_default(), Ok(vec![earlier]));
    case.resize();
    assert_snapshot!(case.snapshot(true));
}

fn plan(id: &str, text: &str) -> Event {
    Event::Plan(Plan {
        id: id.to_owned(),
        call: id.to_owned(),
        text: text.to_owned(),
        more: Vec::new(),
    })
}

/// The second version of a plan, a comment on its second line.
fn planned() -> Case {
    let mut case = conversation(true);
    type_text(&mut case, "Read the retry count from the settings.");
    let mut case = case.keys("ret");
    let first = "# Retry count\n\n1. Read `retry` in `config.rs`.\n2. Use it in `net.rs`.\n";
    let second = "# Retry count\n\n1. Read `retry` in `config.rs`, three without it.\n\
                  2. Use it in `net.rs`.\n3. Test both.\n";
    events(&mut case, vec![plan("p", first), plan("q", second)]);
    case.editor
        .run("agent_plan", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    let mut taken = false;
    for request in case.editor.take_requests() {
        if let Request::Git(GitRequest::ReviewDiff {
            document,
            version,
            generation,
            base,
            text,
        }) = request
        {
            let changes = Changes::compute(&base, &text, version);
            taken = case
                .editor
                .set_review_changes(document, version, generation, changes);
        }
    }
    assert!(taken);
    case.resize();
    case
}

#[test]
fn a_plan_with_a_comment() {
    let mut case = planned().keys("g g j j j");
    case.editor
        .run("agent_ask", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    type_text(&mut case, "Only there?");
    let mut case = case.keys("ret");
    case.editor.take_requests();
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn what_changed_in_a_plan() {
    let mut case = planned();
    case.editor
        .run("agent_plan_changes", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    case.resize();
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn a_choice_lists_its_options() {
    let mut case = conversation(true).with_picker();
    let choice = Reader::new().feed(CHOICE.as_bytes());
    events(&mut case, choice);
    case.resize();
    assert_snapshot!(case.snapshot(true));
}

fn command() -> Event {
    Event::ToolCall(ToolCall {
        id: "c".to_owned(),
        action: Action::Command {
            command: "cargo nextest run -p net".to_owned(),
            note: Some("Run the tests again".to_owned()),
            background: false,
            unsandboxed: false,
            more: Vec::new(),
        },
        parent: None,
    })
}

fn started() -> Event {
    Event::Started(Session {
        id: "s".to_owned(),
        model: String::new(),
        folder: String::new(),
        version: String::new(),
        mode: Mode::Ask,
    })
}

/// A turn under way, the status line of its prompt with each event, a
/// while after it.
#[test]
fn the_status_line_at_each_step() {
    let mut case = conversation(true);
    let mut now = Instant::now() + Duration::from_secs(5);
    let mut lines = Vec::new();
    for (event, seconds) in [
        (started(), 2),
        (Event::Step(Step::Thinks(Some(297))), 8),
        (Event::Step(Step::Writes), 3),
        (Event::Step(Step::Prepares(Tool::Write)), 61),
        (command(), 17),
        (asks(), 5),
        (Event::End(End::Done), 1),
    ] {
        case.editor.agent_events(1, vec![event], now);
        now += Duration::from_secs(seconds);
        case.editor.tick_activities(now);
        let (left, _) = glyph_ui::StatusBar::texts(&case.editor, case.editor.focused(), false);
        lines.push(left);
    }
    assert_snapshot!(lines.join("\n"));
}

#[test]
fn the_status_line_with_tasks_in_the_background() {
    let mut case = conversation(true);
    let task = |id: &str| Task {
        id: id.to_owned(),
        what: String::new(),
        ambient: false,
    };
    let mut now = Instant::now() + Duration::from_secs(5);
    let mut lines = Vec::new();
    for (event, seconds) in [
        (Event::Tasks(vec![task("a"), task("b")]), 1),
        (command(), 12),
        (asks(), 1),
        (Event::End(End::Done), 1),
        (Event::Tasks(vec![task("b")]), 1),
        (Event::Tasks(Vec::new()), 1),
    ] {
        case.editor.agent_events(1, vec![event], now);
        now += Duration::from_secs(seconds);
        case.editor.tick_activities(now);
        let (left, _) = glyph_ui::StatusBar::texts(&case.editor, case.editor.focused(), false);
        lines.push(left);
    }
    assert_snapshot!(lines.join("\n"));
}

#[test]
fn the_list_of_tasks_in_the_background() {
    let mut case = conversation(true).with_picker();
    let task = |id: &str, what: &str| Task {
        id: id.to_owned(),
        what: what.to_owned(),
        ambient: false,
    };
    let now = Instant::now() + Duration::from_secs(5);
    let first = task("a", "Serve the pages on port 8000");
    for (tasks, seconds) in [
        (vec![first.clone()], 0),
        (vec![first, task("b", "helper agent: Find the callers")], 70),
    ] {
        let now = now + Duration::from_secs(seconds);
        case.editor.agent_events(1, vec![Event::Tasks(tasks)], now);
    }
    case.editor
        .run("agent_tasks", Invocation::new(now))
        .unwrap_or_else(|err| panic!("{err}"));
    case.resize();
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn a_row_with_its_details() {
    let mut case = conversation(true);
    let result = Event::ToolResult(ToolResult {
        call: "c".to_owned(),
        text: "\u{1b}[32m12 passed\u{1b}[0m\n0 failed".to_owned(),
        failed: false,
        changes: None,
        parent: None,
    });
    events(&mut case, vec![command(), result]);
    let mut case = case.keys("esc C-w k g g ret");
    case.editor.take_requests();
    assert_snapshot!(case.snapshot(true));
}

/// A command that changed two files, in a window of the size.
fn with_changes(size: (f32, f32)) -> Case {
    let mut case = conversation_in(size);
    let lines = vec![
        ChangedLine::Same("fn send() {".to_owned()),
        ChangedLine::Removed("    let tries = 3;".to_owned()),
        ChangedLine::Added(
            "    let tries = config.network.retry.count.unwrap_or(DEFAULT_TRIES);".to_owned(),
        ),
        ChangedLine::Same("}".to_owned()),
    ];
    let file = |path: &str, fate, old, new, lines| ChangedFile {
        path: path.to_owned(),
        fate,
        pieces: vec![Piece { old, new, lines }],
    };
    let changes = FileChanges {
        files: vec![
            file("/w/net/src/net.rs", Fate::Changed, 9, 9, lines),
            file(
                "/w/net/old.txt",
                Fate::Deleted,
                1,
                0,
                vec![ChangedLine::Removed("gone".to_owned())],
            ),
        ],
        more: 0,
        shown: true,
    };
    let result = Event::ToolResult(ToolResult {
        call: "c".to_owned(),
        text: "1 -not a diff\n12 passed".to_owned(),
        failed: false,
        changes: Some(changes),
        parent: None,
    });
    events(&mut case, vec![command(), result]);
    case.editor.take_requests();
    case
}

#[test]
fn what_a_command_changed() {
    assert_snapshot!(with_changes(SIZE).snapshot(true));
}

#[test]
fn what_a_command_changed_in_a_narrow_window() {
    assert_snapshot!(with_changes((300.0, 460.0)).snapshot(true));
}

#[test]
fn the_status_line_in_each_mode() {
    let mut case = conversation(true);
    type_text(&mut case, "Go.");
    let mut case = case.keys("ret");
    let mut lines = Vec::new();
    for (n, mode) in [Mode::Edit, Mode::Auto, Mode::Plan, Mode::Ask]
        .into_iter()
        .enumerate()
    {
        case = case.keys("S-tab");
        let later = Instant::now() + Duration::from_secs(2);
        case.editor.tick(later);
        let text =
            |case: &Case| glyph_ui::StatusBar::texts(&case.editor, case.editor.focused(), false).0;
        lines.push(text(&case));
        let answer = Event::Answered {
            id: format!("glyph-mode-{}", n + 1),
            error: None,
        };
        events(&mut case, vec![answer, Event::Mode(mode)]);
        lines.push(text(&case));
    }
    assert_snapshot!(lines.join("\n"));
}

#[test]
fn the_modes_to_accept_a_plan_in() {
    let mut case = planned().with_picker();
    case.editor
        .run("agent_plan_accept_in", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    case.resize();
    assert_snapshot!(case.snapshot(true));
}

fn context() -> Event {
    Event::Context {
        id: "1".to_owned(),
        context: Ok(Fill {
            tokens: Some(62_000),
            room: Some(200_000),
            share: Some(0.31),
            parts: Vec::new(),
        }),
    }
}

fn limits() -> Event {
    let window = |span, used| Window {
        span,
        used: Some(used),
        resets: None,
        state: None,
    };
    Event::Limits(Limits {
        state: LimitState::Allowed,
        windows: vec![window(Span::FiveHours, 0.42), window(Span::Week, 0.18)],
        extra: false,
    })
}

/// The status line of the prompt at each width: the context goes first,
/// then the week, then the five hours, then the keys.
#[test]
fn the_status_line_with_the_usage_in_less_and_less_room() {
    let mut rows = Vec::new();
    for width in [1100.0, 1000.0, 900.0, 760.0, 540.0] {
        let mut case = conversation_in((width, 460.0));
        events(&mut case, vec![limits(), context()]);
        let snapshot = case.snapshot(true);
        let row = snapshot
            .lines()
            .find(|line| line.contains("manual"))
            .unwrap_or_default();
        let keys = snapshot
            .lines()
            .find(|line| line.contains("ret send"))
            .unwrap_or("no keys");
        rows.push(format!("{width}\n  {row}\n  {keys}"));
    }
    assert_snapshot!(rows.join("\n"));
}

/// The page of the current conversation, `answers` given to the agent that
/// is only asked; the time of day in it is taken out.
fn page(answers: &[Event]) -> String {
    let mut case = conversation_in((700.0, 620.0));
    type_text(&mut case, "Read the retry count from the settings.");
    let mut case = case.keys("ret");
    events(&mut case, vec![Event::End(End::Done)]);
    case.editor
        .run("agent_usage", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    let ask = case
        .editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Agent(AgentRequest::AskUsage { ask, .. }) => Some(ask),
            _ => None,
        })
        .unwrap_or_else(|| panic!("nobody was asked"));
    let told = answers.iter().filter(|answer| match answer {
        Event::Usage { id, .. } => id == "limits",
        _ => true,
    });
    events(&mut case, told.cloned().chain([context()]).collect());
    case.editor.agent_usage_events(ask, answers.to_vec());
    case.editor.agent_usage_over(ask, None);
    case.editor.take_requests();
    case.resize();
    let snapshot = case.snapshot(true);
    let Some((before, after)) = snapshot.split_once("as of ") else {
        return snapshot;
    };
    let after: String = after.chars().skip(5).collect();
    format!("{before}as of 14:05{after}")
}

#[test]
fn the_page_with_a_plan() {
    let mut answers = Reader::new().feed(include_bytes!(
        "../../glyph-agent/tests/fixtures/usage.out.jsonl"
    ));
    for answer in &mut answers {
        if let Event::Usage {
            usage: Ok(usage), ..
        } = answer
            && let PlanUse::Plan(plan) = &mut usage.plan
        {
            for window in &mut plan.windows {
                window.resets = None;
            }
        }
    }
    assert_snapshot!(page(&answers));
}

#[test]
fn the_page_with_an_api_key() {
    let answers = [
        Event::Login {
            id: "limits".to_owned(),
            login: Ok(Login::Paid),
        },
        Event::Usage {
            id: "limits".to_owned(),
            usage: Ok(Box::new(Usage {
                plan: PlanUse::None,
                ..Usage::default()
            })),
        },
    ];
    assert_snapshot!(page(&answers));
}

/// The page of all projects with two other editors. Times count on, so
/// those shown are far from their next change.
fn board(size: (f32, f32)) -> String {
    board_with(size, |_| {})
}

/// As `board`, once `more` was told.
fn board_with(size: (f32, f32), more: impl FnOnce(&mut Editor)) -> String {
    board_case(size, more).snapshot(true)
}

fn board_case(size: (f32, f32), more: impl FnOnce(&mut Editor)) -> Case {
    let mut case = conversation_in(size);
    case.editor.set_agent_accounts(AgentAccounts {
        own: Some(PathBuf::from("/h/work")),
        ..AgentAccounts::default()
    });
    case.editor
        .run("agent_dashboard", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_else(|err| panic!("{err}"))
        .as_secs();
    let account = |name: &str, used| AccountReport {
        folder: Some(PathBuf::from(format!("/h/{name}"))),
        name: name.to_owned(),
        limits: vec![
            LimitReport {
                of: LimitSpan::FiveHours,
                used: Some(used),
                resets: None,
                state: None,
            },
            LimitReport {
                of: LimitSpan::Week,
                used: Some(0.18),
                resets: Some(now + 29 * 3_600 + 1_800),
                state: None,
            },
        ],
        note: None,
        told: Some(now.cast_signed()),
        failed: false,
    };
    let asks = ConversationReport {
        id: 1,
        session: None,
        first: Some("Move the import to a queue".to_owned()),
        account: Some(PathBuf::from("/h/work")),
        model: Some("claude-opus-5-6".to_owned()),
        mode: "manual".to_owned(),
        context: Some(0.41),
        used: 1,
        stands: Standing::NeedsUser,
        since: None,
        question: Some("run `php artisan migrate`".to_owned()),
        whole: Some(WholeQuestion {
            text: "**Claude asks to run a command**\n\n    php artisan migrate\n\nWhy it asks: it changes the database".to_owned(),
            cut: false,
        }),
        waits: None,
        turn: Some(1),
        step: None,
        tasks: 0,
    };
    let works = ConversationReport {
        first: Some("Agents dashboard".to_owned()),
        account: Some(PathBuf::from("/h/private")),
        mode: "auto".to_owned(),
        stands: Standing::Works,
        question: None,
        whole: None,
        step: Some("run cargo nextest".to_owned()),
        tasks: 2,
        ..asks.clone()
    };
    let done = ConversationReport {
        id: 2,
        first: Some("Status box colors".to_owned()),
        context: Some(0.93),
        stands: Standing::Done { seconds: 160 },
        step: None,
        tasks: 0,
        ..works.clone()
    };
    for (project, account, conversations) in [
        ("fleet", account("work", 0.64), vec![asks]),
        ("glyph", account("private", 0.97), vec![works, done]),
        ("notes", account("private", 0.97), Vec::new()),
    ] {
        let report = AgentReport {
            project: project.to_owned(),
            place: format!("~/{project}"),
            root: None,
            process: None,
            accounts: vec![account],
            conversations,
        };
        case.editor.agent_told(project, Some(report));
    }
    more(&mut case.editor);
    case.editor.take_requests();
    case.resize();
    case
}

#[test]
fn the_page_of_all_projects() {
    assert_snapshot!(board((1_000.0, 560.0)));
}

#[test]
fn the_page_of_all_projects_with_a_question_unfolded() {
    let case = board_case((1_000.0, 560.0), |_| {});
    let mut case = case.keys("g g 6 j tab");
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn the_page_of_all_projects_in_a_narrow_window() {
    assert_snapshot!(board((420.0, 760.0)));
}

#[test]
fn the_page_of_all_projects_with_what_no_editor_has_open() {
    let terminal = Terminal {
        process: 1,
        starter: 1,
        session: "t".to_owned(),
        root: PathBuf::from("/h/site"),
        first: Some("Why is the build slow?".to_owned()),
        stands: TerminalStand::Rests,
        since: None,
        background: false,
    };
    let script = Terminal {
        process: 2,
        session: "u".to_owned(),
        stands: TerminalStand::Runs,
        background: true,
        ..terminal.clone()
    };
    let closed = |session: &str, edited, resumable| Closed {
        root: PathBuf::from("/h/fleet"),
        found: Found {
            session: session.to_owned(),
            first: "Retry failed deliveries".to_owned(),
            used: 0,
            edited: Some(edited),
            kept: None,
            resumable,
            account: None,
        },
    };
    assert_snapshot!(board_with((1_000.0, 760.0), |editor| {
        let ask = editor
            .take_requests()
            .into_iter()
            .find_map(|request| match request {
                Request::Agent(AgentRequest::ListClosed { ask, .. }) => Some(ask),
                _ => None,
            });
        editor.agent_terminals(vec![terminal, script]);
        let closed = vec![closed("a", 3, true), closed("b", 0, false)];
        editor.agent_earlier(ask.unwrap_or_default(), Ok(closed));
    }));
}

#[test]
fn the_commands_after_a_slash() {
    let mut case = conversation(true).with_popups();
    type_text(&mut case, "/co");
    let told = Reader::new().feed(include_bytes!(
        "../../glyph-agent/tests/fixtures/commands.out.jsonl"
    ));
    events(&mut case, told.into_iter().take(1).collect());
    let mut case = case.keys("down");
    assert_snapshot!(case.snapshot(true));
}

fn answer_in_markdown() -> Case {
    let mut case = conversation(true);
    type_text(&mut case, "Why does **send** fail?");
    let mut case = case.keys("ret");
    let text = "## Why it fails\n\nThe **limit** in `net.rs` is fixed, see \
                [the docs](https://docs.rs/net).\n\n- [x] read it\n- [ ] retry\n\n\
                ```rust\nlet tries = 3;\n```\n\n| Key | What |\n|---|---|\n| `retry` | *how often* |";
    events(
        &mut case,
        vec![
            Event::Text(Text {
                block: 1,
                part: Part::Whole(text.to_owned()),
                parent: None,
            }),
            Event::End(End::Done),
        ],
    );
    case.parsed()
}

#[test]
fn an_answer_in_markdown_shows_rendered() {
    assert_snapshot!(answer_in_markdown().snapshot(true));
}

#[test]
fn an_answer_in_markdown_as_written() {
    let mut case = answer_in_markdown();
    case.editor
        .run("toggle_markdown_view", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    assert_snapshot!(case.snapshot(true));
}

/// A conversation with every kind of block, a question waiting at its end.
fn every_block(size: (f32, f32)) -> Case {
    let mut case = conversation_in(size);
    type_text(&mut case, "Make the **retry** count a setting.");
    let mut case = case.keys("ret");
    let said = |block, text: &str| {
        Event::Text(Text {
            block,
            part: Part::Whole(text.to_owned()),
            parent: None,
        })
    };
    let run = |id: &str, command: &str, note: &str| {
        Event::ToolCall(ToolCall {
            id: id.to_owned(),
            action: shell(command, note),
            parent: None,
        })
    };
    let gave = |call: &str, text: &str, failed, changes| {
        Event::ToolResult(ToolResult {
            call: call.to_owned(),
            text: text.to_owned(),
            failed,
            changes,
            parent: None,
        })
    };
    let changes = FileChanges {
        files: vec![ChangedFile {
            path: "/w/net/src/net.rs".to_owned(),
            fate: Fate::Changed,
            pieces: vec![Piece {
                old: 9,
                new: 9,
                lines: vec![
                    ChangedLine::Removed("let tries = 3;".to_owned()),
                    ChangedLine::Added("let tries = config.retry;".to_owned()),
                ],
            }],
        }],
        more: 0,
        shown: true,
    };
    events(
        &mut case,
        vec![
            said(1, "I **change** it in `net.rs`."),
            run("a", "sed -i s/3/config.retry/ src/net.rs", "Set the count"),
            gave("a", "", false, Some(changes)),
            run("b", "cargo test", "Run the tests"),
            gave("b", "# 1 failed\n- **retry** · done", true, None),
            Event::End(End::Failed {
                kind: FailureKind::Other,
                message: "overloaded".to_owned(),
            }),
            run("c", "cargo test --lib", "Run them again"),
            Event::Question(Question {
                id: "q".to_owned(),
                call: "d".to_owned(),
                action: shell("git push", "Push it"),
                reason: None,
                path: None,
                careful: false,
                rules: Vec::new(),
                keeps: None,
            }),
        ],
    );
    case.parsed()
}

fn shell(command: &str, note: &str) -> Action {
    Action::Command {
        command: command.to_owned(),
        note: Some(note.to_owned()),
        background: false,
        unsandboxed: false,
        more: Vec::new(),
    }
}

const TALL: (f32, f32) = (560.0, 760.0);

#[test]
fn every_block_has_its_look() {
    assert_snapshot!(every_block(TALL).snapshot(true));
}

#[test]
fn every_block_in_a_narrow_window() {
    assert_snapshot!(every_block((300.0, 1000.0)).snapshot(true));
}

#[test]
fn a_block_that_starts_above_the_view() {
    assert_snapshot!(every_block((300.0, 260.0)).snapshot(true));
}

#[test]
fn what_is_marked_shows_on_the_tints() {
    let mut case = every_block(TALL)
        .keys("esc esc C-w k g g")
        .search("retry")
        .keys("g g l v l l l");
    case.editor.take_requests();
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn every_block_in_boxes() {
    assert_snapshot!(every_block(TALL).code_blocks().snapshot(true));
}

#[test]
fn every_block_in_boxes_in_a_narrow_window() {
    let case = every_block((300.0, 1000.0)).wrapped();
    assert_snapshot!(case.code_blocks().snapshot(true));
}

#[test]
fn a_box_that_starts_above_the_view() {
    assert_snapshot!(every_block((300.0, 260.0)).code_blocks().snapshot(true));
}

#[test]
fn what_is_marked_shows_on_the_boxes() {
    let mut case = every_block(TALL)
        .code_blocks()
        .keys("esc esc C-w k g g")
        .search("retry")
        .keys("g g l v l l l");
    case.editor.take_requests();
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn the_text_of_every_block_stays_in_its_box() {
    for size in [TALL, (300.0, 1000.0), (210.0, 1600.0)] {
        let mut case = every_block(size).wrapped().code_blocks().keys("esc");
        case.resize();
        let rows = case.rows_inside_their_boxes();
        assert!(rows > 5, "{size:?}: {rows}");
    }
}

#[test]
fn a_call_is_hit_and_has_its_cursor_where_it_is_drawn() {
    for on in [false, true] {
        let mut case = every_block((300.0, 1000.0)).keys("esc");
        if on {
            case = case.code_blocks();
        }
        case.resize();
        let view = conversation_view(&case);
        case.editor
            .focus(view)
            .unwrap_or_else(|err| panic!("{err}"));
        let text = case.editor.focused_document().text().to_string();
        let byte = text
            .find("- Set the count")
            .unwrap_or_else(|| panic!("{text}"));
        let start = text[..byte].chars().count();
        let len = text[byte..].chars().take_while(|&c| c != '\n').count();
        case.editor.set_mode(glyph_editor::Mode::Normal);
        let block = |case: &mut Case, pos: usize| {
            let at = glyph_core::Selection::single(pos, pos + 1);
            case.editor
                .set_selection(view, at)
                .unwrap_or_else(|err| panic!("{err}"));
            let caret = case.caret().unwrap_or_else(|| panic!("no caret at {pos}"));
            let parts: Vec<f32> = caret.split(' ').filter_map(|n| n.parse().ok()).collect();
            (parts[0], parts[1] + parts[3] / 2.0, parts[2])
        };
        let (x, mut y, cell) = block(&mut case, start);
        let left = case.text_area(view).x;
        assert!((x - left - cell).abs() < 0.1, "{on}: {x} {left} {cell}");
        for point in [left + 1.0, x + 1.0] {
            let pos = start;
            assert_eq!(case.hit((point, y)), Hit::Text { view, pos });
        }
        let words = block(&mut case, start + 2).0;
        assert!((words - left - 3.0 * cell).abs() < 0.1, "{on}: {words}");
        let mut rows = 1;
        for pos in start + 2..start + len {
            let (x, middle, _) = block(&mut case, pos);
            assert_eq!(case.hit((x + 1.0, middle)), Hit::Text { view, pos });
            if middle > y + 1.0 {
                assert!((x - words).abs() < 0.1, "{on}: {x} {words}");
                (y, rows) = (middle, rows + 1);
            }
        }
        assert!(rows > 1, "{on}: one row");
    }
}

#[test]
fn a_selection_and_a_search_hit_on_a_call_lie_on_their_words() {
    for on in [false, true] {
        let mut case = every_block((560.0, 1000.0)).keys("esc esc C-w k g g");
        if on {
            case = case.code_blocks();
        }
        let mut case = case.search("Set the count");
        case.editor.take_requests();
        for keys in ["", "g g"] {
            if !keys.is_empty() {
                case = case.keys(keys);
            }
            let scene = case.scene(true);
            let left = case.text_area(case.editor.focused()).x;
            let cell = case.cell_width();
            let quads = scene.layers.iter().flat_map(|layer| &layer.under);
            let on_words = quads
                .filter(|quad| (quad.rect.x - left - 3.0 * cell).abs() < 0.1)
                .any(|quad| (quad.rect.width - 13.0 * cell).abs() < 0.2);
            assert!(on_words, "{on} {keys:?}");
        }
    }
}

#[test]
fn fences_quotes_and_tables_of_an_answer_stay_in_their_boxes() {
    let words = "words that go on for longer than a window is wide ".repeat(3);
    let text = format!(
        "Look:\n\n```rust\nfn f() {{\n    if a {{\n        g(\"{words}\");\n    }}\n}}\n```\n\n\
         > {words}\n\n| a | b |\n|---|---|\n| {words} | c |\n\nDone."
    );
    for size in [(560.0, 900.0), (300.0, 1600.0), (170.0, 3000.0)] {
        let mut case = conversation_in(size).code_blocks();
        let said = Event::Text(Text {
            block: 1,
            part: Part::Whole(text.clone()),
            parent: None,
        });
        events(&mut case, vec![said, Event::End(End::Done)]);
        let mut case = case.parsed();
        assert!(case.rows_inside_their_boxes() > 10, "{size:?}");
    }
}

/// The bars and dashes left of `x` in the first layer that has some.
fn beside(case: &mut Case, x: f32) -> Vec<(f32, f32)> {
    let scene = case.scene(true);
    let lines = scene.layers.iter().flat_map(|layer| &layer.under);
    lines
        .filter(|quad| quad.rect.width <= 3.0 && quad.rect.x < x && quad.rect.x > x - 8.4)
        .map(|quad| (quad.rect.x, quad.rect.width))
        .collect()
}

#[test]
fn bars_keep_a_gap_and_the_rule_shows_on_them() {
    for on in [false, true] {
        let mut case = every_block((560.0, 1000.0)).keys("esc esc C-w k g g");
        if on {
            case = case.code_blocks();
        }
        case.scene(true);
        let x = case.text_area(case.editor.focused()).x;
        let lines = beside(&mut case, x);
        assert!(lines.contains(&(x - 6.0, 3.0)), "{on} {lines:?}");
        assert!(
            lines.iter().all(|(at, width)| at + width <= x - 2.99),
            "{on} {lines:?}"
        );
        let last_bar = lines.iter().rposition(|&(_, width)| width > 2.5);
        let first_dash = lines.iter().position(|&(_, width)| width < 2.5);
        assert_eq!(first_dash.is_some(), on, "{lines:?}");
        if on {
            assert!(last_bar < first_dash, "{lines:?}");
        }
    }
}

/// A turn with `told`, `seconds` after the last of it.
fn at_work(size: (f32, f32), told: Vec<Event>, seconds: u64) -> Case {
    let mut case = conversation_in(size);
    let now = Instant::now() + Duration::from_secs(5);
    case.editor.agent_events(1, told, now);
    case.editor
        .tick_activities(now + Duration::from_secs(seconds));
    case.parsed()
}

#[test]
fn a_row_says_that_the_agent_thinks() {
    let told = || vec![started(), Event::Step(Step::Thinks(Some(297)))];
    assert_snapshot!(at_work(SIZE, told(), 8).snapshot(true));
    assert_snapshot!(at_work(SIZE, told(), 9).snapshot(true));
}

#[test]
fn a_row_names_a_call_in_a_narrow_window() {
    let told = vec![Event::ToolCall(ToolCall {
        id: "a".to_owned(),
        action: shell("make", "Run all the tests of the project once again"),
        parent: None,
    })];
    assert_snapshot!(at_work((300.0, 460.0), told, 75).snapshot(true));
}

#[test]
fn the_row_stands_below_a_rendered_answer() {
    let text = "## Why\n\nThe **limit** is fixed.\n\n```rust\nlet tries = 3;\n```";
    let told = vec![
        started(),
        Event::Step(Step::Writes),
        Event::Text(Text {
            block: 1,
            part: Part::Whole(text.to_owned()),
            parent: None,
        }),
    ];
    assert_snapshot!(at_work(SIZE, told, 2).snapshot(true));
}

fn conversation_view(case: &Case) -> ViewId {
    let (prompt, mut views) = (case.editor.focused(), case.editor.views());
    let found = views.find(|(id, _)| *id != prompt);
    found.unwrap_or_else(|| panic!("no conversation")).0
}

fn seconds_from_now(seconds: u64) -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    now.as_secs() + seconds
}

/// A conversation with the box, its account and limits known, and an answer
/// whose lines go under the box.
fn with_status(size: (f32, f32)) -> Case {
    let mut case = conversation_in(size).with_agent_status();
    let account = |name: &str| AgentAccount {
        name: name.to_owned(),
        folder: PathBuf::from("/h").join(name),
    };
    case.editor.set_agent_accounts(AgentAccounts {
        named: vec![account("work"), account("home")],
        own: Some(PathBuf::from("/h/work")),
        default: None,
        login: None,
    });
    type_text(&mut case, "Go.");
    let mut case = case.keys("ret");
    let window = |span, used, resets, state| Window {
        span,
        used: Some(used),
        resets: Some(resets),
        state,
    };
    let week = seconds_from_now(29 * 3600 + 1800);
    let told = vec![
        Event::Started(Session {
            id: "s".to_owned(),
            model: "claude-opus-5-6".to_owned(),
            folder: "/w/net".to_owned(),
            version: String::new(),
            mode: Mode::Ask,
        }),
        Event::Limits(Limits {
            state: LimitState::Allowed,
            windows: vec![
                window(Span::FiveHours, 0.95, 5, None),
                window(Span::Week, 0.78, week, None),
                window(Span::WeekOf("Opus".to_owned()), 0.92, week, None),
            ],
            extra: false,
        }),
        context(),
        Event::Text(Text {
            block: 1,
            part: Part::Whole("The count comes from the settings now. ".repeat(30)),
            parent: None,
        }),
        Event::End(End::Stopped),
    ];
    events(&mut case, told);
    let view = conversation_view(&case);
    case.editor
        .scroll_view_to(view, 0)
        .unwrap_or_else(|err| panic!("{err}"));
    case
}

#[test]
fn the_status_box() {
    assert_snapshot!(with_status((700.0, 560.0)).snapshot(true));
}

#[test]
fn the_status_box_in_less_and_less_room() {
    let mut boxes = Vec::new();
    for size in [
        (700.0, 400.0),
        (500.0, 560.0),
        (500.0, 300.0),
        (200.0, 560.0),
    ] {
        let mut case = with_status(size);
        boxes.push(format!("{size:?}\n{}", case.layer(3)));
    }
    assert_snapshot!(boxes.join("\n"));
}

#[test]
fn the_pointer_finds_the_status_box_and_what_is_beside_it() {
    let mut case = with_status((700.0, 560.0));
    case.scene(true);
    let view = conversation_view(&case);
    let area = case.text_area(view);
    let (right, top) = (area.x + area.width, area.y);
    assert_eq!(
        case.hit((right - 60.0, top + 40.0)),
        Hit::AgentStatus { view }
    );
    for point in [
        (right - 60.0, top + 4.0),
        (area.x + 20.0, top + 40.0),
        (right - 60.0, area.y + area.height - 30.0),
    ] {
        assert!(matches!(case.hit(point), Hit::Text { .. }), "{point:?}");
    }
    assert!(matches!(
        case.hit((right - 4.0, top + 40.0)),
        Hit::Scrollbar { .. }
    ));
}

/// Starts `Serve the docs`, a helper agent with a step, and two that end: one
/// done and one failed.
fn start_tasks(case: &mut Case) {
    let task = |id: &str, what: &str| Task {
        id: id.to_owned(),
        what: what.to_owned(),
        ambient: false,
    };
    let (serve, find) = (
        task("a", "Serve the docs"),
        task("h", "helper agent: Find the callers"),
    );
    let (build, test) = (task("b", "Build it"), task("t", "Run the tests"));
    let ended = |id: &str, how| Event::TaskEnded {
        task: id.to_owned(),
        call: None,
        how: Some(how),
    };
    let step = Event::TaskStep {
        task: "h".to_owned(),
        what: "Reading progress.rs".to_owned(),
    };
    let now = Instant::now() + Duration::from_secs(5);
    for (event, seconds) in [
        (Event::Tasks(vec![serve.clone()]), 0),
        (
            Event::Tasks(vec![serve.clone(), find.clone(), build, test]),
            700,
        ),
        (step, 700),
        (ended("b", TaskEnd::Done), 720),
        (ended("t", TaskEnd::Failed), 760),
        (Event::Tasks(vec![serve, find]), 760),
    ] {
        let now = now + Duration::from_secs(seconds);
        case.editor.agent_events(1, vec![event], now);
    }
}

fn with_both(size: (f32, f32)) -> Case {
    let mut case = with_status(size);
    case.editor.set_agent_tasks_box(true);
    start_tasks(&mut case);
    let view = conversation_view(&case);
    case.editor
        .scroll_view_to(view, 0)
        .unwrap_or_else(|err| panic!("{err}"));
    case
}

#[test]
fn the_box_with_the_tasks_under_the_status_box() {
    assert_snapshot!(with_both((700.0, 760.0)).layer(3));
}

#[test]
fn the_box_with_the_tasks_alone() {
    let mut case = conversation_in((700.0, 560.0)).with_agent_tasks();
    start_tasks(&mut case);
    assert_snapshot!(case.layer(3));
}

#[test]
fn the_box_with_the_tasks_in_less_and_less_room() {
    let mut boxes = Vec::new();
    for size in [
        (700.0, 400.0),
        (700.0, 340.0),
        (700.0, 300.0),
        (360.0, 560.0),
    ] {
        let mut case = conversation_in(size).with_agent_tasks();
        start_tasks(&mut case);
        boxes.push(format!("{size:?}\n{}", case.layer(3)));
    }
    assert_snapshot!(boxes.join("\n"));
}

#[test]
fn the_pointer_finds_each_task() {
    let mut case = with_both((700.0, 760.0));
    case.scene(true);
    let view = conversation_view(&case);
    let area = case.text_area(view);
    let x = area.x + area.width - 60.0;
    let hits: Vec<Hit> = (0..320_u16)
        .map(|y| case.hit((x, area.y + f32::from(y))))
        .collect();
    let mut found: Vec<Option<u64>> = hits
        .iter()
        .filter_map(|hit| match hit {
            Hit::AgentTasks { view: of, task } if *of == view => Some(*task),
            _ => None,
        })
        .collect();
    found.dedup();
    let shown = case.editor.agent_tasks_box(view);
    let mut tasks = shown.map_or_default(|shown| shown.tasks);
    assert_eq!(tasks.len(), 6);
    tasks.dedup();
    assert_eq!(found, tasks);
    let first = |wanted: fn(&Hit) -> bool| hits.iter().position(wanted);
    let status = first(|hit| matches!(hit, Hit::AgentStatus { .. }));
    let box_of_tasks = first(|hit| matches!(hit, Hit::AgentTasks { .. }));
    assert!(status < box_of_tasks, "{status:?} {box_of_tasks:?}");
    let between = box_of_tasks.map(|y| hits[y - 1]);
    assert!(matches!(between, Some(Hit::Text { .. })), "{between:?}");
}
