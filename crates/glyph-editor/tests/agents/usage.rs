use std::time::{SystemTime, UNIX_EPOCH};

use glyph_agent::{
    Cause, Causes, Fill, Login, PlanLimits, PlanUse, Share, Span, Taken, Usage, Window,
};
use glyph_config::AgentAccount;
use glyph_editor::{AgentAccounts, Place};

use super::*;

const PAGE: &str = "Claude usage";
const HOUR: u64 = 3_600;

fn soon() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    now.as_secs() + HOUR
}

fn window(span: Span, used: f64, resets: u64) -> Window {
    Window {
        span,
        used: Some(used),
        resets: Some(resets),
        state: None,
    }
}

fn limits(windows: Vec<Window>) -> Event {
    Event::Limits(Limits {
        state: LimitState::Allowed,
        windows,
        extra: false,
    })
}

fn near(used: f64, resets: u64) -> Event {
    Event::Limits(Limits {
        state: LimitState::Warning,
        windows: vec![Window {
            state: Some(LimitState::Warning),
            ..window(Span::FiveHours, used, resets)
        }],
        extra: false,
    })
}

fn context(share: f64) -> Event {
    Event::Context {
        id: "1".to_owned(),
        context: Ok(Fill {
            share: Some(share),
            ..Fill::default()
        }),
    }
}

fn usage(id: &str, five_hours: f64, causes: Option<Causes>) -> Event {
    Event::Usage {
        id: id.to_owned(),
        usage: Ok(Box::new(Usage {
            taken: Some(Taken {
                lines: Some((48, 12)),
                ..Taken::default()
            }),
            plan: PlanUse::Plan(PlanLimits {
                name: Some("pro".to_owned()),
                windows: vec![window(Span::FiveHours, five_hours, soon())],
                extra: None,
            }),
            causes,
        })),
    }
}

fn long_conversations() -> Causes {
    Causes {
        day: vec![Share {
            cause: Cause::LongConversations,
            share: 0.38,
        }],
        week: Vec::new(),
    }
}

/// An agent asked about usage: its number, account and first messages.
type Probe = (u64, Option<PathBuf>, Vec<Vec<u8>>);

impl Talk {
    fn usage(&mut self) {
        self.now += PAUSE;
        run(&mut self.editor, "exp_agents_usage", 1, self.now);
    }

    fn parts(&self) -> Vec<String> {
        self.editor
            .agent_status(self.document("prompt to Claude"))
            .map_or_default(|status| status.usage)
    }

    /// What was asked since the last call: of the agents under way, and of
    /// those started for it.
    fn usage_asked(&mut self) -> (Vec<Vec<u8>>, Vec<Probe>) {
        let (mut asked, mut probes) = (Vec::new(), Vec::new());
        for request in self.all_requests() {
            match request {
                AgentRequest::Ask { message, .. } => asked.push(message),
                AgentRequest::AskUsage {
                    ask,
                    account,
                    first,
                    last,
                } => {
                    assert_eq!(last, glyph_agent::usage("causes", true));
                    probes.push((ask, account, first));
                }
                _ => {}
            }
        }
        (asked, probes)
    }

    /// A conversation with a turn that is over.
    fn rested() -> Self {
        let mut talk = Self::started();
        talk.keys("g o ret");
        talk.sent();
        talk.event(Event::End(End::Done));
        talk
    }

    fn page(&mut self) -> String {
        self.editor.take_requests();
        self.text_of(PAGE)
    }

    fn two_accounts(&mut self) {
        let account = |name: &str| AgentAccount {
            name: name.to_owned(),
            folder: PathBuf::from("/h").join(name),
        };
        self.editor.set_agent_accounts(AgentAccounts {
            named: vec![account("home"), account("work")],
            own: Some(PathBuf::from("/h/home")),
            default: Some(PathBuf::from("/h/home")),
            login: None,
        });
    }
}

#[test]
fn the_status_line_has_what_is_known() {
    let mut talk = Talk::started();
    assert_eq!(talk.parts(), Vec::<String>::new());
    talk.event(limits(vec![
        window(Span::FiveHours, 0.42, soon()),
        window(Span::Week, 0.18, soon()),
    ]));
    assert_eq!(talk.parts(), ["5h 42%", "week 18%"]);
    talk.event(context(0.31));
    assert_eq!(talk.parts(), ["5h 42%", "week 18%", "context 31%"]);
    talk.event(limits(vec![window(Span::FiveHours, 0.9, 5)]));
    assert_eq!(talk.parts(), ["week 18%", "context 31%"]);
}

#[test]
fn without_a_plan_only_the_context_shows() {
    let mut talk = Talk::started();
    talk.event(limits(vec![window(Span::FiveHours, 0.42, soon())]));
    talk.event(context(0.31));
    talk.event(Event::Usage {
        id: "limits".to_owned(),
        usage: Ok(Box::new(Usage {
            plan: PlanUse::None,
            ..Usage::default()
        })),
    });
    assert_eq!(talk.parts(), ["context 31%"]);
}

#[test]
fn a_limit_that_is_near_is_said_once_until_it_resets() {
    let mut talk = Talk::started();
    talk.event(limits(vec![window(Span::FiveHours, 0.7, soon())]));
    assert_eq!(talk.editor.message(), None);
    talk.event(near(0.8, soon()));
    let message = talk.editor.message().unwrap_or_default().to_owned();
    assert!(
        message.starts_with("80% of the five-hour limit is used, it resets "),
        "{message}"
    );
    talk.keys("esc");
    talk.editor.set_message("other");
    talk.event(near(0.9, soon()));
    assert_eq!(talk.editor.message(), Some("other"));
}

#[test]
fn a_limit_near_again_after_its_reset_is_said_again() {
    let mut talk = Talk::started();
    talk.event(near(0.8, 5));
    talk.editor.set_message("other");
    talk.event(near(0.85, soon()));
    let message = talk.editor.message().unwrap_or_default();
    assert!(
        message.starts_with("85% of the five-hour limit"),
        "{message}"
    );
}

#[test]
fn the_context_is_asked_for_after_each_turn_and_the_limits_only_in_view() {
    let mut talk = Talk::started();
    for _ in 0..2 {
        talk.keys("g o ret");
        talk.sent();
        talk.now += Duration::from_mins(2);
        talk.event(Event::End(End::Done));
        assert_eq!(
            talk.usage_asked(),
            (vec![glyph_agent::context("1")], Vec::new())
        );
    }
}

#[test]
fn turns_ask_for_the_limits_at_most_once_a_minute() {
    let mut talk = Talk::rested();
    talk.usage();
    talk.usage_asked();
    let context = glyph_agent::context("1");
    let both = [context, glyph_agent::usage("limits", false)];
    talk.event(Event::End(End::Done));
    assert_eq!(talk.usage_asked().0, both[..1]);
    talk.now += Duration::from_mins(1);
    talk.event(Event::End(End::Done));
    assert_eq!(talk.usage_asked().0, both);
    talk.event(Event::End(End::Done));
    assert_eq!(talk.usage_asked().0, both[..1]);
    talk.keys("r");
    assert_eq!(talk.usage_asked().0, both);
}

#[test]
fn the_page_without_a_conversation_starts_an_agent_only_asked() {
    let mut talk = Talk::new();
    talk.usage();
    let (asked, probes) = talk.usage_asked();
    assert_eq!(asked, Vec::<Vec<u8>>::new());
    let [(ask, None, first)] = probes.as_slice() else {
        panic!("{probes:?}");
    };
    let expected = [
        glyph_agent::login("limits"),
        glyph_agent::usage("limits", false),
    ];
    assert_eq!(*first, expected);
    assert!(talk.page().contains("asks Claude Code…"));
    let login = Event::Login {
        id: "limits".to_owned(),
        login: Ok(Login::Plan),
    };
    talk.editor
        .agent_usage_events(*ask, vec![login, usage("limits", 0.42, None)]);
    let page = talk.page();
    assert!(page.contains("Plan Pro · as of "), "{page}");
    assert!(page.contains("░  42%  resets "), "{page}");
    assert!(page.contains("reads this week's conversations"), "{page}");
    assert!(!page.contains("This conversation"), "{page}");
    talk.editor.agent_usage_events(
        *ask,
        vec![usage("causes", 0.42, Some(long_conversations()))],
    );
    talk.editor.agent_usage_over(*ask, None);
    let page = talk.page();
    assert!(page.contains("long conversations"), "{page}");
    assert!(!page.contains("reads this week"), "{page}");
}

#[test]
fn an_agent_under_way_is_asked_for_the_limits() {
    let mut talk = Talk::rested();
    talk.usage_asked();
    talk.usage();
    let (asked, probes) = talk.usage_asked();
    let expected = [
        glyph_agent::context("1"),
        glyph_agent::usage("limits", false),
    ];
    assert_eq!(asked, expected);
    let [(_, None, first)] = probes.as_slice() else {
        panic!("{probes:?}");
    };
    assert_eq!(*first, [glyph_agent::login("limits")]);
    talk.event(usage("limits", 0.42, None));
    let page = talk.page();
    assert!(page.contains("## This conversation: go"), "{page}");
    assert!(page.contains("+48 -12"), "{page}");
}

#[test]
fn an_agent_that_ends_answers_nothing_more() {
    let mut talk = Talk::rested();
    talk.usage();
    assert!(talk.page().contains("asks Claude Code…"));
    talk.editor.agent_ended(1, AgentEnd::Missing);
    let page = talk.page();
    assert!(
        page.contains("No answer about the limits: Claude ended"),
        "{page}"
    );
}

#[test]
fn the_page_says_why_there_is_no_answer() {
    for (end, why) in [
        (AgentEnd::Missing, "claude was not found"),
        (AgentEnd::NotStarted("no".to_owned()), "did not start: no"),
        (
            AgentEnd::Ended {
                reason: "it did not answer within 20 s".to_owned(),
                stderr: vec!["a".to_owned(), "b".to_owned()],
            },
            "it did not answer within 20 s, b",
        ),
    ] {
        let mut talk = Talk::new();
        talk.usage();
        let ask = talk.usage_asked().1[0].0;
        talk.editor.agent_usage_over(ask, Some(end));
        let page = talk.page();
        assert!(page.contains(why), "{page}");
        assert!(!page.contains("What used"), "{page}");
        talk.keys("r");
        assert_eq!(talk.usage_asked().1.len(), 1);
    }
}

#[test]
fn a_page_closed_during_a_request_does_not_come_back() {
    let mut talk = Talk::new();
    talk.usage();
    let ask = talk.usage_asked().1[0].0;
    talk.editor
        .run_typed("bc", talk.now)
        .unwrap_or_else(|err| panic!("{err}"));
    assert!(
        talk.all_requests()
            .contains(&AgentRequest::EndUsage { ask })
    );
    talk.editor
        .agent_usage_events(ask, vec![usage("limits", 0.42, None)]);
    talk.editor.agent_usage_over(ask, None);
    talk.editor.take_requests();
    assert!(talk.editor.documents().all(|(_, doc)| doc.name() != PAGE));
}

#[test]
fn the_command_goes_to_the_page_there_is() {
    let mut talk = Talk::rested();
    talk.usage();
    talk.usage_asked();
    let page = talk.document(PAGE);
    run(&mut talk.editor, "exp_agents_list", 1, talk.now);
    talk.keys("ret");
    assert_ne!(talk.editor.focused_view().document(), page);
    talk.usage();
    assert_eq!(talk.document(PAGE), page);
    assert_eq!(talk.editor.focused_view().document(), page);
    assert_eq!(talk.usage_asked(), (Vec::new(), Vec::new()));
}

#[test]
fn the_page_takes_the_place_of_the_conversation_not_of_the_prompt() {
    let mut talk = Talk::started();
    let (conversation, prompt) = (talk.view("Claude"), talk.view("prompt to Claude"));
    assert_eq!(talk.editor.focused(), prompt);
    talk.usage();
    assert_eq!(talk.editor.focused(), conversation);
    assert_eq!(talk.view(PAGE), conversation);
    assert_eq!(talk.view("prompt to Claude"), prompt);
    assert_eq!(talk.editor.mode(), Mode::Normal);
}

#[test]
fn asking_again_keeps_the_line_of_the_cursor() {
    let mut talk = Talk::new();
    talk.usage();
    let ask = talk.usage_asked().1[0].0;
    talk.editor
        .agent_usage_events(ask, vec![usage("limits", 0.42, None)]);
    talk.page();
    let line = |talk: &Talk| {
        let text = talk.text_of(PAGE);
        let head = talk.editor.focused_view().selection().primary().head;
        let before: String = text.chars().take(head).collect();
        let line = before.matches('\n').count();
        text.lines().nth(line).unwrap_or_default().to_owned()
    };
    for _ in 0..40 {
        if line(&talk).starts_with("five hours") {
            break;
        }
        talk.keys("j");
    }
    talk.keys("l l");
    let before = line(&talk);
    assert!(before.contains("42%"), "{before}");
    talk.editor
        .agent_usage_events(ask, vec![usage("limits", 0.55, None)]);
    talk.editor
        .agent_usage_events(ask, vec![usage("causes", 0.55, Some(long_conversations()))]);
    talk.editor.agent_usage_over(ask, None);
    talk.page();
    let after = line(&talk);
    assert!(
        after.starts_with("five hours") && after.contains("55%"),
        "{after}"
    );
}

#[test]
fn accounts_have_their_own_numbers_and_their_conversations_the_same() {
    let mut talk = Talk::new();
    talk.two_accounts();
    for (conversation, account) in [(1, "home"), (2, "home"), (3, "work")] {
        talk.open();
        for request in talk.all_requests() {
            if let AgentRequest::Account { root } = request {
                let folder = PathBuf::from("/h").join(account);
                talk.editor.agent_account(&root, Some(&folder));
            }
        }
        talk.editor.agent_trust(Path::new(ROOT), true);
        talk.keys("g o ret");
        talk.editor.take_requests();
        assert_eq!(talk.parts_of(conversation), Vec::<String>::new());
    }
    talk.editor.agent_events(
        1,
        vec![limits(vec![window(Span::Week, 0.18, soon())])],
        talk.now,
    );
    assert_eq!(talk.parts_of(1), ["week 18%"]);
    assert_eq!(talk.parts_of(2), ["week 18%"]);
    assert_eq!(talk.parts_of(3), Vec::<String>::new());
    talk.usage();
    let page = talk.page();
    assert!(page.contains("## Limits: home"), "{page}");
    assert!(page.contains("## Limits: work"), "{page}");
}

impl Talk {
    /// The parts in the status line of the `n`th conversation opened.
    fn parts_of(&self, n: usize) -> Vec<String> {
        let prompts: Vec<DocumentId> = self
            .editor
            .documents()
            .filter(|(_, doc)| doc.name().starts_with("prompt to Claude"))
            .map(|(id, _)| id)
            .collect();
        let status = self.editor.agent_status(prompts[n - 1]);
        status.map_or_default(|status| status.usage)
    }
}

#[test]
fn every_account_named_is_asked() {
    let mut talk = Talk::new();
    talk.two_accounts();
    talk.usage();
    let folders: Vec<_> = talk
        .usage_asked()
        .1
        .into_iter()
        .map(|(_, account, first)| (account, first.len()))
        .collect();
    assert_eq!(
        folders,
        [
            (Some(PathBuf::from("/h/home")), 2),
            (Some(PathBuf::from("/h/work")), 2)
        ]
    );
}

#[test]
fn the_page_closes_with_the_experiment() {
    let mut talk = Talk::new();
    talk.usage();
    talk.editor.open_file(
        PathBuf::from("/w/a"),
        glyph_editor::FileText::new(glyph_core::Rope::new()),
        Place::Focused,
    );
    let ask = talk.usage_asked().1[0].0;
    talk.editor.set_experiments(Experiments::none(EXPERIMENTS));
    assert!(talk.editor.documents().all(|(_, doc)| doc.name() != PAGE));
    assert!(
        talk.all_requests()
            .contains(&AgentRequest::EndUsage { ask })
    );
    let off = talk
        .editor
        .run("exp_agents_usage", glyph_editor::Invocation::new(talk.now));
    assert!(matches!(off, Err(EditorError::ExperimentOff(_))), "{off:?}");
    assert_eq!(talk.all_requests(), []);
}
