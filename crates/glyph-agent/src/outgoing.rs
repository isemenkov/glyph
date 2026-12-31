use serde_json::{Value, json};

use crate::commands::COMMANDS_ID;
use crate::event::{Choice, Keep, Mode, Rule};
use crate::usage::{CONTEXT_ID, LOGIN_ID, USAGE_ID};

pub(crate) const OWN_RULES: &str = "localSettings";
pub(crate) const SHARED_RULES: &str = "projectSettings";

/// Starts a turn, or queues one while a turn runs.
#[must_use]
pub fn prompt(text: &str) -> Vec<u8> {
    line(&json!({
        "type": "user",
        "message": {"role": "user", "content": text},
        "parent_tool_use_id": null,
    }))
}

/// A yes to the `Question` or `Plan` with this id and call.
#[must_use]
pub fn allow(id: &str, call: &str) -> Vec<u8> {
    answer(id, &json!({"behavior": "allow", "toolUseID": call}))
}

/// A yes to the `Question` with this id and call, and to all that `rules`
/// allow for as long as `keep` says.
#[must_use]
pub fn allow_from_now_on(id: &str, call: &str, rules: &[Rule], keep: Keep) -> Vec<u8> {
    let rules: Vec<Value> = rules
        .iter()
        .map(|rule| match &rule.calls {
            Some(calls) => json!({"toolName": rule.tool, "ruleContent": calls}),
            None => json!({"toolName": rule.tool}),
        })
        .collect();
    let kept = match keep {
        Keep::Process => "session",
        Keep::Own => OWN_RULES,
        Keep::Shared => SHARED_RULES,
    };
    answer(
        id,
        &json!({
            "behavior": "allow",
            "toolUseID": call,
            "updatedPermissions": [{
                "type": "addRules",
                "rules": rules,
                "behavior": "allow",
                "destination": kept,
            }],
        }),
    )
}

/// The value of `--allowedTools` that gives a new process these rules,
/// those left out for which `Rule::can_be_given_again` is false.
#[must_use]
pub fn allowed_tools(rules: &[Rule]) -> Option<String> {
    let rules: Vec<String> = rules
        .iter()
        .filter(|rule| rule.can_be_given_again())
        .map(ToString::to_string)
        .collect();
    (!rules.is_empty()).then(|| rules.join(","))
}

impl Rule {
    /// Whether a new process can be given the rule. The list it is given in
    /// is split at commas and brackets, so a rule with one of its own could
    /// be read as another.
    #[must_use]
    pub fn can_be_given_again(&self) -> bool {
        let tool = !self.tool.is_empty()
            && self
                .tool
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
        tool && self.calls.as_deref().is_none_or(|calls| {
            !calls.trim().is_empty()
                && !calls
                    .chars()
                    .any(|c| matches!(c, '(' | ')' | '\\' | ',') || c.is_control())
        })
    }
}

/// A no; the agent reads `message` and goes on.
#[must_use]
pub fn deny(id: &str, call: &str, message: &str) -> Vec<u8> {
    answer(
        id,
        &json!({"behavior": "deny", "message": message, "toolUseID": call}),
    )
}

/// The labels or own words chosen, for each question in its order; a
/// question without any is left open.
#[must_use]
pub fn choose(choice: &Choice, answers: &[Vec<String>]) -> Vec<u8> {
    let answers = choice
        .questions
        .iter()
        .zip(answers)
        .filter(|(_, chosen)| !chosen.is_empty())
        .map(|(question, chosen)| (question.text.clone(), Value::from(chosen.join(", "))))
        .collect();
    let mut input = choice.input.clone();
    input.insert("answers".to_owned(), Value::Object(answers));
    answer(
        &choice.id,
        &json!({"behavior": "allow", "updatedInput": input, "toolUseID": choice.call}),
    )
}

/// The answer to a request Glyph does not know, so the agent stops waiting.
#[must_use]
pub fn refuse(id: &str, message: &str) -> Vec<u8> {
    line(&json!({
        "type": "control_response",
        "response": {"subtype": "error", "request_id": id, "error": message},
    }))
}

/// Ends the turn under way and the helper agents in the background;
/// `Event::Answered` comes back with `id`.
#[must_use]
pub fn interrupt(id: &str) -> Vec<u8> {
    line(&json!({
        "type": "control_request",
        "request_id": id,
        "request": {"subtype": "interrupt"},
    }))
}

/// As `interrupt`, but what runs in the background goes on. The types of
/// the SDK do not name the field for it; a version that does not know it
/// does as for `interrupt`.
#[must_use]
pub fn stop_turn(id: &str) -> Vec<u8> {
    line(&json!({
        "type": "control_request",
        "request_id": id,
        "request": {"subtype": "interrupt", "spare_background_tasks": true},
    }))
}

/// Stops the task in the background; `Event::Answered` comes back with
/// `id`, without an error also when no such task runs.
#[must_use]
pub fn stop_task(id: &str, task: &str) -> Vec<u8> {
    line(&json!({
        "type": "control_request",
        "request_id": id,
        "request": {"subtype": "stop_task", "task_id": task},
    }))
}

/// Changes what the agent does without asking, from now on;
/// `Event::Answered` comes back with `id`.
#[must_use]
pub fn set_mode(id: &str, mode: &Mode) -> Vec<u8> {
    line(&json!({
        "type": "control_request",
        "request_id": id,
        "request": {"subtype": "set_permission_mode", "mode": mode.name()},
    }))
}

/// Asks what the account and the conversation used, `Event::Usage` comes
/// back with `id`. With `causes` every conversation of the last week on
/// this computer is read for it, which can take a minute.
#[must_use]
pub fn usage(id: &str, causes: bool) -> Vec<u8> {
    ask(
        USAGE_ID,
        id,
        &json!({"subtype": "get_usage", "skip_behaviors": !causes}),
    )
}

/// Asks how full the context is, `Event::Context` comes back with `id`.
#[must_use]
pub fn context(id: &str) -> Vec<u8> {
    ask(
        CONTEXT_ID,
        id,
        &json!({"subtype": "get_context_usage", "detail": "summary"}),
    )
}

/// Asks what the agent signs in with, `Event::Login` comes back with `id`.
#[must_use]
pub fn login(id: &str) -> Vec<u8> {
    ask(LOGIN_ID, id, &json!({"subtype": "initialize"}))
}

/// Asks which commands a prompt can start with, `Event::Commands` comes
/// back.
#[must_use]
pub fn commands(id: &str) -> Vec<u8> {
    ask(COMMANDS_ID, id, &json!({"subtype": "initialize"}))
}

fn ask(kind: &str, id: &str, request: &Value) -> Vec<u8> {
    line(&json!({
        "type": "control_request",
        "request_id": format!("{kind}{id}"),
        "request": request,
    }))
}

fn answer(id: &str, response: &Value) -> Vec<u8> {
    line(&json!({
        "type": "control_response",
        "response": {"subtype": "success", "request_id": id, "response": response},
    }))
}

fn line(message: &Value) -> Vec<u8> {
    let mut line = message.to_string().into_bytes();
    line.push(b'\n');
    line
}

#[cfg(test)]
mod tests;
