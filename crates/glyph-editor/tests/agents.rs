use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use glyph_agent::{
    Action, End, Event, FailureKind, LimitState, Limits, Mode as AgentMode, Part, Question,
    Session, Text, ToolCall, ToolResult,
};
use glyph_config::KeySequence;
use glyph_editor::{
    AgentEnd, AgentRequest, Axis, DocumentId, Editor, KeyPress, Mode, Place, PromptKind, Request,
    ViewId,
};
use glyph_remote::Target;

use crate::common::{EditorBuilder, run};

mod accounts;
mod background;
mod board;
mod boxes;
mod changes;
mod comments;
mod files;
mod looks;
mod modes;
mod page;
mod plans;
mod progress;
mod rendered;
mod review;
mod rules;
mod several;
mod slash;
mod status_box;
mod step_row;
mod stop;
mod talk;
mod tasks_box;
mod usage;
mod views;

const ROOT: &str = "/w";
/// Longer than an open question ignores keys and than typing pauses.
const PAUSE: Duration = Duration::from_secs(2);

/// An editor and a clock that moves on before every step.
struct Talk {
    editor: Editor,
    now: Instant,
}

impl Talk {
    /// A window of 40 rows at the project.
    fn new() -> Self {
        let mut editor = EditorBuilder::new()
            .default_keymap()
            .dirs(ROOT)
            .text("file\n")
            .in_place()
            .size(40, 80)
            .build();
        editor.take_requests();
        Self {
            editor,
            now: Instant::now(),
        }
    }

    /// A conversation in a trusted folder, its views given their sizes, in
    /// the mode `manual` with the prompt in insert mode.
    fn started() -> Self {
        let mut talk = Self::begun();
        talk.types_in_manual();
        talk
    }

    /// The same as it begins by itself.
    fn begun() -> Self {
        let mut talk = Self::new();
        talk.open();
        talk.requests();
        talk.editor.agent_trust(Path::new(ROOT), true);
        talk.size(30);
        assert_eq!(talk.requests(), []);
        talk
    }

    fn types_in_manual(&mut self) {
        for _ in 0..2 {
            run(&mut self.editor, "agent_mode", 1, self.now);
        }
        self.editor.set_message("");
        self.editor.set_mode(Mode::Insert);
    }

    /// Where a file opens without taking the place of the conversation.
    fn place_beside(&self) -> Place {
        let of_agent = |view: &glyph_editor::View| {
            let doc = self.editor.document(view.document());
            doc.is_ok_and(|doc| doc.name().contains("Claude"))
        };
        if self.editor.views().all(|(_, view)| of_agent(view)) {
            Place::Split {
                from: self.editor.focused(),
                axis: Axis::Vertical,
            }
        } else {
            Place::Focused
        }
    }

    fn open(&mut self) {
        run(&mut self.editor, "agent_new", 1, self.now);
    }

    /// Gives the conversation's view `rows`.
    fn size(&mut self, rows: usize) {
        let (conversation, prompt) = (self.view("Claude"), self.view("prompt to Claude"));
        for (view, rows) in [(conversation, rows), (prompt, 5)] {
            self.editor
                .set_view_size(view, rows, 80)
                .unwrap_or_else(|err| panic!("{err}"));
        }
    }

    fn document(&self, name: &str) -> DocumentId {
        self.editor
            .documents()
            .find(|(_, doc)| {
                let shown = doc.name();
                shown == name || shown.starts_with(&format!("{name}: "))
            })
            .unwrap_or_else(|| panic!("no {name}"))
            .0
    }

    fn view(&self, name: &str) -> ViewId {
        let document = self.document(name);
        self.editor
            .views()
            .find(|(_, view)| view.document() == document)
            .unwrap_or_else(|| panic!("no view of {name}"))
            .0
    }

    fn text_of(&self, name: &str) -> String {
        self.editor
            .document(self.document(name))
            .map_or_default(|doc| doc.text().to_string())
    }

    fn said(&self) -> String {
        self.text_of("Claude")
    }

    fn typed(&self) -> String {
        self.text_of("prompt to Claude")
    }

    /// Keys pressed at once after a pause.
    fn keys(&mut self, keys: &str) {
        self.now += PAUSE;
        self.quick_keys(keys);
    }

    fn quick_keys(&mut self, keys: &str) {
        let sequence = KeySequence::parse(keys).unwrap_or_else(|err| panic!("{err}"));
        for key in sequence.keys() {
            let text = match key.code {
                glyph_config::KeyCode::Char(c) if key.mods.is_empty() => Some(c.to_string()),
                _ => None,
            };
            let press = KeyPress {
                text,
                ..KeyPress::new(*key)
            };
            self.editor
                .key(&press, self.now)
                .unwrap_or_else(|err| panic!("{keys}: {err}"));
        }
    }

    fn event(&mut self, event: Event) {
        self.now += PAUSE;
        self.editor.agent_events(1, vec![event], self.now);
    }

    /// Goes back to the current conversation, to type.
    fn back(&mut self) {
        run(&mut self.editor, "agent_list", 1, self.now);
        self.editor.take_requests().iter().for_each(|request| {
            assert!(!matches!(
                request,
                Request::Agent(AgentRequest::Send { .. })
            ));
        });
        self.keys("ret");
        self.editor.set_mode(Mode::Insert);
    }

    /// Those made since the last call, but for the start of the process,
    /// what is to be kept and what is asked about usage and commands.
    fn requests(&mut self) -> Vec<AgentRequest> {
        let mut requests = self.all_requests();
        requests.retain(|request| {
            !matches!(
                request,
                AgentRequest::Start { .. } | AgentRequest::Keep { .. }
            ) && !matches!(request, AgentRequest::Ask { message, .. } if !is_mode(message))
        });
        requests
    }

    fn all_requests(&mut self) -> Vec<AgentRequest> {
        self.editor
            .take_requests()
            .into_iter()
            .filter_map(|request| match request {
                Request::Agent(request) => Some(request),
                _ => None,
            })
            .collect()
    }

    /// The messages sent to the agent since the last call.
    fn sent(&mut self) -> Vec<Vec<u8>> {
        let mut sent = Vec::new();
        loop {
            let requests = self.requests();
            if requests.is_empty() {
                return sent;
            }
            for request in requests {
                match request {
                    AgentRequest::Send {
                        conversation: 1,
                        message,
                    }
                    | AgentRequest::Ask {
                        conversation: 1,
                        message,
                    } => sent.push(message),
                    AgentRequest::Snapshot { step, .. } => {
                        self.editor.agent_snapshot(step, Err("not here".to_owned()));
                    }
                    other => panic!("{other:?}"),
                }
            }
        }
    }

    fn asks(&mut self, id: &str, command: &str) {
        self.event(question(id, command));
    }

    fn question_is_open(&self) -> bool {
        self.editor
            .prompt()
            .is_some_and(|prompt| matches!(prompt.kind(), PromptKind::AgentQuestion { .. }))
    }

    fn state(&self) -> String {
        self.editor
            .agent_status(self.document("prompt to Claude"))
            .unwrap_or_else(|| panic!("no status"))
            .text
    }
}

fn is_mode(message: &[u8]) -> bool {
    String::from_utf8_lossy(message).contains("set_permission_mode")
}

fn closed() -> [AgentRequest; 2] {
    let conversation = 1;
    [
        AgentRequest::End { conversation },
        AgentRequest::Leave { conversation },
    ]
}

fn question(id: &str, command: &str) -> Event {
    Event::Question(Question {
        id: id.to_owned(),
        call: format!("call-{id}"),
        action: Action::Command {
            command: command.to_owned(),
            note: None,
            background: false,
            unsandboxed: false,
            more: Vec::new(),
        },
        reason: None,
        path: None,
        careful: false,
        rules: Vec::new(),
        keeps: None,
    })
}

fn piece(block: u64, text: &str) -> Event {
    Event::Text(Text {
        block,
        part: Part::Piece(text.to_owned()),
        parent: None,
    })
}

fn whole(block: u64, text: &str) -> Event {
    Event::Text(Text {
        block,
        part: Part::Whole(text.to_owned()),
        parent: None,
    })
}

fn failed(kind: FailureKind, message: &str) -> Event {
    Event::End(End::Failed {
        kind,
        message: message.to_owned(),
    })
}

#[test]
fn nothing_starts_without_a_yes() {
    let mut talk = Talk::new();
    talk.open();
    let root = PathBuf::from(ROOT);
    assert_eq!(
        talk.requests(),
        [AgentRequest::Trusted { root: root.clone() }]
    );
    talk.editor.agent_trust(Path::new(ROOT), false);
    assert_eq!(talk.requests(), []);
    assert!(talk.said().starts_with("**Start Claude in /w?**"));
    for other in ["ret", "space", "a", "Y"] {
        talk.keys(other);
        assert_eq!(talk.requests(), [], "{other}");
        assert_eq!(
            talk.editor.prompt().map(|prompt| prompt.kind().clone()),
            Some(PromptKind::AgentTrust)
        );
    }
    talk.keys("y");
    assert_eq!(
        talk.requests(),
        [AgentRequest::Trust { root: root.clone() },]
    );
    assert_eq!(talk.said(), "");
    assert_eq!(talk.editor.mode(), Mode::Normal);
    talk.keys("i h i ret");
    assert_eq!(
        talk.all_requests()[0],
        AgentRequest::Start {
            conversation: 1,
            root,
            session: None,
            account: None,
            rules: Vec::new(),
        }
    );
}

#[test]
fn a_no_starts_nothing_and_closes_the_conversation() {
    for no in ["n", "esc", "C-c"] {
        let mut talk = Talk::new();
        talk.open();
        talk.requests();
        talk.editor.agent_trust(Path::new(ROOT), false);
        talk.keys(no);
        assert_eq!(talk.requests(), [], "{no}");
        assert_eq!(talk.editor.documents().count(), 1, "{no}");
        assert_eq!(talk.editor.views().count(), 1, "{no}");
        assert_eq!(talk.editor.mode(), Mode::Normal, "{no}");
    }
}

#[test]
fn an_answer_for_a_folder_left_opens_nothing() {
    let mut talk = Talk::new();
    talk.editor.agent_trust(Path::new(ROOT), true);
    assert_eq!(talk.requests(), []);
    talk.open();
    talk.requests();
    talk.editor.agent_trust(Path::new("/other"), true);
    assert_eq!(talk.requests(), []);
    talk.editor.leave_project();
    talk.editor.agent_trust(Path::new(ROOT), true);
    assert_eq!(talk.requests(), []);
}

#[test]
fn a_remote_glyph_starts_none() {
    let mut talk = Talk::new();
    let target = Target::parse(b"ssh://host/w").unwrap_or_else(|err| panic!("{err}"));
    talk.editor.set_remote(Some(&target));
    let commands: Vec<&str> = talk
        .editor
        .registry()
        .iter()
        .map(|command| command.name)
        .filter(|name| name.starts_with("agent_"))
        .filter(|name| !matches!(*name, "agent_dashboard" | "agent_next_waiting"))
        .collect();
    assert_eq!(commands.len(), 29);
    for command in commands {
        talk.editor.set_message("");
        talk.do_command(command);
        assert_eq!(
            talk.editor.message(),
            Some("agents are not available over ssh"),
            "{command}"
        );
        assert_eq!(talk.requests(), [], "{command}");
    }
    talk.do_command("agent_next_waiting");
    assert_eq!(talk.requests(), [AgentRequest::FindWaiting { ask: 1 }]);
}

#[test]
fn a_prompt_is_sent_with_ret_and_broken_with_alt_ret() {
    let mut talk = Talk::started();
    talk.keys("ret");
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.keys("h i A-ret y o u");
    assert_eq!(talk.typed(), "hi\nyou");
    talk.keys("ret");
    assert_eq!(talk.sent(), [glyph_agent::prompt("hi\nyou")]);
    assert_eq!(talk.typed(), "");
    assert_eq!(talk.said(), "> hi\n> you");
    assert_eq!(talk.state(), "Claude · manual · waiting for the model");
    talk.event(piece(1, "Good "));
    talk.event(piece(1, "day"));
    assert_eq!(talk.said(), "> hi\n> you\n\nGood day");
    talk.event(whole(1, "Hello!"));
    talk.event(Event::End(End::Done));
    assert_eq!(talk.said(), "> hi\n> you\n\nHello!\n\nDone in 0:08");
    assert_eq!(talk.state(), "Claude · manual · ready");
    talk.keys("esc u");
    assert_eq!(talk.typed(), "hi\nyou");
}

#[test]
fn a_typed_prompt_is_nothing_to_save() {
    let mut talk = Talk::started();
    talk.keys("h i");
    assert_eq!(talk.editor.modified_documents(), []);
    let prompt = talk.document("prompt to Claude");
    assert!(!talk.editor.tabs().contains(&prompt));
    assert!(talk.editor.tabs().contains(&talk.document("Claude")));
}

#[test]
fn a_command_runs_only_after_a_yes() {
    let mut talk = Talk::started();
    talk.asks("q", "make\nmake install");
    assert!(talk.question_is_open());
    assert!(talk.said().contains("    make\n    make install"));
    for other in ["ret", "space", "a", "Y", "tab"] {
        talk.keys(other);
        assert!(talk.question_is_open(), "{other}");
    }
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.keys("y");
    assert_eq!(talk.sent(), [glyph_agent::allow("q", "call-q")]);
    assert_eq!(
        talk.said(),
        "- run `make…` · allowed · running\n    $ make\n      make install"
    );
    assert!(!talk.question_is_open());
}

#[test]
fn a_no_carries_its_reason() {
    let mut talk = Talk::started();
    talk.asks("q", "make");
    talk.asks("r", "make install");
    talk.keys("n");
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.keys("u s e space j u s t ret");
    assert_eq!(talk.sent(), [glyph_agent::deny("q", "call-q", "use just")]);
    assert!(
        talk.said()
            .starts_with("- run `make` · refused: use just\n")
    );
    assert!(talk.question_is_open());
    talk.keys("n ret");
    assert_eq!(
        talk.sent(),
        [glyph_agent::deny("r", "call-r", "The user refused this.")]
    );
    assert!(talk.said().ends_with("\n- run `make install` · refused"));
}

#[test]
fn esc_leaves_a_question_open_for_ret() {
    let mut talk = Talk::started();
    talk.asks("q", "make");
    talk.keys("esc");
    assert_eq!(talk.editor.prompt(), None);
    assert_eq!(talk.state(), "Claude · manual · asks");
    talk.keys("ret");
    assert!(talk.question_is_open());
    talk.keys("n");
    talk.keys("esc");
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.keys("esc");
    let conversation = talk.view("Claude");
    talk.editor
        .focus(conversation)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.keys("ret");
    assert!(talk.question_is_open());
}

#[test]
fn keys_of_a_text_being_typed_answer_nothing() {
    let mut talk = Talk::started();
    talk.keys("a backspace");
    talk.editor
        .agent_events(1, vec![question("q", "make")], talk.now);
    assert!(!talk.question_is_open());
    talk.quick_keys("y e s");
    assert_eq!(talk.typed(), "yes");

    let mut talk = Talk::started();
    talk.asks("q", "make");
    assert!(talk.question_is_open());
    for _ in 0..5 {
        talk.now += Duration::from_millis(200);
        talk.quick_keys("y");
        assert!(talk.question_is_open());
    }
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
}

#[test]
fn a_question_does_not_take_the_keys_of_another_view() {
    let mut talk = Talk::started();
    talk.keys("esc");
    let conversation = talk.document("Claude");
    let other = talk.editor.open_document("x".into(), None);
    talk.editor
        .open_view(other)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.asks("q", "make");
    assert_eq!(talk.editor.prompt(), None);
    assert!(
        talk.editor
            .message()
            .is_some_and(|message| message.contains("asks a question"))
    );
    talk.keys("y");
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.open();
    assert!(
        talk.editor
            .views()
            .any(|(_, view)| view.document() == conversation)
    );
    talk.keys("ret");
    assert!(talk.question_is_open());
}

#[test]
fn a_question_taken_back_is_closed() {
    let mut talk = Talk::started();
    talk.asks("q", "make");
    talk.event(Event::Withdrawn("q".to_owned()));
    assert_eq!(talk.editor.prompt(), None);
    assert_eq!(talk.said(), "- run `make` · not answered");
    talk.keys("y");
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());

    let mut talk = Talk::started();
    talk.asks("q", "make");
    talk.keys("n");
    talk.event(Event::End(End::Stopped));
    assert_eq!(talk.editor.prompt(), None);
    assert_eq!(
        talk.said(),
        "- run `make` · not answered\n\nStopped · 1 call"
    );
}

#[test]
fn a_question_longer_than_the_view_says_so() {
    let mut talk = Talk::started();
    talk.size(10);
    talk.asks("q", &"line\n".repeat(50));
    let label = talk
        .editor
        .prompt()
        .map_or_default(|prompt| prompt.label().to_owned());
    assert!(label.contains("lines, read them all above"), "{label}");
}

#[test]
fn what_cannot_be_read_is_refused() {
    let mut talk = Talk::started();
    talk.event(Event::Malformed {
        reason: "x".to_owned(),
        raw: "{".to_owned(),
        request: Some("m".to_owned()),
    });
    talk.event(Event::Unknown {
        kind: "x".to_owned(),
        raw: "{}".to_owned(),
        request: Some("u".to_owned()),
    });
    talk.event(Event::TooLong {
        request: Some("t".to_owned()),
    });
    let refused = "Glyph cannot read this request, so it was refused.";
    assert_eq!(
        talk.sent(),
        ["m", "u", "t"].map(|id| glyph_agent::refuse(id, refused))
    );
    assert_eq!(talk.editor.prompt(), None);
}

#[test]
fn unreadable_messages_are_counted_in_one_line() {
    let mut talk = Talk::started();
    let nonsense = || Event::Malformed {
        reason: String::new(),
        raw: String::new(),
        request: None,
    };
    talk.event(nonsense());
    assert_eq!(talk.said(), "A message of Claude could not be read.");
    talk.event(nonsense());
    talk.event(Event::TooLong { request: None });
    talk.event(Event::Unknown {
        kind: "news".to_owned(),
        raw: String::new(),
        request: None,
    });
    assert_eq!(talk.said(), "3 messages of Claude could not be read.");
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
}

#[test]
fn calls_are_rows_and_say_when_they_failed() {
    let mut talk = Talk::started();
    for (id, path) in [("a", "/w/x"), ("b", "/w/y")] {
        talk.event(Event::ToolCall(ToolCall {
            id: id.to_owned(),
            action: Action::Read {
                path: path.to_owned(),
            },
            parent: None,
        }));
    }
    for (call, failed) in [("a", true), ("b", false), ("gone", true)] {
        talk.event(Event::ToolResult(ToolResult {
            call: call.to_owned(),
            text: "no file".to_owned(),
            failed,
            changes: None,
            parent: None,
        }));
    }
    assert_eq!(
        talk.said(),
        "- read `x` · failed 0:04: no file\n- read `y` · done 0:04"
    );
}

#[test]
fn stopping_interrupts_the_turn_and_keeps_the_conversation() {
    let mut talk = Talk::new();
    run(&mut talk.editor, "agent_stop", 1, talk.now);
    assert_eq!(talk.editor.message(), Some("no conversation is open"));
    let mut talk = Talk::started();
    run(&mut talk.editor, "agent_stop", 1, talk.now);
    assert_eq!(talk.editor.message(), Some("Claude is not working"));
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.event(piece(1, "a"));
    run(&mut talk.editor, "agent_stop", 1, talk.now);
    assert_eq!(talk.sent(), [glyph_agent::stop_turn("glyph-stop-1")]);
    assert_eq!(talk.state(), "Claude · manual · stopping");
    talk.event(Event::ToolCall(ToolCall {
        id: "c".to_owned(),
        action: Action::Read {
            path: "x".to_owned(),
        },
        parent: None,
    }));
    talk.event(Event::ToolResult(ToolResult {
        call: "c".to_owned(),
        text: "The user doesn't want to proceed".to_owned(),
        failed: true,
        changes: None,
        parent: None,
    }));
    assert!(
        talk.said().ends_with("- read `x` · stopped"),
        "{}",
        talk.said()
    );
    assert_eq!(talk.state(), "Claude · manual · stopping");
    talk.event(Event::Answered {
        id: "glyph-stop-1".to_owned(),
        error: Some("busy".to_owned()),
    });
    assert!(talk.said().ends_with("Claude could not be stopped: busy"));
    assert_eq!(talk.state(), "Claude · manual · waiting for the model 0:02");
    talk.event(Event::End(End::Stopped));
    assert_eq!(talk.state(), "Claude · manual · ready");
}

#[test]
fn failures_say_what_to_do() {
    let mut talk = Talk::started();
    talk.event(failed(FailureKind::Login, "Not logged in"));
    assert!(
        talk.said()
            .contains("sign in by running claude in a terminal.**\n\n    Not logged in")
    );
    talk.event(Event::Limits(Limits {
        state: LimitState::Reached,
        windows: vec![glyph_agent::Window {
            span: glyph_agent::Span::FiveHours,
            used: Some(1.0),
            resets: Some(1_800_000_000),
            state: None,
        }],
        extra: false,
    }));
    talk.event(failed(FailureKind::Limit, "limit"));
    assert!(
        talk.said()
            .contains("The usage limit is reached, it resets at ")
    );
    talk.event(failed(FailureKind::Limit, "limit"));
    assert!(talk.said().contains("The usage limit is reached.**"));
    talk.event(failed(FailureKind::Other, "overloaded"));
    assert!(
        talk.said()
            .ends_with("**Claude failed.**\n\n    overloaded")
    );
    assert_eq!(talk.state(), "Claude · manual · failed");
}

#[test]
fn a_process_that_ended_leaves_the_text_and_the_prompt() {
    for (end, said) in [
        (AgentEnd::Missing, "claude was not found"),
        (
            AgentEnd::NotStarted("no memory".to_owned()),
            "did not start: no memory",
        ),
        (
            AgentEnd::Ended {
                reason: "exit status: 3".to_owned(),
                stderr: vec!["bad\u{1b}".to_owned()],
            },
            "Claude ended: exit status: 3. Your next prompt starts it again.**\n\n    bad\\u{1b}",
        ),
    ] {
        let mut talk = Talk::started();
        talk.asks("q", "make");
        talk.editor.agent_ended(1, end);
        assert!(talk.said().contains(said), "{}", talk.said());
        assert_eq!(talk.editor.prompt(), None);
        assert_eq!(talk.state(), "Claude · manual · failed");
        assert_eq!(talk.requests(), []);
        talk.keys("h i ret");
        assert_eq!(talk.typed(), "");
        assert_eq!(
            talk.all_requests()[0],
            AgentRequest::Start {
                conversation: 1,
                root: PathBuf::from(ROOT),
                session: None,
                account: None,
                rules: Vec::new(),
            }
        );
        assert!(talk.said().contains(said), "{}", talk.said());
        assert!(talk.said().ends_with("> hi"), "{}", talk.said());
    }
}

#[test]
fn another_mode_is_shown_and_warned_about() {
    let mut talk = Talk::started();
    let session = |mode| {
        Event::Started(Session {
            id: String::new(),
            model: String::new(),
            folder: String::new(),
            version: String::new(),
            mode,
        })
    };
    talk.event(session(AgentMode::Ask));
    assert_eq!(talk.said(), "");
    talk.event(session(AgentMode::Everything));
    talk.event(session(AgentMode::Everything));
    assert_eq!(
        talk.said(),
        "**Claude is in the mode never asks now and may act without asking.**"
    );
    assert_eq!(
        talk.state(),
        "Claude · never asks · waiting for the model 0:04"
    );
}

#[test]
fn closing_either_document_ends_the_agent() {
    for name in ["Claude", "prompt to Claude"] {
        let mut talk = Talk::started();
        talk.keys("h i ret");
        talk.sent();
        talk.keys("esc");
        let view = talk.view(name);
        talk.editor
            .focus(view)
            .unwrap_or_else(|err| panic!("{err}"));
        talk.keys(": b c ret");
        assert_eq!(talk.requests(), closed(), "{name}");
        assert_eq!(talk.editor.documents().count(), 1, "{name}");
        assert_eq!(talk.editor.views().count(), 1, "{name}");
    }
    let mut talk = Talk::started();
    talk.keys("h i ret");
    talk.sent();
    talk.editor.leave_project();
    assert_eq!(talk.requests(), closed());
    let mut talk = Talk::started();
    talk.editor.leave_project();
    assert_eq!(talk.requests(), [], "nothing ran");
}

#[test]
fn closing_the_views_keeps_the_agent() {
    let mut talk = Talk::started();
    talk.keys("esc");
    let other = talk.editor.open_document("x".into(), None);
    talk.editor
        .open_view(other)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.editor.close_other_views();
    assert_eq!(talk.requests(), []);
    talk.event(piece(1, "still here"));
    talk.open();
    assert_eq!(talk.requests(), []);
    assert_eq!(talk.said(), "still here");
    assert_eq!(talk.editor.views().count(), 2);
    assert_eq!(talk.editor.focused(), talk.view("prompt to Claude"));
}

#[test]
fn a_reader_at_the_end_follows_and_one_above_stays() {
    let mut talk = Talk::started();
    talk.size(10);
    let lines = |n: usize| "line\n".repeat(n);
    talk.event(piece(1, &lines(50)));
    let view = talk.view("Claude");
    let top = |talk: &Talk| {
        talk.editor
            .view(view)
            .map_or(0, |view| view.top_row(talk.said().lines().count() + 1))
    };
    let end = top(&talk);
    assert!(end >= 40, "{end}");
    talk.event(piece(1, &lines(10)));
    assert_eq!(top(&talk), end + 10);
    talk.editor
        .scroll_view(view, -30)
        .unwrap_or_else(|err| panic!("{err}"));
    let read = top(&talk);
    talk.event(piece(1, &lines(10)));
    talk.event(whole(1, &format!("{}changed", lines(90))));
    assert_eq!(top(&talk), read);
    talk.keys("h i ret");
    assert!(top(&talk) > 80);
}

#[test]
fn without_a_project_there_is_nowhere_to_start() {
    let mut talk = Talk::new();
    talk.editor
        .set_directories(PathBuf::from(ROOT), PathBuf::new());
    talk.open();
    assert_eq!(talk.requests(), []);
    assert!(
        talk.editor
            .message()
            .is_some_and(|message| message.contains("open a project first"))
    );
}
