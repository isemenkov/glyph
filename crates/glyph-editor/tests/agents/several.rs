use glyph_agent::Past;
use glyph_core::{Revision, Rope};
use glyph_editor::{FileText, Found, Place, Resumed, SavedConversation};

use super::review::{changed, id, snapshot};
use super::*;
use crate::picker::{answer, type_text};

const HALF_HOUR: Duration = Duration::from_mins(30);

fn command(id: &str, command: &str) -> Event {
    Event::ToolCall(ToolCall {
        id: id.to_owned(),
        action: Action::Command {
            command: command.to_owned(),
            note: None,
            background: command.ends_with('&'),
            unsandboxed: false,
            more: Vec::new(),
        },
        parent: None,
    })
}

fn edit(id: &str) -> Event {
    Event::ToolCall(ToolCall {
        id: id.to_owned(),
        action: Action::Write {
            path: "/w/a.rs".to_owned(),
            text: "a\n".to_owned(),
        },
        parent: None,
    })
}

pub(super) fn session(id: &str) -> Event {
    Event::Started(Session {
        id: id.to_owned(),
        model: String::new(),
        folder: String::new(),
        version: String::new(),
        mode: AgentMode::Ask,
    })
}

fn earlier(session: &str, first: &str) -> Found {
    Found {
        session: session.to_owned(),
        first: first.to_owned(),
        used: 0,
        edited: Some(2),
        kept: Some("folder".to_owned()),
        resumable: true,
        account: None,
    }
}

impl Talk {
    /// Conversations 1 to 3, each named by its prompt; 3 is current.
    pub(super) fn three() -> Self {
        let mut talk = Self::started();
        for prompt in ["o n e ret", "t w o ret", "t h r e e ret"] {
            if prompt != "o n e ret" {
                talk.another();
            }
            talk.keys(prompt);
            for request in talk.all_requests() {
                if let AgentRequest::Snapshot { step, .. } = request {
                    talk.editor.agent_snapshot(step, Err("not here".to_owned()));
                }
            }
        }
        talk.all_requests();
        talk
    }

    fn another(&mut self) {
        self.open();
        self.requests();
        self.editor.agent_trust(Path::new(ROOT), true);
    }

    pub(super) fn event_in(&mut self, conversation: u64, event: Event) {
        self.now += PAUSE;
        self.editor
            .agent_events(conversation, vec![event], self.now);
    }

    /// The states and first prompts listed.
    fn listed(&self) -> Vec<(String, String)> {
        let Some(picker) = self.editor.picker() else {
            return Vec::new();
        };
        (0..picker.len())
            .filter_map(|n| {
                let cells = &picker.row(n)?.0.cells;
                Some((cells[0].text.to_string(), cells[1].text.to_string()))
            })
            .collect()
    }

    fn lists(&mut self, found: Vec<Found>) {
        self.keys("esc");
        self.command("exp_agents_list");
        let ask = self
            .all_requests()
            .into_iter()
            .find_map(|request| match request {
                AgentRequest::List { ask, .. } => Some(ask),
                _ => None,
            });
        self.editor
            .agent_conversations(ask.unwrap_or_default(), Ok(found));
    }

    /// Goes to the first row of the open list that has `prompt`.
    pub(super) fn picks(&mut self, prompt: &str) {
        self.now += PAUSE;
        type_text(&mut self.editor, prompt);
        answer(&mut self.editor);
        self.keys("ret");
    }

    fn at(&self) -> String {
        self.editor.focused_document().name()
    }

    fn resumes(resumed: Result<Resumed, String>) -> Self {
        let mut talk = Self::resuming();
        talk.editor.agent_resumed(1, resumed);
        talk
    }

    /// An earlier conversation chosen from the list, in a trusted folder,
    /// its text not read yet.
    fn resuming() -> Self {
        let mut talk = Self::new();
        talk.lists(vec![earlier("s1", "fix it")]);
        talk.keys("ret");
        assert_eq!(
            talk.requests(),
            [AgentRequest::Trusted {
                root: PathBuf::from(ROOT)
            }]
        );
        talk.editor.agent_trust(Path::new(ROOT), true);
        assert_eq!(
            talk.all_requests(),
            [AgentRequest::Resume {
                conversation: 1,
                root: PathBuf::from(ROOT),
                session: "s1".to_owned(),
                kept: Some("folder".to_owned()),
                account: None,
            }]
        );
        assert!(talk.state().ends_with("reads the earlier text"));
        talk.keys("n o ret");
        assert_eq!(talk.requests(), []);
        talk
    }

    fn conversation_kept(&mut self) -> SavedConversation {
        self.all_requests()
            .into_iter()
            .rev()
            .find_map(|request| match request {
                AgentRequest::Keep { saved, .. } => Some(*saved),
                _ => None,
            })
            .unwrap_or_else(|| panic!("nothing kept"))
    }
}

fn row(state: &str, first: &str) -> (String, String) {
    (state.to_owned(), first.to_owned())
}

#[test]
fn the_list_shows_who_waits_works_and_rests() {
    let mut talk = Talk::three();
    talk.event_in(1, Event::End(End::Done));
    talk.event_in(2, question("q", "make"));
    talk.lists(vec![
        earlier("s1", "old"),
        Found {
            kept: None,
            ..earlier("s2", "typed")
        },
        Found {
            resumable: false,
            ..earlier("s3", "gone")
        },
    ]);
    assert_eq!(
        talk.listed(),
        [
            row("waits for you", "two"),
            row("waiting for the model 0:06", "three"),
            row("ready", "one"),
            row("closed", "old"),
            row("from a terminal", "typed"),
            row("cannot be resumed", "gone"),
        ]
    );
    talk.event_in(1, failed(FailureKind::Other, "x"));
    talk.event_in(3, Event::End(End::Done));
    talk.requests();
    assert!(talk.listed().contains(&row("failed", "one")));
    assert!(talk.listed().contains(&row("ready", "three")));
}

#[test]
fn the_list_opens_from_the_prompt_too() {
    let mut talk = Talk::three();
    assert_eq!(talk.editor.mode(), Mode::Insert);
    talk.do_command("exp_agents_list");
    assert_eq!(talk.listed().len(), 3);
    talk.picks("one");
    assert_eq!(talk.at(), "prompt to Claude: one");
    assert_eq!(talk.editor.mode(), Mode::Insert);
}

#[test]
fn the_one_that_waits_is_named_and_gone_to() {
    let mut talk = Talk::three();
    assert_eq!(talk.editor.agent_waiting(), None);
    talk.event_in(1, question("q1", "make"));
    assert_eq!(
        talk.editor.message(),
        Some("\"one\" asks a question, exp_agents_next_waiting goes there")
    );
    assert_eq!(
        talk.editor.agent_waiting().as_deref(),
        Some("waits for you: \"one\"")
    );
    talk.event_in(2, question("q2", "make"));
    assert!(
        talk.editor
            .agent_waiting()
            .is_some_and(|text| text.starts_with("wait for you: ") && text.ends_with(" and 1 more"))
    );
    talk.command("exp_agents_next_waiting");
    assert_eq!(talk.at(), "prompt to Claude: one");
    assert!(talk.question_is_open());
    assert_eq!(talk.editor.views().count(), 2);
    talk.keys("y");
    assert_eq!(
        talk.requests().last(),
        Some(&AgentRequest::Send {
            conversation: 1,
            message: glyph_agent::allow("q1", "call-q1"),
        })
    );
    talk.command("exp_agents_next_waiting");
    assert_eq!(talk.at(), "prompt to Claude: two");
    talk.keys("y");
    talk.requests();
    talk.command("exp_agents_next_waiting");
    assert_eq!(talk.editor.message(), Some("no conversation waits for you"));
}

#[test]
fn a_prompt_goes_to_the_conversation_in_view() {
    let mut talk = Talk::three();
    talk.lists(Vec::new());
    talk.picks("two");
    talk.requests();
    assert_eq!(talk.at(), "prompt to Claude: two");
    talk.event_in(2, Event::End(End::Done));
    talk.event_in(3, piece(1, "elsewhere"));
    talk.requests();
    talk.keys("m o r e ret");
    assert!(talk.requests().iter().any(|request| matches!(
        request,
        AgentRequest::Snapshot {
            conversation: 2,
            ..
        }
    )));
    assert_eq!(
        talk.text_of("Claude: two"),
        "> two\n\nDone in 0:10\n\n> more"
    );
    assert!(talk.text_of("Claude: three").ends_with("elsewhere"));
}

#[test]
fn closing_one_keeps_the_others() {
    let mut talk = Talk::three();
    talk.keys("esc : b c ret");
    let ended: Vec<AgentRequest> = talk
        .requests()
        .into_iter()
        .filter(|request| matches!(request, AgentRequest::End { .. }))
        .collect();
    assert_eq!(ended, [AgentRequest::End { conversation: 3 }]);
    talk.event_in(3, piece(1, "late"));
    talk.lists(Vec::new());
    let mut left: Vec<String> = talk.listed().into_iter().map(|(_, first)| first).collect();
    left.sort();
    assert_eq!(left, ["one", "two"]);
}

#[test]
fn a_second_one_that_writes_is_warned_about_once_a_turn() {
    let mut talk = Talk::three();
    talk.event_in(1, edit("a"));
    assert!(!talk.text_of("Claude: one").contains("Careful"));
    talk.event_in(2, edit("b"));
    talk.event_in(2, question("q", "make"));
    let said = talk.text_of("Claude: two");
    assert_eq!(said.matches("Careful").count(), 1, "{said}");
    assert!(said.contains("the conversation \"one\" is changing files"));
    talk.event_in(1, Event::End(End::Done));
    talk.event_in(3, edit("c"));
    assert!(talk.text_of("Claude: three").contains("\"two\""));
    talk.event_in(2, Event::End(End::Done));
    talk.event_in(3, Event::End(End::Done));
    talk.keys("a ret");
    talk.event_in(3, edit("d"));
    let said = talk.text_of("Claude: three");
    assert_eq!(said.matches("Careful").count(), 1, "{said}");
}

#[test]
fn an_unused_process_ends_and_the_next_prompt_goes_on() {
    let mut talk = Talk::started();
    talk.keys("o n e ret");
    talk.sent();
    talk.event(session("s1"));
    assert_eq!(talk.editor.deadline(), None, "it works");
    talk.event(Event::End(End::Done));
    talk.requests();
    let last = talk.now;
    talk.editor.agent_snapshot(2, Ok(snapshot(2)));
    let due = talk.editor.deadline();
    assert_eq!(due, Some(last + HALF_HOUR));
    talk.editor.tick(last + HALF_HOUR.saturating_sub(PAUSE));
    assert_eq!(talk.requests(), []);
    talk.editor.tick(last + HALF_HOUR);
    assert_eq!(talk.requests(), [AgentRequest::End { conversation: 1 }]);
    assert_eq!(talk.editor.deadline(), None);
    assert_eq!(talk.state(), "Claude · manual · ready");
    talk.keys("m o r e ret");
    assert_eq!(
        talk.all_requests()[0],
        AgentRequest::Start {
            conversation: 1,
            root: PathBuf::from(ROOT),
            session: Some("s1".to_owned()),
            account: None,
            rules: Vec::new(),
        }
    );
}

#[test]
fn a_background_command_keeps_the_process() {
    let mut talk = Talk::started();
    talk.keys("o n e ret");
    talk.sent();
    talk.event(command("c", "serve &"));
    talk.event(Event::End(End::Done));
    assert_eq!(talk.editor.deadline(), None);
}

#[test]
fn text_of_the_next_process_goes_after_the_old_one() {
    let mut talk = Talk::started();
    talk.keys("o n e ret");
    talk.event(whole(0, "first"));
    talk.event(Event::End(End::Done));
    talk.editor.agent_ended(
        1,
        AgentEnd::Ended {
            reason: "gone".to_owned(),
            stderr: Vec::new(),
        },
    );
    talk.keys("t w o ret");
    talk.event(whole(0, "second"));
    let said = talk.said();
    assert!(said.contains("first"), "{said}");
    assert!(said.ends_with("> two\n\nsecond"), "{said}");
}

#[test]
fn a_step_cut_off_may_have_run() {
    let mut talk = Talk::started();
    talk.prompted(1);
    talk.event(command("c", "make"));
    talk.event(command("d", "true"));
    talk.event(Event::ToolResult(ToolResult {
        call: "d".to_owned(),
        text: String::new(),
        failed: false,
        parent: None,
    }));
    talk.editor.agent_ended(1, AgentEnd::Missing);
    let said = talk.said();
    assert!(
        said.contains("- run `make` · may have run\n- run `true` · done 0:02\n"),
        "{said}"
    );
    let asked = talk
        .requests()
        .into_iter()
        .find_map(|request| match request {
            AgentRequest::Review { ask, .. } => Some(ask),
            _ => None,
        });
    let Some(ask) = asked else {
        panic!("not compared");
    };
    assert_eq!(ask.from, id(1));
    let list = glyph_editor::ReviewList {
        root: PathBuf::from(ROOT),
        from: ask.from.clone(),
        lost: false,
        to: snapshot(2),
        files: vec![changed(glyph_editor::FileChange::Modified, "a.rs")],
        partly: std::collections::BTreeSet::new(),
        names: std::collections::BTreeMap::new(),
    };
    assert!(talk.editor.agent_review(ask.seq, Ok(list)));
    assert!(
        talk.said().contains("Changed since: a.rs."),
        "{}",
        talk.said()
    );
}

#[test]
fn an_earlier_conversation_is_shown_and_goes_on() {
    let past = vec![
        Past::Prompt("fix it".to_owned()),
        Past::Said(command("a", "make")),
        Past::Said(Event::ToolResult(ToolResult {
            call: "a".to_owned(),
            text: "exit 2".to_owned(),
            failed: true,
            parent: None,
        })),
        Past::Said(whole(0, "Done.")),
        Past::Stopped,
    ];
    let mut talk = Talk::resumes(Ok(Resumed {
        past: Some(past),
        ..Resumed::default()
    }));
    assert_eq!(
        talk.said(),
        "> fix it\n\n- run `make` · failed: exit 2\n\nDone.\n\nStopped."
    );
    assert_eq!(talk.at(), "prompt to Claude: fix it");
    assert_eq!(talk.typed(), "no");
    assert_eq!(talk.requests(), []);
    talk.keys("ret");
    assert_eq!(
        talk.all_requests()[0],
        AgentRequest::Start {
            conversation: 1,
            root: PathBuf::from(ROOT),
            session: Some("s1".to_owned()),
            account: None,
            rules: Vec::new(),
        }
    );
}

#[test]
fn what_is_kept_brings_the_review_back() {
    let mut talk = Talk::started();
    talk.prompted(1);
    talk.event(session("s1"));
    talk.event(edit("e"));
    talk.event(Event::ToolResult(ToolResult {
        call: "e".to_owned(),
        text: String::new(),
        failed: false,
        parent: None,
    }));
    talk.answered(2);
    let kept = talk.conversation_kept();
    assert_eq!((kept.session.as_str(), kept.first.as_str()), ("s1", "hi"));
    assert_eq!(kept.review.edited(), 1);
    let json = serde_json::to_string(&kept).unwrap_or_else(|err| panic!("{err}"));
    let read: SavedConversation = serde_json::from_str(&json).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(read, kept);

    let past = vec![Past::Said(command("c", "make")), Past::Lost("c".to_owned())];
    let mut talk = Talk::resumes(Ok(Resumed {
        review: Some(read.review),
        past: Some(past),
        cut: true,
    }));
    assert_eq!(
        talk.said(),
        "The start of the conversation is left out.\n\n- run `make` · may have run"
    );
    let since = talk.requests();
    assert!(
        matches!(since.as_slice(), [AgentRequest::Review { ask, .. }] if ask.from == id(2)),
        "{since:?}"
    );
    talk.keys("esc");
    talk.command("exp_agents_review");
    let review = talk.requests();
    assert!(
        matches!(review.as_slice(), [AgentRequest::Review { ask, .. }] if ask.reviewed == id(1)),
        "{review:?}"
    );
}

#[test]
fn one_without_its_text_takes_no_prompt() {
    let mut talk = Talk::resumes(Ok(Resumed::default()));
    assert!(talk.said().contains("cannot be resumed"));
    assert!(talk.state().ends_with("cannot be resumed"));
    talk.keys("ret");
    assert_eq!(talk.typed(), "no");
    assert_eq!(talk.all_requests(), []);
}

#[test]
fn one_open_elsewhere_closes_again() {
    let talk = Talk::resumes(Err("it is open in another Glyph".to_owned()));
    assert_eq!(talk.editor.message(), Some("it is open in another Glyph"));
    assert_eq!(talk.editor.documents().count(), 1);
}

#[test]
fn what_is_kept_stays_until_it_is_read_again() {
    let mut talk = Talk::resuming();
    let text = FileText::new(Rope::from_str("a\n"));
    let document = talk
        .editor
        .open_file(PathBuf::from("/w/a.rs"), text, Place::Focused);
    let keeps = |talk: &mut Talk| {
        talk.editor
            .mark_saved(document, Revision::ROOT)
            .unwrap_or_else(|err| panic!("{err}"));
        talk.all_requests()
            .iter()
            .any(|request| matches!(request, AgentRequest::Keep { .. }))
    };
    assert!(!keeps(&mut talk));
    talk.editor.agent_resumed(
        1,
        Ok(Resumed {
            past: Some(Vec::new()),
            ..Resumed::default()
        }),
    );
    assert!(keeps(&mut talk));
}
