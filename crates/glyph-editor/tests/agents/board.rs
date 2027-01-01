use std::collections::BTreeSet;

use glyph_agent::{Fill, Span, Window};
use glyph_editor::{AgentReport, ConversationReport, LimitSpan, Standing};

use super::plans::choice;
use super::several::session;
use super::*;
use serde_json::json;

const PAGE: &str = "Claude in all projects";

fn other(id: u64, stands: Standing) -> ConversationReport {
    ConversationReport {
        id,
        first: Some(format!("other {id}")),
        account: None,
        model: None,
        mode: "auto".to_owned(),
        context: None,
        used: 0,
        stands,
        since: None,
        question: None,
        step: None,
        tasks: 0,
    }
}

fn editor(project: &str, conversations: Vec<ConversationReport>) -> AgentReport {
    AgentReport {
        project: project.to_owned(),
        place: format!("~/{project}"),
        accounts: Vec::new(),
        conversations,
    }
}

impl Talk {
    fn board(&mut self) {
        self.now += PAUSE;
        run(&mut self.editor, "agent_dashboard", 1, self.now);
    }

    fn hears(&mut self, name: &str, report: Option<AgentReport>) {
        self.editor.agent_told(name, report);
        self.editor.take_requests();
    }

    fn follows(&mut self) -> Vec<AgentRequest> {
        let mut requests = self.all_requests();
        requests.retain(|request| {
            matches!(
                request,
                AgentRequest::WatchEditors
                    | AgentRequest::LeaveEditors
                    | AgentRequest::OpenElsewhere { .. }
            )
        });
        requests
    }

    fn cursor_row(&self) -> String {
        let view = self.editor.view(self.view(PAGE));
        let at = view.map(|view| view.selection().primary());
        let at = at.map_or(0, |range| range.anchor.min(range.head));
        let text = self.text_of(PAGE);
        let line = text.chars().take(at).filter(|&c| c == '\n').count();
        text.lines().nth(line).unwrap_or_default().to_owned()
    }

    /// Goes down to the line with `part`.
    fn down_to(&mut self, part: &str) {
        self.keys("g g");
        for _ in 0..30 {
            if self.cursor_row().contains(part) {
                return;
            }
            self.keys("j");
        }
        panic!("no line with {part}: {}", self.text_of(PAGE));
    }

    fn only(&mut self) -> ConversationReport {
        let mut report = self.editor.agent_report(self.now);
        assert_eq!(report.conversations.len(), 1);
        report.conversations.remove(0)
    }
}

#[test]
fn other_editors_are_followed_while_the_page_is_in_view() {
    let mut talk = Talk::new();
    talk.board();
    assert!(talk.cursor_row().starts_with(PAGE));
    assert_eq!(talk.follows(), [AgentRequest::WatchEditors]);
    talk.hears("x", Some(editor("fleet", vec![other(7, Standing::Ready)])));
    assert!(talk.text_of(PAGE).contains("fleet\n  ● ready"));
    assert_eq!(talk.follows(), []);
    run(&mut talk.editor, "buffer_close", 1, talk.now);
    assert_eq!(talk.follows(), [AgentRequest::LeaveEditors]);
    talk.hears("x", Some(editor("late", Vec::new())));
    talk.board();
    assert_eq!(talk.follows(), [AgentRequest::WatchEditors]);
    assert!(!talk.text_of(PAGE).contains("fleet"));
    assert!(!talk.text_of(PAGE).contains("late"));
}

#[test]
fn an_editor_that_ended_or_is_not_there_leaves_the_page() {
    let mut talk = Talk::new();
    talk.board();
    for name in ["x", "y"] {
        talk.hears(name, Some(editor(&format!("project-{name}"), Vec::new())));
    }
    talk.hears("x", None);
    assert!(!talk.text_of(PAGE).contains("project-x"));
    assert!(talk.text_of(PAGE).contains("project-y"));
    talk.editor.agent_editors(&BTreeSet::new());
    talk.editor.take_requests();
    assert!(!talk.text_of(PAGE).contains("project-y"));
}

#[test]
fn ret_goes_to_a_conversation_of_this_editor() {
    let mut talk = Talk::started();
    talk.keys("g o ret");
    talk.sent();
    talk.editor.set_mode(Mode::Normal);
    talk.board();
    assert!(talk.text_of(PAGE).contains("working"));
    talk.down_to("● working");
    talk.keys("ret");
    let focused = talk.editor.focused_document().name();
    assert!(focused.starts_with("prompt to Claude"), "{focused}");
}

#[test]
fn ret_asks_another_editor_for_its_conversation_or_a_window() {
    let mut talk = Talk::new();
    talk.board();
    let asks = ConversationReport {
        question: Some("run `make`".to_owned()),
        ..other(7, Standing::NeedsUser)
    };
    talk.hears("x", Some(editor("fleet", vec![asks])));
    talk.follows();
    let asked = |conversation| {
        [AgentRequest::OpenElsewhere {
            editor: "x".to_owned(),
            conversation,
        }]
    };
    for (row, conversation) in [
        ("needs you  ", Some(7)),
        ("asks: run `make`", Some(7)),
        ("fleet", None),
    ] {
        talk.down_to(row);
        talk.keys("ret");
        assert_eq!(talk.follows(), asked(conversation), "{row}");
    }
    talk.keys("g g ret");
    assert_eq!(talk.follows(), []);
    let message = talk.editor.message();
    assert_eq!(message, Some("no conversation or project is on this line"));
    talk.down_to("no conversation");
    talk.keys("ret");
    assert_eq!(talk.editor.message(), Some("you are in this project"));
}

#[test]
fn the_cursor_stays_on_its_conversation_when_rows_move() {
    let mut talk = Talk::new();
    talk.board();
    let both = |first, second| {
        Some(editor(
            "fleet",
            vec![other(1, first), other(2, second), other(3, Standing::Ready)],
        ))
    };
    talk.hears("x", both(Standing::Ready, Standing::Ready));
    talk.down_to("other 2");
    talk.hears(
        "a",
        Some(editor("another", vec![other(9, Standing::Ready)])),
    );
    assert!(talk.cursor_row().contains("other 2"));
    talk.hears("x", both(Standing::Ready, Standing::NeedsUser));
    assert!(talk.cursor_row().contains("other 2"));
    let left = vec![other(1, Standing::Ready), other(3, Standing::Ready)];
    talk.hears("x", Some(editor("fleet", left)));
    assert!(
        talk.cursor_row().contains("other 1"),
        "{}",
        talk.cursor_row()
    );
}

#[test]
fn time_wakes_only_a_page_in_view_with_a_time_that_changes() {
    let mut talk = Talk::new();
    talk.board();
    talk.hears("x", Some(editor("fleet", vec![other(1, Standing::Ready)])));
    assert_eq!(talk.editor.activity_deadline(talk.now), None);
    let works = ConversationReport {
        since: Some(0),
        ..other(1, Standing::Works)
    };
    talk.hears("x", Some(editor("fleet", vec![works])));
    let wakes = talk.editor.activity_deadline(talk.now);
    assert!(wakes.is_some_and(|at| at <= talk.now + Duration::from_secs(1)));
    run(&mut talk.editor, "buffer_close", 1, talk.now);
    assert_eq!(talk.editor.activity_deadline(talk.now), None);
}

#[test]
fn a_report_says_how_a_conversation_stands() {
    let mut talk = Talk::new();
    talk.open();
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), false);
    let untrusted = talk.only();
    assert_eq!(untrusted.stands, Standing::NeedsUser);
    assert_eq!(untrusted.first, None);
    assert_eq!(
        untrusted.question.as_deref(),
        Some("whether to start in this folder")
    );
    talk.keys("y");
    talk.types_in_manual();
    talk.requests();
    assert_eq!(talk.only().stands, Standing::Ready);
    talk.keys("g o ret");
    talk.sent();
    talk.event(session("s"));
    talk.event(Event::Context {
        id: "1".to_owned(),
        context: Ok(Fill {
            share: Some(0.5),
            ..Fill::default()
        }),
    });
    let works = talk.only();
    assert_eq!(works.stands, Standing::Works);
    assert_eq!(works.first.as_deref(), Some("go"));
    assert_eq!(works.step.as_deref(), Some("waiting for the model"));
    assert_eq!(works.context, Some(0.5));
    assert!(works.since.is_some());
    assert_eq!(talk.only(), works);
    talk.asks("q", "make\nmake install");
    let asks = talk.only();
    assert_eq!(asks.stands, Standing::NeedsUser);
    assert_eq!(asks.question.as_deref(), Some("run `make…`"));
    assert_eq!((asks.step, asks.since), (None, None));
}

#[test]
fn a_report_says_what_is_to_be_chosen_and_how_a_turn_ended() {
    let mut talk = Talk::started();
    talk.keys("g o ret");
    talk.sent();
    talk.event(choice(
        &json!([{"question": "Which\nport?", "header": "Port",
        "multiSelect": false, "options": [{"label": "80", "description": ""}]}]),
    ));
    assert_eq!(talk.only().question.as_deref(), Some("Which\\nport?"));
    talk.event(failed(FailureKind::Limit, "no more"));
    assert_eq!(talk.only().stands, Standing::LimitReached);
}

#[test]
fn a_report_has_parked_conversations_and_the_accounts_known() {
    let mut talk = Talk::three();
    talk.event(Event::Limits(Limits {
        state: LimitState::Allowed,
        windows: vec![
            Window {
                span: Span::Week,
                used: Some(0.3),
                resets: None,
                state: None,
            },
            Window {
                span: Span::Other("x".to_owned()),
                used: Some(0.3),
                resets: None,
                state: None,
            },
        ],
        extra: false,
    }));
    let report = talk.editor.agent_report(talk.now);
    assert_eq!(report.project, "w");
    assert_eq!(report.place, ROOT);
    let mut ids: Vec<u64> = report.conversations.iter().map(|open| open.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, [1, 2, 3]);
    assert_eq!(report.accounts.len(), 1);
    let limits = &report.accounts[0].limits;
    assert_eq!(limits.len(), 1);
    assert_eq!(limits[0].of, LimitSpan::Week);
}

#[test]
fn a_conversation_is_shown_for_another_editor() {
    let mut talk = Talk::three();
    assert!(talk.editor.has_agent(1));
    assert!(!talk.editor.has_agent(9));
    talk.editor.show_agent_here(1);
    let said = talk.editor.focused_document().name();
    assert!(said.starts_with("prompt to Claude"), "{said}");
}
