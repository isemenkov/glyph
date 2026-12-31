use serde_json::{Value, json};

use crate::event::{Choice, Mode};
use crate::usage::{CONTEXT_ID, LOGIN_ID, USAGE_ID};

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

/// Ends the turn under way; `Event::Answered` comes back with `id`.
#[must_use]
pub fn interrupt(id: &str) -> Vec<u8> {
    line(&json!({
        "type": "control_request",
        "request_id": id,
        "request": {"subtype": "interrupt"},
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
