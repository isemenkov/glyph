use serde_json::json;

use super::*;
use crate::Reader;

const USAGE: &str = include_str!("../../tests/fixtures/usage.out.jsonl");
const USAGE_NONE: &str = include_str!("../../tests/fixtures/usage-none.out.jsonl");
const CONTEXT: &str = include_str!("../../tests/fixtures/context.out.jsonl");

fn read(session: &str) -> Vec<Event> {
    Reader::new().feed(session.as_bytes())
}

fn recorded_usage(n: usize) -> Usage {
    match read(USAGE).swap_remove(n) {
        Event::Usage {
            usage: Ok(usage), ..
        } => *usage,
        other => panic!("{other:?}"),
    }
}

fn close(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-9)
}

#[test]
fn the_limits_and_the_conversation_as_recorded() {
    let usage = recorded_usage(1);
    let PlanUse::Plan(plan) = &usage.plan else {
        panic!("{:?}", usage.plan);
    };
    assert_eq!(plan.name.as_deref(), Some("pro"));
    let windows: Vec<_> = plan
        .windows
        .iter()
        .map(|window| (window.span.clone(), window.resets))
        .collect();
    assert_eq!(
        windows,
        [
            (Span::FiveHours, Some(1_800_000_000)),
            (Span::Week, Some(1_800_262_800))
        ]
    );
    assert!(close(plan.windows[0].used, 0.42));
    assert!(close(plan.windows[1].used, 0.18));
    assert_eq!(plan.extra.as_ref().map(|extra| extra.on), Some(false));
    assert_eq!(usage.causes, None);
    let model = |model: &str, read, cached, written| ModelTokens {
        model: model.to_owned(),
        read,
        cached,
        written,
    };
    assert_eq!(
        usage.taken,
        Some(Taken {
            time: Some(Duration::from_mins(12)),
            answering: Some(Duration::from_mins(7)),
            lines: Some((48, 12)),
            price: Some(1.84),
            models: vec![
                model("claude-opus-5-6", 12_000, 840_000, 9_000),
                model("claude-haiku-5-5", 3_000, 0, 400),
            ],
        })
    );
}

#[test]
fn what_used_the_limits_as_recorded() {
    let causes = recorded_usage(2).causes.unwrap_or_default();
    let named = |shares: &[Share]| -> Vec<Cause> {
        shares.iter().map(|share| share.cause.clone()).collect()
    };
    assert_eq!(
        named(&causes.day),
        [
            Cause::LongConversations,
            Cause::AlwaysSent,
            Cause::Server("tools".to_owned())
        ]
    );
    assert_eq!(
        named(&causes.week),
        [Cause::LongConversations, Cause::AlwaysSent]
    );
    assert!(close(Some(causes.week[0].share), 0.41));
}

#[test]
fn the_context_as_recorded() {
    let events = read(CONTEXT);
    let [
        Event::Context {
            id,
            context: Ok(fill),
        },
    ] = events.as_slice()
    else {
        panic!("{events:?}");
    };
    assert_eq!(id, "1");
    assert_eq!((fill.tokens, fill.room), (Some(17_520), Some(1_000_000)));
    assert!(close(fill.share, 0.02));
    assert_eq!(
        fill.parts,
        [
            (Filled::Messages, 2_164),
            (Filled::Tools, 10_655),
            (Filled::Other, 4_701)
        ]
    );
}

#[test]
fn nobody_signed_in_as_recorded() {
    let events = read(USAGE_NONE);
    let [
        Event::Login {
            login: Ok(Login::None),
            ..
        },
        Event::Usage {
            usage: Ok(usage), ..
        },
    ] = events.as_slice()
    else {
        panic!("{events:?}");
    };
    assert_eq!(usage.plan, PlanUse::None);
}

#[test]
fn what_the_agent_signs_in_with() {
    for (account, expected) in [
        (
            json!({"subscriptionType": "Claude Pro", "apiProvider": "firstParty"}),
            Login::Plan,
        ),
        (
            json!({"tokenSource": "none", "apiKeySource": "ANTHROPIC_API_KEY"}),
            Login::Paid,
        ),
        (json!({"apiProvider": "bedrock"}), Login::Paid),
        (
            json!({"tokenSource": "none", "apiKeySource": "none"}),
            Login::None,
        ),
        (
            json!({"tokenSource": "CLAUDE_CODE_OAUTH_TOKEN"}),
            Login::Other,
        ),
        (Value::Null, Login::Other),
    ] {
        assert_eq!(login(&account), expected, "{account}");
    }
}

#[test]
fn a_part_of_another_shape_is_lost_alone() {
    let content = json!({
        "session": {"total_cost_usd": "much", "total_duration_ms": 1000, "total_lines_added": 1,
            "model_usage": {"m": {"inputTokens": 5, "outputTokens": "x"}, "n": 3}},
        "subscription_type": "max",
        "rate_limits": {
            "five_hour": 7,
            "seven_day": {"utilization": 50, "resets_at": "soon"},
            "seven_day_opus": {"utilization": null, "utilization_precise": 6.5},
            "news": {"utilization": 1},
            "model_scoped": [
                {"display_name": "Opus", "utilization": 99},
                {"display_name": "Fable", "utilization": 9},
                {"utilization": 9}
            ],
            "extra_usage": "off"
        },
        "behaviors": {"day": {"behaviors": [
            {"key": "news", "pct": 90}, {"key": "cron"}, {"key": "cron", "pct": 5}
        ]}}
    });
    let usage = usage(&content);
    let taken = usage.taken.unwrap_or_default();
    assert_eq!(taken.time, Some(Duration::from_secs(1)));
    assert_eq!((taken.price, taken.lines), (None, None));
    let models: Vec<_> = taken
        .models
        .iter()
        .map(|model| (model.model.as_str(), model.read, model.written))
        .collect();
    assert_eq!(models, [("m", 5, 0), ("n", 0, 0)]);
    let PlanUse::Plan(plan) = usage.plan else {
        panic!("{:?}", usage.plan);
    };
    let windows: Vec<_> = plan
        .windows
        .iter()
        .map(|window| (window.span.clone(), window.used, window.resets))
        .collect();
    assert_eq!(
        windows,
        [
            (Span::Week, Some(0.5), None),
            (Span::WeekOf("Opus".to_owned()), Some(0.065), None),
            (Span::WeekOf("Fable".to_owned()), Some(0.09), None)
        ]
    );
    assert_eq!(plan.extra, None);
    let causes = usage.causes.unwrap_or_default();
    assert_eq!(
        causes.day,
        [Share {
            cause: Cause::Scheduled,
            share: 0.05
        }]
    );
    assert_eq!(causes.week, []);
}

#[test]
fn limits_not_given_are_not_no_limits() {
    for content in [
        Value::Null,
        json!([1]),
        json!({"rate_limits_available": true, "rate_limits": null}),
        json!({"subscription_type": "pro", "rate_limits_available": false}),
    ] {
        assert_eq!(plan(&content), PlanUse::Unknown, "{content}");
    }
    let none = json!({"subscription_type": null, "rate_limits_available": false});
    assert_eq!(plan(&none), PlanUse::None);
}

#[test]
fn extra_usage_in_its_currency() {
    let content = json!({"is_enabled": true, "monthly_limit": 5000, "used_credits": 1230,
        "utilization": 24.6, "currency": "USD"});
    let read = extra(&content).unwrap_or_default();
    assert!(read.on);
    assert!(close(read.spent, 12.3) && close(read.limit, 50.0) && close(read.used, 0.246));
    let yen = json!({"is_enabled": true, "used_credits": 900, "decimal_places": 0});
    assert!(close(extra(&yen).and_then(|extra| extra.spent), 900.0));
}

#[test]
fn an_error_is_the_answer() {
    let answer = |id: &str| {
        let line = json!({"type": "control_response", "response": {
            "subtype": "error", "request_id": id, "error": "not known"}});
        read(&format!("{line}\n")).pop()
    };
    let error = || "not known".to_owned();
    assert_eq!(
        answer("glyph-usage-a"),
        Some(Event::Usage {
            id: "a".to_owned(),
            usage: Err(error())
        })
    );
    assert_eq!(
        answer("glyph-context-b"),
        Some(Event::Context {
            id: "b".to_owned(),
            context: Err(error())
        })
    );
    assert_eq!(
        answer("glyph-login-c"),
        Some(Event::Login {
            id: "c".to_owned(),
            login: Err(error())
        })
    );
    assert_eq!(
        answer("glyph-mode-1"),
        Some(Event::Answered {
            id: "glyph-mode-1".to_owned(),
            error: Some(error())
        })
    );
}
