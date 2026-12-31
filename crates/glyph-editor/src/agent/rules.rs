//! What the agent may do from now on: the rules it offers with a question,
//! shown whole before one is taken, and those that hold.

use std::fmt::Write as _;
use std::time::Instant;

use glyph_agent::{Action, Keep, Question, Rule};

use super::conversation::{self, Key};
use super::prompt::{Answer, DEAF, Reply, answer_of, is_plain};
use crate::editor::Editor;
use crate::input::KeyPress;
use crate::prompt::{Prompt, PromptKind};

/// The rules offered with a question.
#[derive(Debug, Default)]
pub(super) struct Offer {
    rules: Vec<Rule>,
    /// Where in the project they can be kept, if they can.
    keeps: Option<Keep>,
    /// They are for commands.
    commands: bool,
    /// The conversation shows them.
    shown: bool,
}

impl Offer {
    pub(super) fn new(question: &Question) -> Self {
        Self {
            rules: question.rules.clone(),
            keeps: question.keeps,
            commands: matches!(question.action, Action::Command { .. }),
            shown: false,
        }
    }
}

/// The rules taken in a conversation.
#[derive(Debug, Default)]
pub(super) struct Rules {
    conversation: Vec<Rule>,
    project: Vec<Rule>,
}

impl Rules {
    fn hold(&self, rule: &Rule) -> bool {
        self.conversation.contains(rule) || self.project.contains(rule)
    }

    /// Those offered that do not hold yet: one that holds and is offered
    /// again does not cover what is asked.
    pub(super) fn new_in(&self, offer: &Offer) -> Vec<Rule> {
        let rules = offer.rules.iter().filter(|rule| !self.hold(rule));
        rules.cloned().collect()
    }

    /// Names the rules offered that hold already.
    pub(super) fn not_enough(&self, offered: &[Rule]) -> String {
        let held: Vec<&Rule> = offered.iter().filter(|rule| self.hold(rule)).collect();
        if held.is_empty() {
            return String::new();
        }
        format!(
            "\n\nYou allowed this from now on, but it does not cover all of it:\n\n{}",
            listed(held)
        )
    }

    /// The rules of the conversation for a new process, which knows none of
    /// them; what it cannot be given no longer holds.
    pub(super) fn give_again(&mut self) -> Vec<Rule> {
        self.conversation.retain(Rule::can_be_given_again);
        self.conversation.clone()
    }
}

/// The rules whole, one to a line.
fn listed<'a>(rules: impl IntoIterator<Item = &'a Rule>) -> String {
    let lines: Vec<String> = rules
        .into_iter()
        .map(|rule| format!("    {}", conversation::one_line(&rule.to_string())))
        .collect();
    lines.join("\n")
}

/// What the rule lets through, as far as its text says it.
fn reach(rule: &Rule, commands: bool) -> Option<String> {
    let calls = match rule.calls.as_deref() {
        None | Some("*") => {
            let tool = conversation::one_line(&rule.tool);
            return Some(format!("It allows every use of {tool}."));
        }
        Some(calls) => calls.replace("\\*", ""),
    };
    let stars = calls.matches('*').count();
    if commands && stars == 1 && calls.ends_with('*') {
        Some("It allows every command that starts so.".to_owned())
    } else if stars > 0 {
        Some("Each * in it stands for any text.".to_owned())
    } else {
        commands.then(|| "It allows this command only.".to_owned())
    }
}

fn shown(rules: &[Rule], offer: &Offer) -> String {
    let mut out = "\n\n**From now on without asking**".to_owned();
    for rule in rules {
        let _ = write!(out, "\n\n{}", listed([rule]));
        if let Some(reach) = reach(rule, offer.commands) {
            let _ = write!(out, "\n\n{reach}");
        }
    }
    out.push_str("\n\nClaude Code decides what this covers and may still ask.");
    if let Some(file) = offer.keeps.and_then(file) {
        let _ = write!(
            out,
            "\n\nKept in the project, it is written to {file} and holds in every later conversation there, in a terminal too."
        );
    }
    out
}

const fn file(keep: Keep) -> Option<&'static str> {
    match keep {
        Keep::Process => None,
        Keep::Own => Some(".claude/settings.local.json"),
        Keep::Shared => Some(".claude/settings.json, for all who work on it,"),
    }
}

impl Editor {
    /// Shows the rules offered with the question whole and asks how long to
    /// take them for.
    pub(super) fn ask_agent_rules(&mut self, id: &str, now: Instant) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let Some(asked) = open.questions.iter_mut().find(|asked| asked.id == id) else {
            return;
        };
        let rules = open.rules.new_in(&asked.offer);
        if rules.is_empty() {
            return;
        }
        let key = Key::Question(id.to_owned());
        if !asked.offer.shown {
            asked.offer.shown = true;
            let text = shown(&rules, &asked.offer);
            asked.lines += text.matches('\n').count();
            self.with_transcript(|open| open.transcript.extend(&key, &text));
        }
        if !self.show_in_conversation(&key) {
            self.window.prompt = None;
            self.show_agent();
            if !self.show_in_conversation(&key) {
                return;
            }
        }
        let Some(open) = &self.agents.open else {
            return;
        };
        let Some(asked) = open.questions.iter().find(|asked| asked.id == id) else {
            return;
        };
        let long = self.lines_above(open, asked);
        let project = if asked.offer.keeps.is_some() {
            " p project,"
        } else {
            ""
        };
        let question = format!("from now on?{long} y conversation,{project} esc back ");
        let kind = PromptKind::AgentRules {
            id: id.to_owned(),
            since: now,
        };
        self.open_prompt(Prompt::new(kind, question));
    }

    /// `y` takes the rules for the conversation, `p` keeps them in the
    /// project, `esc` goes back to the question; other keys, and any too
    /// soon, do nothing.
    pub(crate) fn agent_rules_key(
        &mut self,
        press: &KeyPress,
        id: &str,
        since: Instant,
        now: Instant,
    ) {
        self.follow_agent_focus();
        let answer = answer_of(press);
        if answer == Some(Answer::Later) {
            self.window.prompt = None;
            self.open_agent_question(now);
            return;
        }
        if now.saturating_duration_since(since) < DEAF {
            if let Some(prompt) = &mut self.window.prompt {
                prompt.set_kind(PromptKind::AgentRules {
                    id: id.to_owned(),
                    since: now,
                });
            }
            return;
        }
        if answer == Some(Answer::Yes) {
            self.take_agent_rules(id, Some(Keep::Process), now);
        } else if is_plain(press, 'p') {
            self.take_agent_rules(id, None, now);
        }
    }

    /// Without `keep` they are kept where the agent offered to.
    fn take_agent_rules(&mut self, id: &str, keep: Option<Keep>, now: Instant) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let Some(asked) = open.questions.iter().find(|asked| asked.id == id) else {
            return;
        };
        let Some(keep) = keep.or(asked.offer.keeps) else {
            return;
        };
        let rules = open.rules.new_in(&asked.offer);
        let (held, place) = match keep {
            Keep::Process => (&mut open.rules.conversation, "conversation"),
            Keep::Own | Keep::Shared => (&mut open.rules.project, "project"),
        };
        held.extend(rules.iter().cloned());
        self.window.prompt = None;
        self.answer_agent(id, Reply::FromNowOn(&rules, keep));
        self.say(format!(
            "Allowed from now on in this {place}:\n\n{}",
            listed(&rules)
        ));
        self.open_agent_question(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reach_of(calls: Option<&str>, commands: bool) -> Option<String> {
        let rule = Rule {
            tool: "Bash".to_owned(),
            calls: calls.map(ToOwned::to_owned),
        };
        reach(&rule, commands)
    }

    #[test]
    fn a_rule_is_said_to_reach_as_far_as_its_text() {
        for (calls, commands, says) in [
            (None, true, Some("It allows every use of Bash.")),
            (Some("*"), true, Some("It allows every use of Bash.")),
            (
                Some("echo red *"),
                true,
                Some("It allows every command that starts so."),
            ),
            (
                Some("git * main"),
                true,
                Some("Each * in it stands for any text."),
            ),
            (
                Some("git * main *"),
                true,
                Some("Each * in it stands for any text."),
            ),
            (Some("ls \\*"), true, Some("It allows this command only.")),
            (Some("make"), true, Some("It allows this command only.")),
            (
                Some("//etc/*"),
                false,
                Some("Each * in it stands for any text."),
            ),
            (Some("domain:a.b"), false, None),
        ] {
            assert_eq!(reach_of(calls, commands).as_deref(), says, "{calls:?}");
        }
    }
}
