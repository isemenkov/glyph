use glyph_agent::{Event, Keep, Rule};
use glyph_editor::{AgentEnd, AgentRequest, PromptKind};

use super::{Talk, question};

fn rule(calls: &str) -> Rule {
    Rule {
        tool: "Bash".to_owned(),
        calls: Some(calls.to_owned()),
    }
}

fn offering(id: &str, command: &str, calls: &[&str], keeps: Option<Keep>) -> Event {
    match question(id, command) {
        Event::Question(mut question) => {
            question.rules = calls.iter().map(|calls| rule(calls)).collect();
            question.keeps = keeps;
            Event::Question(question)
        }
        event => panic!("{event:?}"),
    }
}

impl Talk {
    fn offers(&mut self, id: &str, command: &str, calls: &[&str]) {
        self.event(offering(id, command, calls, Some(Keep::Own)));
    }

    fn rules_are_open(&self) -> bool {
        self.editor
            .prompt()
            .is_some_and(|prompt| matches!(prompt.kind(), PromptKind::AgentRules { .. }))
    }

    fn prompt_line(&self) -> String {
        self.editor
            .prompt()
            .unwrap_or_else(|| panic!("no prompt"))
            .label()
            .to_owned()
    }

    fn ends(&mut self) {
        self.editor.agent_ended(
            1,
            AgentEnd::Ended {
                reason: "unused".to_owned(),
                stderr: Vec::new(),
            },
        );
    }

    /// The rules the process started by the next prompt is given.
    fn given(&mut self) -> Vec<Rule> {
        self.all_requests();
        self.keys("g o ret");
        let requests = self.all_requests();
        let given = requests.into_iter().find_map(|request| match request {
            AgentRequest::Start { rules, .. } => Some(rules),
            _ => None,
        });
        given.unwrap_or_else(|| panic!("nothing started"))
    }
}

fn taken(id: &str, calls: &str, keep: Keep) -> Vec<u8> {
    glyph_agent::allow_from_now_on(id, &format!("call-{id}"), &[rule(calls)], keep)
}

#[test]
fn a_rule_is_taken_for_the_conversation_after_it_was_shown() {
    let mut talk = Talk::started();
    talk.offers("q", "mkdir blue", &["mkdir blue *"]);
    assert_eq!(
        talk.prompt_line(),
        "run a command? y yes, a from now on, n no, esc later "
    );
    assert!(!talk.said().contains("Bash("));
    talk.keys("a");
    assert!(talk.rules_are_open());
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    let said = talk.said();
    assert!(said.contains("    Bash(mkdir blue *)\n\nIt allows every command that starts so."));
    assert!(said.contains("is written to .claude/settings.local.json"));
    for other in ["ret", "space", "a", "n", "Y"] {
        talk.keys(other);
        assert!(talk.rules_are_open(), "{other}");
    }
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.keys("y");
    assert_eq!(talk.sent(), [taken("q", "mkdir blue *", Keep::Process)]);
    assert_eq!(talk.editor.prompt(), None);
    assert_eq!(
        talk.said(),
        "- run `mkdir blue` · allowed · running\n\n\
         Allowed from now on in this conversation:\n\n    Bash(mkdir blue *)"
    );
}

#[test]
fn a_rule_is_kept_in_the_project_by_a_key_of_its_own() {
    let mut talk = Talk::started();
    talk.offers("q", "make", &["make"]);
    talk.keys("a p");
    assert!(talk.rules_are_open(), "p came too soon");
    talk.keys("p");
    assert_eq!(talk.sent(), [taken("q", "make", Keep::Own)]);
    assert!(talk.said().contains("in this project:\n\n    Bash(make)"));
    talk.ends();
    assert_eq!(talk.given(), []);
}

#[test]
fn without_a_place_in_the_project_there_is_no_key_for_it() {
    let mut talk = Talk::started();
    talk.event(offering("q", "make", &["make"], None));
    talk.keys("a");
    assert_eq!(talk.prompt_line(), "from now on? y conversation, esc back ");
    assert!(!talk.said().contains("Kept in the project"));
    talk.keys("p");
    assert!(talk.rules_are_open());
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
}

#[test]
fn one_key_takes_no_rule_and_esc_goes_back() {
    let mut talk = Talk::started();
    talk.offers("q", "make", &["make"]);
    talk.keys("a");
    talk.quick_keys("y");
    assert!(talk.rules_are_open(), "y came too soon");
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
    talk.keys("esc");
    assert!(talk.question_is_open());
    talk.keys("a");
    assert_eq!(talk.said().matches("Bash(make)").count(), 1);
    talk.keys("esc");
    talk.keys("y");
    assert_eq!(talk.sent(), [glyph_agent::allow("q", "call-q")]);
    talk.ends();
    assert_eq!(talk.given(), []);
}

#[test]
fn a_rule_that_did_not_help_is_not_offered_again() {
    let mut talk = Talk::started();
    talk.offers("q", "echo red", &["echo red *"]);
    talk.keys("a");
    talk.keys("y");
    talk.sent();
    talk.offers("r", "echo red > a", &["echo red *"]);
    assert_eq!(talk.prompt_line(), "run a command? y yes, n no, esc later ");
    assert!(
        talk.said()
            .contains("it does not cover all of it:\n\n    Bash(echo red *)")
    );
    talk.keys("a");
    assert!(talk.question_is_open());
    talk.keys("y");
    talk.sent();
    talk.offers("s", "echo red && make", &["echo red *", "make"]);
    talk.keys("a");
    talk.keys("y");
    assert_eq!(talk.sent(), [taken("s", "make", Keep::Process)]);
}

#[test]
fn a_new_process_of_the_conversation_is_given_its_rules() {
    let mut talk = Talk::started();
    for (id, calls) in [("q", "mkdir blue *"), ("r", "echo (a)")] {
        talk.offers(id, "x", &[calls]);
        talk.keys("a");
        talk.keys("y");
    }
    talk.ends();
    assert_eq!(talk.given(), [rule("mkdir blue *")]);
    talk.offers("s", "x", &["echo (a)"]);
    talk.keys("ret");
    talk.keys("a");
    assert!(talk.rules_are_open(), "a rule that ended is offered again");
}

#[test]
fn a_question_taken_back_closes_its_rules() {
    let mut talk = Talk::started();
    talk.offers("q", "make", &["make"]);
    talk.keys("a");
    talk.event(Event::Withdrawn("q".to_owned()));
    assert_eq!(talk.editor.prompt(), None);
    assert_eq!(talk.sent(), Vec::<Vec<u8>>::new());
}

#[test]
fn a_rule_shows_what_would_be_hidden() {
    let mut talk = Talk::started();
    talk.offers("q", "x", &["echo \u{202e}a\nrm *"]);
    talk.keys("a");
    assert!(talk.said().contains("    Bash(echo \\u{202e}a\\nrm *)\n"));
}

#[test]
fn a_rule_is_shown_when_the_usage_page_was_above_the_prompt() {
    let mut talk = Talk::started();
    let prompt = talk.view("prompt to Claude");
    let document = talk.document("Claude");
    talk.keys("esc");
    talk.command("agent_usage");
    talk.requests();
    talk.editor
        .focus(prompt)
        .unwrap_or_else(|err| panic!("{err}"));
    let in_view = |talk: &Talk| {
        let mut views = talk.editor.views();
        views.any(|(_, view)| view.document() == document)
    };
    assert!(!in_view(&talk));
    talk.offers("q", "make", &["make"]);
    if !talk.question_is_open() {
        talk.keys("ret");
    }
    talk.keys("a");
    assert!(in_view(&talk));
    assert!(talk.rules_are_open());
    talk.keys("y");
    assert_eq!(talk.sent(), [taken("q", "make", Keep::Process)]);
}
