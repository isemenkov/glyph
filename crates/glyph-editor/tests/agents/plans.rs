use std::time::Duration;

use glyph_agent::{Event, Mode as AgentMode, Plan, Reader};
use glyph_editor::{ChangesBase, Mode, Picker, PickerKind};
use serde_json::{Value, json};

use super::{AgentRequest, PAUSE, PromptKind, Talk, closed, question, run};

const PLAN: &str = "plan by Claude";
const FIRST: &str = "1. Read the count.\n2. Wait between.\n3. Test both.\n";
const SECOND: &str = "1. Read the count.\n2. Wait twice as long.\n3. Test both.\n4. Say so.\n";

fn plan(id: &str, text: &str) -> Event {
    Event::Plan(Plan {
        id: id.to_owned(),
        call: format!("call-{id}"),
        text: text.to_owned(),
        more: Vec::new(),
    })
}

/// A choice as Claude Code asks for it.
fn choice(questions: &Value) -> Event {
    let ask = json!({"type": "control_request", "request_id": "c", "request": {
        "subtype": "can_use_tool", "tool_name": "AskUserQuestion", "tool_use_id": "call-c",
        "input": {"questions": questions}}});
    let mut events = Reader::new().feed(format!("{ask}\n").as_bytes());
    assert_eq!(events.len(), 1);
    events.remove(0)
}

fn colors(several: bool) -> Value {
    json!({"question": "Which colors?", "header": "Colors", "multiSelect": several, "options": [
        {"label": "red", "description": "The warm one"},
        {"label": "green", "description": ""},
        {"label": "black", "description": "No color"}]})
}

fn answered(event: &Event, answers: &[&[&str]]) -> Vec<u8> {
    let Event::Choice(choice) = event else {
        panic!("no choice");
    };
    let answers: Vec<Vec<String>> = answers
        .iter()
        .map(|labels| labels.iter().map(|&label| label.to_owned()).collect())
        .collect();
    glyph_agent::choose(choice, &answers)
}

fn mode(n: u64, mode: &AgentMode) -> Vec<u8> {
    glyph_agent::set_mode(&format!("glyph-mode-{n}"), mode)
}

impl Talk {
    /// A conversation with a prompt sent and its first plan in view.
    fn planned() -> Self {
        let mut talk = Self::started();
        talk.editor
            .agent_comments(super::ROOT.as_ref(), Ok(Vec::new()));
        talk.keys("g o ret");
        talk.sent();
        talk.event(plan("p", FIRST));
        talk.keys("ret");
        assert_eq!(talk.shown(), FIRST);
        talk
    }

    fn shown(&self) -> String {
        self.editor.focused_document().text().to_string()
    }

    fn status(&self) -> (String, String) {
        self.editor
            .agent_status(self.editor.focused_view().document())
            .map_or_default(|status| (status.text, status.hints))
    }

    fn comment_on_line(&mut self, line: usize, text: &str) {
        self.keys("g g");
        for _ in 1..line {
            self.keys("j");
        }
        self.do_command("exp_agents_comment");
        self.editor
            .insert_text(text, self.now)
            .unwrap_or_else(|err| panic!("{err}"));
        self.keys("ret");
    }

    /// The messages sent, without the comments to keep.
    fn told_agent(&mut self) -> Vec<Vec<u8>> {
        let requests = self.requests().into_iter();
        requests
            .filter_map(|request| match request {
                AgentRequest::Send { message, .. } => Some(message),
                AgentRequest::KeepComments { .. } => None,
                other => panic!("{other:?}"),
            })
            .collect()
    }

    fn list_title(&self) -> Option<String> {
        self.editor
            .picker()
            .filter(|picker| matches!(picker.kind(), PickerKind::AgentChoice { .. }))
            .and_then(Picker::title)
            .map(|parts| parts.into_iter().map(|part| part.text).collect())
    }

    fn note(&self) -> &str {
        self.editor.message().unwrap_or_default()
    }
}

fn status(text: &str, hints: &str) -> (String, String) {
    (text.to_owned(), hints.to_owned())
}

#[test]
fn a_plan_opens_as_a_document_and_a_yes_goes_on_in_manual() {
    let mut talk = Talk::planned();
    assert_eq!(talk.editor.mode(), Mode::Normal);
    assert_eq!(talk.editor.focused_document().language(), Some("markdown"));
    assert!(talk.editor.focused_document().read_only().is_some());
    assert_eq!(
        talk.status(),
        status("Plan · version 1 · waits", "a accept")
    );
    assert_eq!(talk.state(), "Claude · manual · offers a plan");
    assert!(talk.said().contains("**Claude offers a plan, version 1**"));
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.keys("a");
    assert_eq!(
        talk.sent(),
        [mode(1, &AgentMode::Ask), glyph_agent::allow("p", "call-p")]
    );
    assert_eq!(talk.shown(), talk.said());
    assert!(talk.said().ends_with("You accepted it."));
    talk.event(question("e", "touch a"));
    assert!(talk.question_is_open());
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.keys("esc");
    talk.do_command("exp_agents_plan");
    assert_eq!(talk.status(), status("Plan · version 1 · accepted", ""));
    talk.keys("a");
    assert_eq!(talk.note(), "no plan waits for your answer");
}

#[test]
fn comments_are_the_no_and_the_next_version_is_compared() {
    let mut talk = Talk::planned();
    talk.comment_on_line(2, "Double it.");
    assert_eq!(
        talk.status(),
        status("Plan · version 1 · waits", "a accept · s send 1")
    );
    talk.keys("s");
    let sent = talk.told_agent();
    let [no] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    let no: Value = serde_json::from_slice(no).unwrap_or_default();
    let answer = &no["response"]["response"];
    assert_eq!(answer["behavior"], "deny");
    let message = answer["message"].as_str().unwrap_or_default();
    assert!(message.starts_with("I reviewed your plan. Do not carry it out yet."));
    assert!(
        message.ends_with("\n\n1. change, your plan, line 2\n   > 2. Wait between.\n   Double it."),
        "{message}"
    );
    assert_eq!(talk.note(), "1 comment sent");
    assert_eq!(talk.shown(), talk.said());

    talk.event(plan("q", SECOND));
    assert_eq!(talk.shown(), SECOND);
    assert_eq!(
        talk.status(),
        status("Plan · version 2 · waits", "a accept · d diff")
    );
    assert_eq!(
        talk.comment_rows()[0],
        "2│ 1  change · sent · changed since"
    );
    let view = talk.editor.focused_view();
    assert_eq!(view.changes_base(), None);
    talk.keys("d");
    let view = talk.editor.focused_view();
    assert_eq!(view.changes_base(), Some(ChangesBase::Review));
    talk.keys("d");
    assert_eq!(talk.editor.focused_view().changes_base(), None);
    talk.keys("a");
    assert_eq!(
        talk.told_agent(),
        [mode(1, &AgentMode::Ask), glyph_agent::allow("q", "call-q")]
    );

    talk.event(plan("r", FIRST));
    assert_eq!(talk.status().0, "Plan · version 1 · waits");
    talk.keys("d");
    assert_eq!(talk.note(), "this is the first version of the plan");
}

#[test]
fn a_yes_with_comments_not_sent_is_asked_for_twice() {
    let mut talk = Talk::planned();
    talk.comment_on_line(1, "Why?");
    talk.keys("a");
    assert_eq!(talk.told_agent(), Vec::<Vec<u8>>::new());
    assert_eq!(
        talk.note(),
        "1 comment on the plan is not sent, accept again to go on without"
    );
    talk.keys("a");
    assert_eq!(talk.told_agent().len(), 2);
}

#[test]
fn keys_too_soon_after_a_version_accept_nothing() {
    let mut talk = Talk::planned();
    talk.editor
        .agent_events(1, vec![plan("q", SECOND)], talk.now);
    talk.quick_keys("a");
    talk.now += Duration::from_millis(200);
    talk.quick_keys("a");
    talk.now += Duration::from_millis(200);
    talk.quick_keys("s");
    let replaced = "A newer plan took the place of this one.";
    assert_eq!(talk.sent(), [glyph_agent::deny("p", "call-p", replaced)]);
    talk.keys("a");
    assert_eq!(talk.sent().len(), 2);
}

#[test]
fn a_plan_leaves_the_keys_in_the_prompt() {
    let mut talk = Talk::started();
    talk.event(plan("p", FIRST));
    let prompt = talk.view("prompt to Claude");
    talk.do_command("exp_agents_plan_accept");
    assert_eq!(talk.note(), "read the plan, then accept it");
    assert_eq!(talk.shown(), FIRST);
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.editor
        .focus(prompt)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.keys("i");
    assert_eq!(talk.editor.focused(), prompt);
    assert_eq!(talk.editor.mode(), Mode::Insert);
    assert_eq!(talk.text_of(PLAN), FIRST);
    talk.view(PLAN);
    talk.keys("a l l");
    talk.event(plan("q", SECOND));
    assert_eq!(talk.typed(), "all");
    talk.sent();
    talk.keys("ret");
    assert_eq!(talk.sent(), [glyph_agent::deny("q", "call-q", "all")]);
    assert!(talk.said().ends_with("It was not accepted.\n\n> all"));
    talk.view("Claude");
    assert_eq!(talk.typed(), "");
}

#[test]
fn a_plan_closed_opens_again_with_its_comments() {
    let mut talk = Talk::planned();
    talk.comment_on_line(3, "Both?");
    talk.editor
        .run_typed("bc", talk.now)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(talk.requests().len(), 1, "the comments kept");
    assert!(
        !talk
            .editor
            .documents()
            .any(|(_, doc)| doc.name().starts_with(PLAN))
    );
    talk.do_command("exp_agents_plan");
    assert_eq!(talk.shown(), FIRST);
    assert_eq!(talk.comment_rows()[0], "3│ 1  change · not sent");
    talk.back();
    talk.keys("esc");
    talk.editor
        .run_typed("bc", talk.now)
        .unwrap_or_else(|err| panic!("{err}"));
    let requests = talk.requests();
    for request in closed() {
        assert!(requests.contains(&request), "{requests:?}");
    }
    assert_eq!(talk.editor.documents().count(), 1);
}

#[test]
fn the_mode_is_switched_at_the_prompt() {
    let mut talk = Talk::started();
    talk.keys("S-tab");
    assert_eq!(talk.state(), "Claude · plan · ready");
    assert_eq!(talk.requests(), []);
    talk.keys("g o ret");
    let sent = talk.sent();
    assert_eq!(sent, [mode(1, &AgentMode::Plan), glyph_agent::prompt("go")]);
    let told = |n: u64, error: Option<&str>| Event::Answered {
        id: format!("glyph-mode-{n}"),
        error: error.map(str::to_owned),
    };
    talk.event(told(1, None));
    talk.event(Event::Mode(AgentMode::Plan));
    talk.keys("S-tab S-tab S-tab");
    assert_eq!(talk.state(), "Claude · manual · waiting for the model 0:06");
    assert_eq!(talk.sent().len(), 3);
    for (n, mode) in [
        (2, AgentMode::Ask),
        (3, AgentMode::Plan),
        (4, AgentMode::Ask),
    ] {
        talk.event(told(n, None));
        talk.event(Event::Mode(mode));
    }
    assert_eq!(talk.said(), "> go");
    talk.keys("S-tab");
    talk.event(told(5, Some("not now")));
    assert_eq!(talk.state(), "Claude · manual · waiting for the model 0:22");
    assert!(
        talk.said()
            .ends_with("**Claude did not change its mode, it is manual: not now**")
    );
}

#[test]
fn a_plan_taken_back_no_longer_waits() {
    let mut talk = Talk::planned();
    talk.event(Event::Withdrawn("p".to_owned()));
    assert_eq!(talk.status().0, "Plan · version 1 · not accepted");
    talk.keys("a");
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
}

#[test]
fn a_choice_with_several_answers() {
    let mut talk = Talk::started();
    let asked = choice(&json!([colors(true)]));
    talk.event(asked.clone());
    assert_eq!(talk.list_title().as_deref(), Some("Which colors?"));
    assert!(talk.said().ends_with(
        "Which colors? (several answers possible)\n\n- **red**: The warm one\n- **green**\n\
         - **black**: No color"
    ));
    talk.keys("tab down tab ret");
    assert_eq!(talk.sent(), [answered(&asked, &[&["red", "black"]])]);
    assert!(talk.said().ends_with("You answered: red, black"));
    assert_eq!(talk.editor.picker().map(Picker::id), None);
}

#[test]
fn an_answer_of_ones_own_beside_the_options() {
    let mut talk = Talk::started();
    let asked = choice(&json!([colors(true), colors(false), colors(false)]));
    talk.event(asked.clone());
    assert_eq!(talk.list_title().as_deref(), Some("1 of 3: Which colors?"));
    talk.keys("tab down down tab ret");
    let kind = PromptKind::AgentAnswer { id: "c".to_owned() };
    assert_eq!(
        talk.editor.prompt().map(glyph_editor::Prompt::kind),
        Some(&kind)
    );
    talk.keys("p i n k ret");
    assert_eq!(talk.list_title().as_deref(), Some("2 of 3: Which colors?"));
    talk.keys("z z ret");
    let typed = talk.editor.prompt().map(|prompt| prompt.input().to_owned());
    assert_eq!(typed.as_deref(), Some("zz"));
    talk.keys("ret");
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.keys("down ret");
    assert_eq!(
        talk.sent(),
        [answered(&asked, &[&["red", "pink"], &["zz"], &["green"]])]
    );
}

#[test]
fn a_choice_left_starts_over_and_takes_no_key_too_soon() {
    let mut talk = Talk::started();
    let asked = choice(&json!([colors(false), colors(false)]));
    talk.event(asked.clone());
    talk.editor.take_requests();
    talk.keys("ret");
    assert_eq!(talk.list_title().as_deref(), Some("2 of 2: Which colors?"));
    talk.quick_keys("ret");
    assert_eq!(talk.list_title().as_deref(), Some("2 of 2: Which colors?"));
    talk.quick_keys("esc");
    assert_eq!(talk.list_title(), None);
    assert_eq!(talk.state(), "Claude · manual · asks");
    talk.keys("ret");
    assert_eq!(talk.list_title().as_deref(), Some("1 of 2: Which colors?"));
    talk.keys("down ret");
    talk.keys("ret");
    assert_eq!(talk.sent(), [answered(&asked, &[&["green"], &["red"]])]);
}

#[test]
fn text_typed_picks_its_option_at_once() {
    let mut talk = Talk::started();
    let asked = choice(&json!([colors(false)]));
    talk.event(asked.clone());
    talk.keys("g r e ret");
    assert_eq!(talk.sent(), [answered(&asked, &[&["green"]])]);
}

#[test]
fn a_choice_taken_back_closes_its_list() {
    let mut talk = Talk::started();
    talk.event(choice(&json!([colors(false)])));
    assert!(talk.list_title().is_some());
    talk.event(Event::Withdrawn("c".to_owned()));
    assert_eq!(talk.list_title(), None);
    let none = choice(&json!([]));
    talk.event(none);
    assert!(talk.said().ends_with("it was refused."));
}

#[test]
fn without_a_plan_there_is_nothing_to_show() {
    let mut talk = Talk::started();
    talk.now += PAUSE;
    for command in ["exp_agents_plan", "exp_agents_plan_changes"] {
        run(&mut talk.editor, command, 1, talk.now);
        assert_eq!(
            talk.note(),
            "Claude has offered no plan in this conversation"
        );
    }
    run(&mut talk.editor, "exp_agents_plan_accept", 1, talk.now);
    assert_eq!(talk.note(), "no plan waits for your answer");
    assert!(!matches!(
        talk.all_requests().last(),
        Some(AgentRequest::Send { .. })
    ));
}
