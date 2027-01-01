use std::path::Path;
use std::time::Duration;

use glyph_agent::{End, Event, Mode as AgentMode};
use glyph_editor::{Mode, PickerKind};

use super::plans::{FIRST, SECOND, mode, plan};
use super::{AgentEnd, AgentRequest, ROOT, Talk};

const EDITS: &str = "edits unasked: Claude edits files and may run some commands without asking";
const AUTO: &str = "auto: Claude decides itself what to ask you";

fn told(n: u64, error: Option<&str>) -> Event {
    Event::Answered {
        id: format!("glyph-mode-{n}"),
        error: error.map(str::to_owned),
    }
}

impl Talk {
    /// A conversation with a turn under way in `manual`.
    fn working() -> Self {
        let mut talk = Self::started();
        talk.keys("g o ret");
        assert_eq!(talk.sent(), [glyph_agent::prompt("go")]);
        talk
    }

    /// The agent takes the mode told as the `n`th.
    fn takes(&mut self, n: u64, mode: AgentMode) {
        self.event(told(n, None));
        self.event(Event::Mode(mode));
    }

    fn passes(&mut self, time: Duration) {
        self.now += time;
        self.editor.tick(self.now);
    }

    fn mode_shown(&self) -> String {
        let state = self.state();
        state.split(" · ").nth(1).unwrap_or_default().to_owned()
    }

    fn hint(&self) -> String {
        self.editor
            .agent_status(self.document("prompt to Claude"))
            .map_or_default(|status| status.hints)
    }

    fn modes_listed(&self) -> Option<Vec<String>> {
        let picker = self.editor.picker()?;
        assert!(matches!(picker.kind(), PickerKind::AgentPlanMode { .. }));
        let rows = (0..picker.len()).filter_map(|n| picker.row(n));
        Some(rows.map(|row| row.0.cells[0].text.to_string()).collect())
    }
}

const SECOND_LONG: Duration = Duration::from_secs(1);

#[test]
fn the_modes_go_round_and_the_hint_names_the_next() {
    let mut talk = Talk::started();
    for (shown, next, said) in [
        ("edits unasked", "auto", EDITS),
        ("auto", "plan", AUTO),
        (
            "plan",
            "manual",
            "plan: Claude changes nothing and offers a plan first",
        ),
        (
            "manual",
            "edits unasked",
            "manual: Claude asks before edits and commands",
        ),
    ] {
        talk.keys("S-tab");
        assert_eq!(talk.mode_shown(), shown);
        assert!(talk.hint().contains(&format!("S-tab {next} ")));
        assert_eq!(talk.editor.message(), Some(said));
    }
    assert_eq!(talk.requests(), []);
    assert_eq!(talk.said(), "");
}

#[test]
fn the_mode_chosen_is_told_at_each_start() {
    for (presses, chosen) in [
        ("", None),
        ("S-tab", Some(AgentMode::Edit)),
        ("S-tab S-tab", Some(AgentMode::Auto)),
        ("S-tab S-tab S-tab", Some(AgentMode::Plan)),
    ] {
        let mut talk = Talk::started();
        if !presses.is_empty() {
            talk.keys(presses);
        }
        for (n, prompt) in [(1, "g o ret"), (2, "o n ret")] {
            talk.keys(prompt);
            let sent = talk.sent();
            let text = if n == 1 { "go" } else { "on" };
            let expected: Vec<Vec<u8>> = chosen
                .iter()
                .map(|chosen| mode(n, chosen))
                .chain([glyph_agent::prompt(text)])
                .collect();
            assert_eq!(sent, expected);
            assert_eq!(talk.mode_shown().ends_with('…'), chosen.is_some());
            if let Some(chosen) = &chosen {
                talk.takes(n, chosen.clone());
                assert!(!talk.mode_shown().ends_with('…'));
            }
            talk.editor.agent_ended(1, AgentEnd::Missing);
            talk.requests();
        }
        let named = talk.said().matches("is in the mode").count();
        assert_eq!(named, usize::from(chosen == Some(AgentMode::Edit)));
    }
}

#[test]
fn a_conversation_begins_in_auto_without_a_word() {
    let mut talk = Talk::begun();
    assert_eq!(talk.state(), "Claude · auto · ready");
    talk.keys("i g o ret");
    let auto = AgentMode::Auto;
    assert_eq!(talk.sent(), [mode(1, &auto), glyph_agent::prompt("go")]);
    talk.takes(1, auto.clone());
    assert_eq!(talk.said(), "> go");
    talk.editor.agent_ended(1, AgentEnd::Missing);
    talk.requests();
    talk.keys("o n ret");
    assert_eq!(talk.sent(), [mode(2, &auto), glyph_agent::prompt("on")]);
    talk.takes(2, auto);
    assert!(!talk.said().contains("is in the mode"));
    talk.keys("S-tab");
    assert_eq!(talk.sent(), [mode(3, &AgentMode::Plan)]);
    talk.takes(3, AgentMode::Plan);
    assert!(talk.said().ends_with("Claude is in the mode plan now."));
}

#[test]
fn auto_refused_leaves_manual_and_says_why() {
    let mut talk = Talk::begun();
    talk.keys("i g o ret");
    talk.sent();
    talk.event(told(1, Some("off here")));
    assert_eq!(talk.mode_shown(), "manual");
    assert!(
        talk.said()
            .ends_with("**Claude did not take the mode auto, it is manual: off here**")
    );
}

#[test]
fn the_mode_changes_in_normal_mode_too() {
    let mut talk = Talk::begun();
    assert_eq!(talk.editor.mode(), Mode::Normal);
    assert_eq!(talk.hint(), "i write · S-tab plan");
    talk.keys("S-tab");
    assert_eq!(talk.mode_shown(), "plan");
    talk.keys("i");
    assert_eq!(
        talk.hint(),
        "ret send · S-tab manual · A-ret new line · @ file"
    );
}

#[test]
fn no_mode_passed_through_is_told() {
    let mut talk = Talk::working();
    talk.keys("S-tab S-tab S-tab");
    assert_eq!(talk.sent(), [mode(1, &AgentMode::Plan)]);
    talk.passes(SECOND_LONG);
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    assert_eq!(talk.mode_shown(), "plan…");
    talk.takes(1, AgentMode::Plan);
    assert_eq!(talk.mode_shown(), "plan");
    assert_eq!(talk.said(), "> go");
}

#[test]
fn a_mode_that_acts_unasked_is_told_once_after_a_second() {
    let mut talk = Talk::working();
    talk.keys("S-tab");
    assert_eq!(talk.editor.deadline(), Some(talk.now + SECOND_LONG));
    talk.passes(Duration::from_millis(999));
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    assert_eq!(talk.mode_shown(), "edits unasked…");
    talk.passes(Duration::from_millis(1));
    assert_eq!(talk.sent(), [mode(1, &AgentMode::Edit)]);
    assert_eq!(talk.mode_shown(), "edits unasked…");
    talk.passes(SECOND_LONG);
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.takes(1, AgentMode::Edit);
    assert_eq!(talk.mode_shown(), "edits unasked");
    assert_eq!(
        talk.said(),
        "> go\n\n**Claude is in the mode edits unasked now and edits files and may run some \
         commands without asking.**"
    );
}

#[test]
fn modes_that_ask_are_told_at_once() {
    let mut talk = Talk::working();
    talk.quick_keys("S-tab S-tab");
    talk.passes(SECOND_LONG);
    talk.takes(1, AgentMode::Auto);
    talk.sent();
    talk.quick_keys("S-tab");
    assert_eq!(talk.sent(), [mode(2, &AgentMode::Plan)]);
    talk.quick_keys("S-tab");
    assert_eq!(talk.sent(), [mode(3, &AgentMode::Ask)]);
    talk.takes(2, AgentMode::Plan);
    talk.takes(3, AgentMode::Ask);
    assert!(
        talk.said().ends_with(
            "**Claude is in the mode auto now and decides itself what to ask you.**\n\n\
             Claude is in the mode plan now."
        ),
        "{}",
        talk.said()
    );
}

#[test]
fn a_prompt_tells_the_mode_that_waits_first() {
    let mut talk = Talk::working();
    talk.quick_keys("S-tab o n ret");
    assert_eq!(
        talk.sent(),
        [mode(1, &AgentMode::Edit), glyph_agent::prompt("on")]
    );
    talk.passes(SECOND_LONG);
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
}

#[test]
fn a_mode_waiting_is_told_to_its_own_conversation() {
    let mut talk = Talk::working();
    talk.quick_keys("S-tab S-tab");
    talk.open();
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), true);
    let new = talk.editor.focused_view().document();
    let status = talk.editor.agent_status(new).map(|status| status.text);
    assert_eq!(status.as_deref(), Some("Claude · auto · ready"));
    talk.passes(SECOND_LONG);
    assert_eq!(
        talk.requests(),
        [AgentRequest::Send {
            conversation: 1,
            message: mode(1, &AgentMode::Auto),
        }]
    );
    let status = talk.editor.agent_status(new).map(|status| status.text);
    assert_eq!(status.as_deref(), Some("Claude · auto · ready"));
}

#[test]
fn a_refused_mode_is_left_out_until_the_next_start() {
    let mut talk = Talk::working();
    talk.quick_keys("S-tab");
    talk.passes(SECOND_LONG);
    talk.takes(1, AgentMode::Edit);
    talk.quick_keys("S-tab");
    talk.passes(SECOND_LONG);
    talk.event(told(2, Some("disabled by settings")));
    assert_eq!(talk.mode_shown(), "edits unasked");
    assert!(talk.said().ends_with(
        "**Claude did not take the mode auto, it is edits unasked: disabled by settings**"
    ));
    talk.sent();
    talk.quick_keys("S-tab");
    assert_eq!(talk.sent(), [mode(3, &AgentMode::Plan)]);
    talk.takes(3, AgentMode::Plan);
    talk.quick_keys("S-tab S-tab");
    talk.event(Event::End(End::Done));
    assert!(talk.hint().contains("S-tab plan "));
    talk.editor.agent_ended(1, AgentEnd::Missing);
    talk.requests();
    talk.keys("o n ret");
    talk.event(Event::End(End::Done));
    assert!(talk.hint().contains("S-tab auto "));
}

#[test]
fn a_refusal_keeps_the_mode_chosen_meanwhile() {
    let mut talk = Talk::working();
    talk.quick_keys("S-tab S-tab");
    talk.passes(SECOND_LONG);
    talk.quick_keys("S-tab");
    talk.event(told(1, Some("no")));
    assert_eq!(talk.mode_shown(), "plan…");
    assert!(talk.said().contains("it is manual: no"));
    talk.takes(2, AgentMode::Plan);
    assert_eq!(talk.mode_shown(), "plan");
}

#[test]
fn a_question_waits_through_a_switch() {
    let mut talk = Talk::working();
    talk.asks("q", "touch a");
    talk.keys("esc");
    talk.quick_keys("S-tab");
    talk.passes(SECOND_LONG);
    talk.takes(1, AgentMode::Edit);
    assert_eq!(talk.sent(), [mode(1, &AgentMode::Edit)]);
    assert!(talk.state().ends_with("asks"));
    talk.keys("ret");
    talk.keys("y");
    assert_eq!(talk.sent(), [glyph_agent::allow("q", "call-q")]);
}

#[test]
fn a_mode_nobody_can_choose_is_left_for_manual() {
    let mut talk = Talk::working();
    talk.event(Event::Mode(AgentMode::Everything));
    assert_eq!(talk.mode_shown(), "never asks");
    talk.keys("S-tab");
    assert_eq!(talk.sent(), [mode(1, &AgentMode::Ask)]);
    talk.takes(1, AgentMode::Ask);
    talk.event(Event::Mode(AgentMode::Everything));
    talk.editor.agent_ended(1, AgentEnd::Missing);
    talk.requests();
    talk.keys("o n ret");
    assert_eq!(talk.sent(), [glyph_agent::prompt("on")]);
    assert_eq!(talk.mode_shown(), "manual");
    assert!(
        talk.said()
            .ends_with("> on\n\nClaude is in the mode manual now.")
    );
}

#[test]
fn a_plan_is_accepted_in_a_mode_picked() {
    for (keys, chosen, shown) in [
        ("ret", AgentMode::Edit, "edits unasked"),
        ("down ret", AgentMode::Auto, "auto"),
    ] {
        let mut talk = Talk::planned();
        talk.keys("A");
        assert_eq!(
            talk.modes_listed(),
            Some(vec!["edits unasked".to_owned(), "auto".to_owned()])
        );
        assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
        talk.keys(keys);
        assert_eq!(
            talk.sent(),
            [
                mode(1, &AgentMode::Ask),
                mode(2, &chosen),
                glyph_agent::allow("p", "call-p")
            ]
        );
        talk.takes(1, AgentMode::Ask);
        talk.takes(2, chosen);
        assert_eq!(talk.mode_shown(), shown);
        assert_eq!(talk.modes_listed(), None);
    }
}

#[test]
fn a_mode_refused_for_a_plan_leaves_manual() {
    let mut talk = Talk::planned();
    talk.keys("A");
    talk.keys("down ret");
    talk.event(told(1, None));
    talk.event(told(2, Some("no")));
    assert_eq!(talk.mode_shown(), "manual");
    talk.event(plan("q", SECOND));
    talk.do_command("agent_plan");
    talk.keys("A");
    assert_eq!(talk.modes_listed(), Some(vec!["edits unasked".to_owned()]));
}

#[test]
fn leaving_the_modes_goes_back_to_the_plan() {
    let mut talk = Talk::planned();
    talk.keys("A");
    talk.keys("esc");
    assert_eq!(talk.modes_listed(), None);
    assert_eq!(talk.editor.focused_document().text().to_string(), FIRST);
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.keys("a");
    assert_eq!(talk.sent().len(), 2);
}

#[test]
fn the_modes_close_with_the_plan_they_are_for() {
    let mut talk = Talk::planned();
    talk.keys("A");
    talk.event(plan("q", SECOND));
    assert_eq!(talk.modes_listed(), None);
    talk.keys("A");
    talk.event(Event::Withdrawn("q".to_owned()));
    assert_eq!(talk.modes_listed(), None);
    talk.sent();
    talk.keys("A");
    assert_eq!(talk.modes_listed(), None);
    assert_eq!(talk.editor.message(), Some("no plan waits for your answer"));
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
}

#[test]
fn accepting_in_a_mode_has_the_guards_of_a_yes() {
    let mut talk = Talk::started();
    talk.event(plan("p", FIRST));
    talk.do_command("agent_plan_accept_in");
    assert_eq!(talk.editor.message(), Some("read the plan, then accept it"));
    assert_eq!(talk.modes_listed(), None);

    let mut talk = Talk::planned();
    talk.editor
        .agent_events(1, vec![plan("q", SECOND)], talk.now);
    talk.quick_keys("A");
    assert_eq!(talk.modes_listed(), None);

    let mut talk = Talk::planned();
    talk.comment_on_line(1, "Why?");
    talk.keys("A");
    assert_eq!(talk.modes_listed(), None);
    assert_eq!(
        talk.editor.message(),
        Some("1 comment on the plan is not sent, accept again to go on without")
    );
    talk.keys("A");
    assert!(talk.modes_listed().is_some());
    talk.keys("ret");
    assert_eq!(talk.told_agent().len(), 3);
}
