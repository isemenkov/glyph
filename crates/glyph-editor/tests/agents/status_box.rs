use std::time::{SystemTime, UNIX_EPOCH};

use glyph_agent::{
    Fill, Login, ModelTokens, Plan, PlanLimits, PlanUse, Span, Taken, Task, Usage, Window,
};
use glyph_config::AgentAccount;
use glyph_editor::{AgentAccounts, AgentStatusBox, AgentTone, Found, Resumed};

use super::*;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// So many seconds from now and a bit, for a test that takes its time.
fn within(seconds: u64) -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    now.as_secs() + seconds + 30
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

fn both() -> Event {
    limits(vec![
        window(Span::Week, 0.18, within(DAY + 5 * HOUR)),
        window(Span::FiveHours, 0.64, within(2 * HOUR + 10 * MINUTE)),
    ])
}

fn context() -> Event {
    Event::Context {
        id: "1".to_owned(),
        context: Ok(Fill {
            share: Some(0.31),
            ..Fill::default()
        }),
    }
}

fn begins(model: &str) -> Event {
    Event::Started(Session {
        id: "s".to_owned(),
        model: model.to_owned(),
        folder: ROOT.to_owned(),
        version: String::new(),
        mode: AgentMode::Ask,
    })
}

fn told(plan: PlanUse) -> Event {
    Event::Usage {
        id: "limits".to_owned(),
        usage: Ok(Box::new(Usage {
            plan,
            ..Usage::default()
        })),
    }
}

/// Who was asked for the limits: the agents under way, and those started
/// for it with whether they are asked what used them too.
#[derive(Debug, Default, PartialEq)]
struct Asked {
    agents: Vec<u64>,
    started: Vec<(u64, bool)>,
    ended: Vec<u64>,
}

impl Talk {
    /// As `started`, with the box.
    fn boxed() -> Self {
        let mut talk = Self::started();
        talk.editor.set_agent_status(true);
        talk
    }

    /// The same with a turn under way.
    fn with_turn() -> Self {
        let mut talk = Self::boxed();
        talk.keys("g o ret");
        talk.sent();
        talk
    }

    fn status_box(&self) -> Option<AgentStatusBox> {
        self.editor.agent_status_box(self.view("Claude"))
    }

    /// The rows of the box, the two sides parted by ` | `.
    pub(super) fn box_rows(&self) -> Vec<String> {
        let rows = self.status_box().map_or_default(|shown| shown.rows);
        rows.iter()
            .map(|row| {
                if row.right.is_empty() {
                    row.left.trim_end().to_owned()
                } else {
                    format!("{} | {}", row.left.trim_end(), row.right)
                }
            })
            .collect()
    }

    fn standing(&self) -> String {
        let rows = self.box_rows();
        let first = rows.first().map_or("no box", |row| row.trim());
        first.to_owned()
    }

    pub(super) fn status_line(&self) -> (String, Vec<String>) {
        self.editor
            .agent_status(self.document("prompt to Claude"))
            .map_or_default(|status| (status.text, status.usage))
    }

    pub(super) fn box_sized(&mut self, rows: usize, columns: usize) {
        let view = self.view("Claude");
        self.editor
            .set_view_size(view, rows, columns)
            .unwrap_or_else(|err| panic!("{err}"));
    }

    fn limits_asked(&mut self) -> Asked {
        let mut asked = Asked::default();
        for request in self.all_requests() {
            match request {
                AgentRequest::Ask {
                    conversation,
                    message,
                } if message == glyph_agent::usage("limits", false) => {
                    asked.agents.push(conversation);
                }
                AgentRequest::AskUsage { ask, last, .. } => {
                    asked.started.push((ask, last.is_some()));
                }
                AgentRequest::EndUsage { ask } => asked.ended.push(ask),
                _ => {}
            }
        }
        asked
    }
}

#[test]
fn the_whole_box() {
    let mut talk = Talk::with_turn();
    talk.editor.set_agent_accounts(AgentAccounts {
        named: ["work", "home"]
            .map(|name| AgentAccount {
                name: name.to_owned(),
                folder: PathBuf::from("/h").join(name),
            })
            .to_vec(),
        own: Some(PathBuf::from("/h/work")),
        default: None,
        login: None,
    });
    talk.event(begins("claude-opus-5-6"));
    talk.event(both());
    talk.event(context());
    talk.event(Event::Tasks(vec![Task {
        id: "t".to_owned(),
        what: "watch".to_owned(),
        ambient: false,
    }]));
    let rows = talk.box_rows();
    assert!(rows[0].starts_with("  working 0:0"), "{rows:?}");
    assert!(rows[0].ends_with(" | work"), "{rows:?}");
    assert_eq!(
        rows[1..],
        [
            "Opus 5.6 · manual · 1 in background",
            "5h                    64% | 2 hours, 10 min",
            "week                  18% | 1 day, 5 hours",
            "context               31%",
        ]
    );
    let shown = talk.status_box().unwrap_or_else(|| panic!("no box"));
    assert!(shown.whole);
    assert_eq!(shown.cells, 42);
    let bar = shown.rows[2].bar.unwrap_or_else(|| panic!("no bar"));
    assert_eq!((bar.cell, bar.cells, bar.tone), (8, 12, AgentTone::Runs));
}

#[test]
fn how_it_stands() {
    let mut talk = Talk::boxed();
    assert_eq!(talk.standing(), "ready");
    talk.keys("g o ret");
    talk.sent();
    let begun = talk.now;
    talk.event(piece(1, "a"));
    let time = (talk.now - begun).as_secs();
    assert_eq!(talk.standing(), format!("working 0:0{time}"));
    talk.event(Event::End(End::Done));
    assert!(
        talk.standing().starts_with("done in 0:0"),
        "{}",
        talk.standing()
    );
    talk.keys("g o ret");
    talk.sent();
    run(&mut talk.editor, "agent_stop", 1, talk.now);
    assert_eq!(talk.standing(), "stopping");
    talk.event(Event::End(End::Stopped));
    assert_eq!(talk.standing(), "stopped");
    for (kind, says) in [
        (FailureKind::Limit, "limit reached"),
        (FailureKind::Other, "failed"),
        (FailureKind::Login, "failed"),
    ] {
        talk.keys("g o ret");
        talk.sent();
        talk.event(failed(kind, "no"));
        assert_eq!(talk.standing(), says);
    }
}

#[test]
fn an_agent_that_ended_failed_also_after_a_limit() {
    let mut talk = Talk::with_turn();
    talk.event(failed(FailureKind::Limit, "no"));
    assert_eq!(talk.standing(), "limit reached");
    talk.editor.agent_ended(1, AgentEnd::Missing);
    assert_eq!(talk.standing(), "failed");
}

#[test]
fn an_earlier_conversation_says_whether_it_goes_on() {
    let mut talk = Talk::new();
    talk.editor.set_agent_status(true);
    let found = Found {
        session: "old".to_owned(),
        first: "before".to_owned(),
        used: 0,
        edited: None,
        kept: None,
        resumable: true,
        account: None,
    };
    run(&mut talk.editor, "agent_list", 1, talk.now);
    let ask = talk
        .all_requests()
        .into_iter()
        .find_map(|request| match request {
            AgentRequest::List { ask, .. } => Some(ask),
            _ => None,
        })
        .unwrap_or_else(|| panic!("nothing listed"));
    talk.editor.agent_conversations(ask, Ok(vec![found]));
    talk.keys("b e f o r e ret");
    talk.editor.agent_trust(Path::new(ROOT), true);
    let pair: Vec<ViewId> = talk.editor.views().map(|(id, _)| id).collect();
    for id in pair {
        talk.editor
            .set_view_size(id, 30, 80)
            .unwrap_or_else(|err| panic!("{err}"));
    }
    let standing = |talk: &Talk| {
        let mut boxes = talk.editor.views();
        boxes.find_map(|(id, _)| talk.editor.agent_status_box(id))
    };
    let says =
        |talk: &Talk| standing(talk).map_or_default(|shown| shown.rows[0].left.trim().to_owned());
    assert_eq!(says(&talk), "reads the earlier text");
    talk.editor.agent_resumed(1, Ok(Resumed::default()));
    assert_eq!(says(&talk), "cannot be resumed");
}

#[test]
fn a_parked_conversation_has_its_own_box() {
    let mut talk = Talk::with_turn();
    let view = talk.view("Claude");
    run(&mut talk.editor, "new_window", 1, talk.now);
    talk.editor.agent_events(1, vec![both()], talk.now);
    let shown = talk.editor.agent_status_box(view);
    let first = shown.map_or_default(|shown| shown.rows[0].left.clone());
    assert!(first.contains("working"), "{first}");
}

#[test]
fn a_question_in_reach_of_the_box_hides_it() {
    let mut talk = Talk::with_turn();
    talk.event(both());
    assert!(talk.status_box().is_some());
    talk.asks("q", "ls");
    assert_eq!(talk.status_box(), None);
    assert!(
        talk.status_line().0.ends_with("asks"),
        "{:?}",
        talk.status_line()
    );
    talk.keys("y");
    assert!(talk.status_box().is_some());
    assert_eq!(talk.status_line().0, "");
}

#[test]
fn a_question_below_the_box_keeps_it_until_it_is_scrolled_there() {
    let mut talk = Talk::with_turn();
    talk.event(whole(1, &"line\n\n".repeat(40)));
    talk.asks("q", "ls");
    assert_eq!(talk.standing(), "needs you");
    let view = talk.view("Claude");
    let lines = talk.said().lines().count();
    talk.editor
        .scroll_view_to(view, lines - 3)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(talk.status_box(), None);
    talk.editor
        .scroll_view_to(view, 0)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(talk.standing(), "needs you");
}

#[test]
fn the_question_about_trust_is_never_covered() {
    let mut talk = Talk::new();
    talk.editor.set_agent_status(true);
    talk.open();
    talk.editor.agent_trust(Path::new(ROOT), false);
    talk.size(30);
    assert_eq!(talk.status_box(), None);
    assert_eq!(talk.limits_asked(), Asked::default());
    talk.keys("y");
    assert_eq!(talk.standing(), "ready");
    assert_eq!(talk.limits_asked().started.len(), 1);
}

#[test]
fn a_plan_that_waits_needs_the_user() {
    let mut talk = Talk::with_turn();
    talk.event(whole(1, &"line\n\n".repeat(40)));
    talk.event(Event::Plan(Plan {
        id: "p".to_owned(),
        call: "p".to_owned(),
        text: "do".to_owned(),
        more: Vec::new(),
    }));
    let document = talk.document("Claude");
    talk.editor
        .show_document(document)
        .unwrap_or_else(|err| panic!("{err}"));
    let view = talk.editor.focused();
    talk.editor
        .set_view_size(view, 30, 80)
        .and_then(|()| talk.editor.scroll_view_to(view, 0))
        .unwrap_or_else(|err| panic!("{err}"));
    let shown = talk.editor.agent_status_box(view);
    let first = shown.map_or_default(|shown| shown.rows[0].left.clone());
    assert_eq!(first.trim(), "needs you");
}

#[test]
fn in_less_room_it_says_less() {
    let mut talk = Talk::with_turn();
    talk.event(begins("claude-opus-5-6"));
    talk.event(both());
    talk.event(context());
    let count = |talk: &Talk| talk.box_rows().len();
    talk.box_sized(12, 62);
    assert_eq!(count(&talk), 5);
    assert_eq!(talk.status_line().0, "");
    talk.box_sized(11, 62);
    let rows = talk.box_rows();
    assert_eq!(rows.len(), 4);
    assert!(rows[1].ends_with("2 hours, 10 min"), "{rows:?}");
    assert!(talk.status_line().0.starts_with("Claude · manual · "));
    talk.box_sized(11, 61);
    let rows = talk.box_rows();
    assert_eq!(
        rows[1..],
        [
            "5h       64% | 2h 10m",
            "week     18% | 1d 5h",
            "context  31%"
        ]
    );
    assert!(
        talk.status_box().is_some_and(|shown| {
            shown.rows.iter().all(|row| row.bar.is_none()) && !shown.whole
        })
    );
    talk.box_sized(9, 61);
    let rows = talk.box_rows();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].ends_with(" | 5h 64%"), "{rows:?}");
    talk.box_sized(3, 61);
    assert_eq!(talk.status_box(), None);
    talk.box_sized(30, 20);
    assert_eq!(talk.status_box(), None);
}

#[test]
fn the_status_line_says_nothing_twice() {
    let mut talk = Talk::with_turn();
    talk.event(both());
    talk.event(context());
    assert_eq!(talk.status_line(), (String::new(), Vec::new()));
    talk.event(Event::Usage {
        id: "limits".to_owned(),
        usage: Ok(Box::new(Usage {
            taken: Some(Taken {
                price: Some(0.42),
                models: vec![ModelTokens {
                    read: 128_000,
                    ..ModelTokens::default()
                }],
                ..Taken::default()
            }),
            ..Usage::default()
        })),
    });
    let taken = ["about $0.42", "128k tokens"];
    assert_eq!(talk.status_line().1, taken);
    run(&mut talk.editor, "toggle_agent_status", 1, talk.now);
    assert_eq!(talk.status_box(), None);
    let (text, parts) = talk.status_line();
    assert!(text.starts_with("Claude · manual · "), "{text}");
    assert_eq!(parts[..3], ["5h 64%", "week 18%", "context 31%"]);
    assert_eq!(parts[3..], taken);
    talk.editor.set_agent_status(false);
    run(&mut talk.editor, "toggle_agent_status", 1, talk.now);
    assert!(talk.status_box().is_some());
}

#[test]
fn a_limit_past_its_reset_has_no_share() {
    let mut talk = Talk::with_turn();
    talk.event(limits(vec![window(Span::FiveHours, 0.95, 5)]));
    assert_eq!(talk.box_rows()[2], "5h | reset");
    let bar = talk.status_box().and_then(|shown| shown.rows[2].bar);
    assert_eq!(
        bar.map(|bar| (bar.share, bar.tone)),
        Some((0.0, AgentTone::Runs))
    );
}

#[test]
fn a_weekly_limit_of_the_model_in_use_has_a_row() {
    let mut talk = Talk::with_turn();
    talk.event(limits(vec![
        window(Span::WeekOf("Opus".to_owned()), 0.8, within(DAY)),
        window(Span::WeekOf("Sonnet".to_owned()), 0.7, within(DAY)),
    ]));
    assert_eq!(talk.box_rows().len(), 2);
    talk.event(begins("claude-opus-5-6"));
    assert_eq!(
        talk.box_rows()[2..],
        ["week Opus               80% | 1 day"]
    );
}

#[test]
fn a_login_paid_by_use_says_so() {
    let mut talk = Talk::with_turn();
    talk.event(told(PlanUse::None));
    assert_eq!(talk.box_rows().len(), 2);
    let login = AgentRequest::Ask {
        conversation: 1,
        message: glyph_agent::login("limits"),
    };
    assert!(talk.all_requests().contains(&login));
    talk.event(Event::Login {
        id: "limits".to_owned(),
        login: Ok(Login::Paid),
    });
    assert_eq!(talk.box_rows()[2..], ["paid by use"]);
}

#[test]
fn numbers_stay_muted_when_no_answer_came() {
    let mut talk = Talk::with_turn();
    talk.event(both());
    talk.event(Event::Usage {
        id: "limits".to_owned(),
        usage: Err("no".to_owned()),
    });
    let rows = talk.status_box().map_or_default(|shown| shown.rows);
    assert_eq!(rows[2].left_tone, Some(AgentTone::Muted));
    assert_eq!(rows[2].bar.map(|bar| bar.tone), Some(AgentTone::Muted));
    talk.event(told(PlanUse::Plan(PlanLimits {
        windows: vec![window(Span::FiveHours, 0.9, within(HOUR))],
        ..PlanLimits::default()
    })));
    let rows = talk.status_box().map_or_default(|shown| shown.rows);
    assert_eq!(rows[2].left_tone, None);
    assert_eq!(rows[2].bar.map(|bar| bar.tone), Some(AgentTone::Failed));
}

#[test]
fn limits_are_asked_for_when_a_box_comes_into_view() {
    let mut talk = Talk::new();
    talk.editor.set_agent_status(true);
    talk.keys("esc");
    talk.open();
    talk.editor.agent_trust(Path::new(ROOT), true);
    let asked = talk.limits_asked();
    let [(ask, false)] = asked.started[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(talk.limits_asked(), Asked::default());
    let window = window(Span::FiveHours, 0.42, within(HOUR));
    let answer = Event::Usage {
        id: "limits".to_owned(),
        usage: Ok(Box::new(Usage {
            plan: PlanUse::Plan(PlanLimits {
                windows: vec![window],
                ..PlanLimits::default()
            }),
            ..Usage::default()
        })),
    };
    talk.editor.agent_usage_events(ask, vec![answer]);
    talk.editor.agent_usage_over(ask, None);
    talk.size(30);
    assert_eq!(talk.box_rows()[2], "5h                    42% | 1 hour");
    for _ in 0..2 {
        run(&mut talk.editor, "toggle_agent_status", 1, talk.now);
        assert_eq!(talk.limits_asked(), Asked::default());
    }
    talk.now += Duration::from_mins(1);
    talk.keys("esc");
    for started in [0, 1] {
        run(&mut talk.editor, "toggle_agent_status", 1, talk.now);
        assert_eq!(talk.limits_asked().started.len(), started);
    }
}

#[test]
fn an_agent_under_way_is_asked_and_after_each_turn() {
    let mut talk = Talk::with_turn();
    talk.event(Event::End(End::Done));
    assert_eq!(talk.limits_asked().agents, [1]);
    talk.event(told(PlanUse::Plan(PlanLimits::default())));
    run(&mut talk.editor, "toggle_agent_status", 1, talk.now);
    talk.now += Duration::from_mins(2);
    talk.keys("esc");
    assert_eq!(talk.limits_asked(), Asked::default());
    run(&mut talk.editor, "toggle_agent_status", 1, talk.now);
    let asked = talk.limits_asked();
    assert_eq!((asked.agents, asked.started.len()), (vec![1], 0));
}

#[test]
fn a_hidden_box_starts_no_agent() {
    let mut talk = Talk::new();
    talk.open();
    talk.editor.agent_trust(Path::new(ROOT), true);
    assert_eq!(talk.limits_asked(), Asked::default());
}

#[test]
fn the_page_asks_all_in_place_of_the_box() {
    let mut talk = Talk::new();
    talk.editor.set_agent_status(true);
    talk.open();
    talk.editor.agent_trust(Path::new(ROOT), true);
    let first = talk.limits_asked().started;
    talk.keys("esc");
    run(&mut talk.editor, "agent_usage", 1, talk.now);
    let asked = talk.limits_asked();
    assert_eq!(asked.ended, [first[0].0]);
    assert!(matches!(asked.started[..], [(_, true)]), "{asked:?}");
    talk.editor
        .run_typed("bc", talk.now)
        .unwrap_or_else(|err| panic!("{err}"));
    run(&mut talk.editor, "agent_list", 1, talk.now);
    talk.keys("ret");
    let asked = talk.limits_asked();
    assert_eq!(asked.ended.len(), 1);
    assert!(matches!(asked.started[..], [(_, false)]), "{asked:?}");
}

#[test]
fn glyph_wakes_only_when_a_time_in_the_box_changes() {
    let mut talk = Talk::boxed();
    talk.keys("esc");
    let wait = |talk: &Talk| {
        let due = talk.editor.activity_deadline(talk.now);
        due.map(|due| due.saturating_duration_since(talk.now))
    };
    assert_eq!(wait(&talk), None);
    talk.event(both());
    let minute = wait(&talk).unwrap_or_default();
    assert!(minute > Duration::from_secs(20) && minute <= Duration::from_secs(31));
    talk.event(limits(vec![window(
        Span::FiveHours,
        0.5,
        within(20 * MINUTE),
    )]));
    assert!(wait(&talk).is_some_and(|wait| wait <= Duration::from_secs(1)));
    run(&mut talk.editor, "toggle_agent_status", 1, talk.now);
    assert_eq!(wait(&talk), None);
    run(&mut talk.editor, "toggle_agent_status", 1, talk.now);
    talk.box_sized(3, 20);
    assert_eq!(wait(&talk), None);
    talk.size(30);
    talk.event(limits(vec![
        window(Span::FiveHours, 0.5, 5),
        window(Span::Week, 0.5, 5),
    ]));
    assert_eq!(wait(&talk), None);
    talk.keys("i g o ret");
    talk.sent();
    talk.event(piece(1, "a"));
    assert!(wait(&talk).is_some_and(|wait| wait <= Duration::from_secs(1)));
}

#[test]
fn a_tick_says_when_the_box_changed() {
    let mut talk = Talk::with_turn();
    talk.event(piece(1, "a"));
    talk.editor.tick_activities(talk.now);
    assert!(!talk.editor.tick_activities(talk.now));
    assert!(
        talk.editor
            .tick_activities(talk.now + Duration::from_secs(1))
    );
    talk.event(Event::End(End::Done));
    talk.editor.tick_activities(talk.now);
    let later = talk.now + Duration::from_mins(3);
    assert!(!talk.editor.tick_activities(later));
}

#[test]
fn a_press_on_the_box_opens_the_page() {
    let mut talk = Talk::boxed();
    let view = talk.view("Claude");
    let pressed = talk.editor.click_agent_status(view, talk.now);
    assert!(matches!(pressed, Ok(true)), "{pressed:?}");
    assert_eq!(talk.view("Claude usage"), view);
    assert_eq!(talk.editor.focused(), view);
}
