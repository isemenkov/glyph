//! Reads the answers about usage, context and login. The agent marks them
//! as experimental, so each part is read alone and may be missing.

use std::time::Duration;

use serde_json::Value;
use serde_json::value::RawValue;

use crate::event::{
    Cause, Causes, Event, Extra, Fill, Filled, Login, ModelTokens, PlanLimits, PlanUse, Share,
    Span, Taken, Usage, Window,
};
use crate::incoming::span;

/// What the ids of the requests start with, which tells their answers.
pub(crate) const USAGE_ID: &str = "glyph-usage-";
pub(crate) const CONTEXT_ID: &str = "glyph-context-";
pub(crate) const LOGIN_ID: &str = "glyph-login-";

/// The windows that have a field of their own.
const WINDOWS: [&str; 4] = [
    "five_hour",
    "seven_day",
    "seven_day_opus",
    "seven_day_sonnet",
];

/// The answer to one of the requests above; `None` for any other.
pub(crate) fn answer(
    id: &str,
    content: Option<Box<RawValue>>,
    error: Option<&str>,
) -> Option<Event> {
    let content = || match error {
        Some(error) => Err(error.to_owned()),
        None => Ok(content
            .and_then(|content| serde_json::from_str::<Value>(content.get()).ok())
            .unwrap_or_default()),
    };
    if let Some(id) = id.strip_prefix(USAGE_ID) {
        return Some(Event::Usage {
            id: id.to_owned(),
            usage: content().map(|content| Box::new(usage(&content))),
        });
    }
    if let Some(id) = id.strip_prefix(CONTEXT_ID) {
        return Some(Event::Context {
            id: id.to_owned(),
            context: content().map(|content| fill(&content)),
        });
    }
    let id = id.strip_prefix(LOGIN_ID)?;
    Some(Event::Login {
        id: id.to_owned(),
        login: content().map(|content| login(&content["account"])),
    })
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

/// A number that is none below zero.
fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| *n >= 0.0)
}

/// From percent to a share of 1.
fn share(value: &Value) -> Option<f64> {
    number(value).map(|percent| percent / 100.0)
}

fn time(value: &Value) -> Option<Duration> {
    number(value).and_then(|ms| Duration::try_from_secs_f64(ms / 1000.0).ok())
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn usage(content: &Value) -> Usage {
    Usage {
        taken: content["session"]
            .is_object()
            .then(|| taken(&content["session"])),
        plan: plan(content),
        causes: content["behaviors"].is_object().then(|| Causes {
            day: shares(&content["behaviors"]["day"]),
            week: shares(&content["behaviors"]["week"]),
        }),
    }
}

fn taken(session: &Value) -> Taken {
    let mut models: Vec<(f64, ModelTokens)> = session["model_usage"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(model, used)| {
            let tokens = |name: &str| used[name].as_u64().unwrap_or_default();
            let model = ModelTokens {
                model: text(&used["canonicalModel"]).unwrap_or_else(|| model.clone()),
                read: tokens("inputTokens").saturating_add(tokens("cacheCreationInputTokens")),
                cached: tokens("cacheReadInputTokens"),
                written: tokens("outputTokens"),
            };
            (number(&used["costUSD"]).unwrap_or_default(), model)
        })
        .collect();
    models.sort_by(|(a, one), (b, other)| b.total_cmp(a).then_with(|| one.model.cmp(&other.model)));
    Taken {
        time: time(&session["total_duration_ms"]),
        answering: time(&session["total_api_duration_ms"]),
        lines: session["total_lines_added"]
            .as_u64()
            .zip(session["total_lines_removed"].as_u64()),
        price: number(&session["total_cost_usd"]),
        models: models.into_iter().map(|(_, model)| model).collect(),
    }
}

fn plan(content: &Value) -> PlanUse {
    let name = text(&content["subscription_type"]);
    let limits = &content["rate_limits"];
    if !limits.is_object() {
        let none = name.is_none() && content["rate_limits_available"] == Value::Bool(false);
        return if none {
            PlanUse::None
        } else {
            PlanUse::Unknown
        };
    }
    let named = WINDOWS
        .into_iter()
        .filter_map(|name| window(span(name.to_owned()), &limits[name]));
    let of_models = list(&limits["model_scoped"])
        .iter()
        .filter_map(|of| window(Span::WeekOf(text(&of["display_name"])?), of));
    let mut windows: Vec<Window> = Vec::new();
    for window in named.chain(of_models) {
        if windows.iter().all(|known| known.span != window.span) {
            windows.push(window);
        }
    }
    PlanUse::Plan(PlanLimits {
        name,
        windows,
        extra: extra(&limits["extra_usage"]),
    })
}

fn window(span: Span, window: &Value) -> Option<Window> {
    let used = share(&window["utilization"]).or_else(|| share(&window["utilization_precise"]))?;
    let resets = window["resets_at"]
        .as_str()
        .and_then(|at| at.parse::<jiff::Timestamp>().ok())
        .and_then(|at| u64::try_from(at.as_second()).ok());
    Some(Window {
        span,
        used: Some(used),
        resets,
        state: None,
    })
}

/// Amounts come in the smallest unit of the currency.
fn extra(extra: &Value) -> Option<Extra> {
    let places = extra["decimal_places"]
        .as_i64()
        .and_then(|places| i32::try_from(places).ok())
        .unwrap_or(2);
    let amount = |name: &str| number(&extra[name]).map(|n| n / 10_f64.powi(places));
    Some(Extra {
        on: extra["is_enabled"].as_bool()?,
        used: share(&extra["utilization"]),
        spent: amount("used_credits"),
        limit: amount("monthly_limit"),
        currency: text(&extra["currency"]),
    })
}

type OfSource = fn(String) -> Cause;

/// The largest first.
fn shares(window: &Value) -> Vec<Share> {
    let known = list(&window["behaviors"])
        .iter()
        .filter_map(|of| Some((behaviour(of["key"].as_str()?)?, of)));
    let sources: [(&str, OfSource); 4] = [
        ("agents", Cause::Helper),
        ("skills", Cause::Skill),
        ("plugins", Cause::Plugin),
        ("mcp_servers", Cause::Server),
    ];
    let named = sources.into_iter().flat_map(|(name, cause)| {
        list(&window[name])
            .iter()
            .filter_map(move |of| Some((cause(text(&of["name"])?), of)))
    });
    let mut shares: Vec<Share> = known
        .chain(named)
        .filter_map(|(cause, of)| {
            Some(Share {
                cause,
                share: share(&of["pct"])?,
            })
        })
        .collect();
    shares.sort_by(|a, b| b.share.total_cmp(&a.share));
    shares
}

fn behaviour(key: &str) -> Option<Cause> {
    Some(match key {
        "cache_miss" => Cause::Uncached,
        "long_context" => Cause::LongConversations,
        "subagent_heavy" => Cause::Helpers,
        "high_parallel" => Cause::Parallel,
        "cron" => Cause::Scheduled,
        "max_effort" => Cause::HighEffort,
        "workflow" => Cause::Workflows,
        "always_on_context" => Cause::AlwaysSent,
        "large_tool_results" => Cause::LongResults,
        _ => return None,
    })
}

fn fill(content: &Value) -> Fill {
    let tokens = content["totalTokens"].as_u64();
    let room = content["rawMaxTokens"]
        .as_u64()
        .or_else(|| content["maxTokens"].as_u64())
        .filter(|room| *room > 0);
    let mut parts: Vec<(Filled, u64)> = Vec::new();
    for part in [
        Filled::Messages,
        Filled::Tools,
        Filled::Memory,
        Filled::Other,
    ] {
        let tokens = list(&content["categories"])
            .iter()
            .filter(|of| of["kind"] == "used" && filled(of["id"].as_str()) == part)
            .filter_map(|of| of["tokens"].as_u64())
            .fold(0, u64::saturating_add);
        if tokens > 0 {
            parts.push((part, tokens));
        }
    }
    Fill {
        tokens,
        room,
        share: share(&content["percentage"]),
        parts,
    }
}

fn filled(id: Option<&str>) -> Filled {
    match id {
        Some("messages") => Filled::Messages,
        Some("system_tools" | "mcp_tools" | "mcp_instructions") => Filled::Tools,
        Some("memory_files") => Filled::Memory,
        _ => Filled::Other,
    }
}

fn login(account: &Value) -> Login {
    let set = |name: &str| account[name].as_str().filter(|value| *value != "none");
    if set("apiProvider").is_some_and(|provider| provider != "firstParty") {
        Login::Paid
    } else if set("subscriptionType").is_some() {
        Login::Plan
    } else if set("apiKeySource").is_some() {
        Login::Paid
    } else if account["tokenSource"] == "none" {
        Login::None
    } else {
        Login::Other
    }
}

#[cfg(test)]
mod tests;
