//! The text of the page with usage and limits.

use std::time::Duration;

use glyph_agent::{
    Cause, Causes, Extra, Fill, Filled, Login, ModelTokens, Share, Span, Taken, Window,
};
use jiff::ZonedDateTime;
use jiff::tz::TimeZone;

use super::usage::{Known, used};
use super::{NAME, conversation};

/// Columns before the values.
const LABEL: usize = 16;
const BAR: usize = 20;
/// Chars of a name the agent gives.
const NAME_CHARS: usize = 40;
const UNSAID: &str = "Claude Code did not say";

/// An account.
pub(super) struct Section<'a> {
    /// With several.
    pub(super) name: Option<String>,
    /// What signs in to it.
    pub(super) sign_in: String,
    pub(super) known: &'a Known,
}

/// The current conversation.
pub(super) struct Shown<'a> {
    pub(super) title: String,
    pub(super) taken: Option<&'a Taken>,
    pub(super) context: Option<&'a Fill>,
    /// A plan pays for it, nothing is billed beyond.
    pub(super) by_plan: bool,
}

pub(super) fn today() -> ZonedDateTime {
    ZonedDateTime::now()
}

/// The local time at `seconds` since 1970.
pub(super) fn local(seconds: u64) -> Option<ZonedDateTime> {
    let at = jiff::Timestamp::from_second(i64::try_from(seconds).ok()?).ok()?;
    Some(at.to_zoned_datetime(TimeZone::system()))
}

/// The time of day, with the weekday or the date unless it is today.
pub(super) fn clock(at: &ZonedDateTime, now: &ZonedDateTime) -> String {
    let time = format!("{:02}:{:02}", at.hour(), at.minute());
    let days = now
        .date()
        .until(at.date())
        .map_or(i32::MAX, |span| span.get_days());
    match days {
        0 => time,
        1..=6 => format!("{} {time}", at.strftime("%a")),
        _ => format!("{} {time}", at.date()),
    }
}

pub(super) fn percent(share: f64) -> String {
    format!("{:.0}%", share * 100.0)
}

pub(super) fn text(
    sections: &[Section<'_>],
    shown: Option<&Shown<'_>>,
    now: &ZonedDateTime,
) -> String {
    let mut out = format!("# {NAME} usage\n\n");
    if let [only] = sections {
        push_line(&mut out, &format!("{}r asks again", head(only.known, now)));
    } else {
        push_line(&mut out, "r asks again");
    }
    for section in sections {
        title(&mut out, "Limits", section.name.as_deref());
        if section.name.is_some() {
            let head = head(section.known, now);
            let head = head.trim_end_matches(" · ");
            if !head.is_empty() {
                push_line(&mut out, head);
                out.push('\n');
            }
        }
        limits(&mut out, section, now);
    }
    if let Some(shown) = shown {
        title(&mut out, "This conversation", Some(&shown.title));
        conversation_part(&mut out, shown);
    }
    for section in sections {
        causes(&mut out, section);
    }
    out
}

fn push_line(out: &mut String, line: &str) {
    out.push_str(line.trim_end());
    out.push('\n');
}

fn title(out: &mut String, title: &str, of: Option<&str>) {
    let of = of.map_or_default(|of| format!(": {of}"));
    push_line(out, &format!("\n## {title}{of}"));
    out.push('\n');
}

/// `Plan Pro · as of 14:05 · `, what is not known left out.
fn head(known: &Known, now: &ZonedDateTime) -> String {
    let plan = known.plan.as_deref().map_or_default(|plan| {
        let mut chars = plan.chars();
        let first = chars.next().map(|c| c.to_uppercase().to_string());
        let name = format!("{}{}", first.unwrap_or_default(), chars.as_str());
        format!("Plan {} · ", conversation::name_of(&name, NAME_CHARS))
    });
    let at = known
        .at
        .and_then(|at| local(u64::try_from(at).ok()?))
        .map_or_default(|at| format!("as of {} · ", clock(&at, now)));
    format!("{plan}{at}")
}

/// A label that is longer than its column still has a space after it.
fn row(out: &mut String, label: &str, value: &str) {
    push_line(out, &format!("{label:<width$} {value}", width = LABEL - 1));
}

fn bar(share: f64) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "clamped to the bar"
    )]
    let full = (share * BAR as f64).clamp(0.0, BAR as f64) as usize;
    format!(
        "{}{} {:>4}",
        "█".repeat(full),
        "░".repeat(BAR - full),
        percent(share)
    )
}

fn window_name(span: &Span) -> Option<String> {
    match span {
        Span::FiveHours => Some("five hours".to_owned()),
        Span::Week => Some("week".to_owned()),
        Span::WeekOf(model) => Some(format!(
            "week, {}",
            conversation::name_of(model, NAME_CHARS)
        )),
        Span::Other(_) => None,
    }
}

fn limits(out: &mut String, section: &Section<'_>, now: &ZonedDateTime) {
    let known = section.known;
    let nothing = known.at.is_none();
    if known.waits() && nothing {
        push_line(out, &format!("asks {NAME} Code…"));
        return;
    }
    if let Some(why) = &known.failed {
        let last = if nothing { "" } else { " the last time" };
        push_line(out, &format!("No answer about the limits{last}: {why}"));
        if nothing {
            return;
        }
        out.push('\n');
    }
    if known.planless {
        planless(out, section);
        return;
    }
    let seconds = u64::try_from(now.timestamp().as_second()).unwrap_or_default();
    let mut windows: Vec<(&Window, String)> = known
        .windows
        .iter()
        .filter_map(|window| Some((window, window_name(&window.span)?)))
        .collect();
    windows.sort_by(|a, b| a.0.span.cmp(&b.0.span));
    for (window, name) in &windows {
        let resets = window
            .resets
            .and_then(local)
            .map_or_default(|at| clock(&at, now));
        let value = match used(window, seconds) {
            Some(share) if resets.is_empty() => bar(share),
            Some(share) => format!("{}  resets {resets}", bar(share)),
            None if resets.is_empty() => UNSAID.to_owned(),
            None => format!("not known since it reset {resets}"),
        };
        row(out, name, &value);
    }
    if let Some(extra) = &known.extra {
        row(out, "extra usage", &extra_text(extra));
    }
    if windows.is_empty() && known.extra.is_none() {
        push_line(out, UNSAID);
    }
}

fn planless(out: &mut String, section: &Section<'_>) {
    match section.known.login {
        Some(Login::None) => {
            push_line(out, "Not signed in. Sign in by running this in a terminal:");
            push_line(out, &format!("\n    {}", section.sign_in));
        }
        Some(Login::Paid) => push_line(out, "no plan limits, paid by use"),
        None if section.known.reads_causes() => push_line(out, &format!("asks {NAME} Code…")),
        _ => push_line(out, "no plan limits are known for this login"),
    }
}

fn extra_text(extra: &Extra) -> String {
    if !extra.on {
        return "off".to_owned();
    }
    let money = |amount: Option<f64>| amount.map(|n| money(n, extra.currency.as_deref()));
    let spent = match (money(extra.spent), money(extra.limit)) {
        (Some(spent), Some(limit)) => format!("{spent} of {limit} this month"),
        (Some(spent), None) => format!("{spent} this month, without a limit"),
        (None, Some(limit)) => format!("at most {limit} this month"),
        (None, None) => String::new(),
    };
    match extra.used {
        Some(share) => format!("{}  {spent}", bar(share)),
        None if spent.is_empty() => "on".to_owned(),
        None => spent,
    }
}

fn money(amount: f64, currency: Option<&str>) -> String {
    match currency {
        None | Some("USD") => format!("${amount:.2}"),
        Some(currency) => format!("{amount:.2} {}", conversation::name_of(currency, 8)),
    }
}

/// `840k`, `1.2M`.
fn short(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..999_500 => format!("{}k", (n + 500) / 1_000),
        _ => {
            let tenths = (n + 50_000) / 100_000;
            format!("{}.{}M", tenths / 10, tenths % 10)
        }
    }
}

fn long(time: Duration) -> String {
    let seconds = time.as_secs();
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3_600 => format!("{} min", seconds / 60),
        _ => format!("{} h {} min", seconds / 3_600, seconds / 60 % 60),
    }
}

fn conversation_part(out: &mut String, shown: &Shown<'_>) {
    if shown.taken.is_none() && shown.context.is_none() {
        push_line(out, "The numbers come with the next answer.");
        return;
    }
    context(out, shown.context);
    let Some(taken) = shown.taken else {
        return;
    };
    let time = match (taken.time, taken.answering) {
        (Some(time), Some(answering)) => {
            format!("{}, {NAME} answered for {}", long(time), long(answering))
        }
        (Some(time), None) => long(time),
        (None, Some(answering)) => format!("{NAME} answered for {}", long(answering)),
        (None, None) => UNSAID.to_owned(),
    };
    row(out, "time", &time);
    let lines = taken.lines.map_or_else(
        || UNSAID.to_owned(),
        |(added, removed)| format!("+{added} -{removed}"),
    );
    row(out, "lines", &lines);
    let price = taken.price.map_or_else(
        || UNSAID.to_owned(),
        |price| {
            let price = about(price);
            if shown.by_plan {
                format!("{price}, not billed: your plan pays")
            } else {
                price
            }
        },
    );
    row(out, "at API prices", &price);
    models(out, &taken.models);
}

fn about(price: f64) -> String {
    if price > 0.0 && price < 0.005 {
        "less than $0.01".to_owned()
    } else {
        format!("about ${price:.2}")
    }
}

/// `about $0.42` and `128k tokens`, each unless it was not told.
pub(super) fn taken(taken: &Taken) -> Vec<String> {
    let tokens = taken
        .models
        .iter()
        .flat_map(|of| [of.read, of.cached, of.written])
        .fold(0, u64::saturating_add);
    let tokens = (tokens > 0).then(|| format!("{} tokens", short(tokens)));
    taken.price.map(about).into_iter().chain(tokens).collect()
}

fn context(out: &mut String, context: Option<&Fill>) {
    let Some(context) = context else {
        row(out, "context", UNSAID);
        return;
    };
    let tokens = context.tokens.map(|used| match context.room {
        Some(room) => format!("{} of {} tokens", short(used), short(room)),
        None => format!("{} tokens", short(used)),
    });
    let share = context.share.map(percent);
    let known: Vec<String> = share.into_iter().chain(tokens).collect();
    if known.is_empty() {
        row(out, "context", UNSAID);
    } else {
        row(out, "context", &known.join(", "));
    }
    let parts: Vec<String> = context
        .parts
        .iter()
        .map(|(part, tokens)| {
            let name = match part {
                Filled::Messages => "messages",
                Filled::Tools => "tools",
                Filled::Memory => "memory files",
                Filled::Other => "other",
            };
            format!("{name} {}", short(*tokens))
        })
        .collect();
    if !parts.is_empty() {
        push_line(out, &format!("  {}", parts.join(" · ")));
    }
}

fn models(out: &mut String, models: &[ModelTokens]) {
    if models.is_empty() {
        return;
    }
    out.push('\n');
    let mut line = |[name, read, cached, written]: [&str; 4]| {
        let line = format!("{name:<15} {read:<8} {cached:<12} {written}");
        push_line(out, &line);
    };
    line(["model", "read", "from cache", "written"]);
    for model in models {
        line([
            &model_name(&model.model),
            &short(model.read),
            &short(model.cached),
            &short(model.written),
        ]);
    }
}

/// `Opus 5.6` for `claude-opus-5-6`; other names as they are.
pub(super) fn model_name(id: &str) -> String {
    let known = || {
        let mut parts = id.strip_prefix("claude-")?.split('-');
        let family = parts.next()?;
        let version: Vec<&str> = parts
            .take_while(|part| part.len() <= 2 && part.bytes().all(|b| b.is_ascii_digit()))
            .collect();
        let mut chars = family.chars();
        let first = chars.next().filter(char::is_ascii_lowercase)?;
        (!version.is_empty()).then(|| {
            let first = first.to_ascii_uppercase();
            format!("{first}{} {}", chars.as_str(), version.join("."))
        })
    };
    let name = known().unwrap_or_else(|| id.to_owned());
    conversation::name_of(&name, NAME_CHARS)
}

fn cause_name(cause: &Cause) -> String {
    let named =
        |kind: &str, name: &str| format!("{kind} {}", conversation::name_of(name, NAME_CHARS));
    match cause {
        Cause::Uncached => "text read anew, not from cache".to_owned(),
        Cause::LongConversations => "long conversations".to_owned(),
        Cause::Helpers => "helper agents".to_owned(),
        Cause::Parallel => "several conversations at once".to_owned(),
        Cause::Scheduled => "scheduled prompts".to_owned(),
        Cause::HighEffort => "the highest effort".to_owned(),
        Cause::Workflows => "workflows".to_owned(),
        Cause::AlwaysSent => "what goes with every prompt".to_owned(),
        Cause::LongResults => "long output of tools".to_owned(),
        Cause::Helper(name) => named("helper agent", name),
        Cause::Skill(name) => named("skill", name),
        Cause::Plugin(name) => named("plugin", name),
        Cause::Server(name) => named("MCP server", name),
    }
}

fn causes(out: &mut String, section: &Section<'_>) {
    let known = section.known;
    if known.planless || known.at.is_none() && known.causes.is_none() && !known.reads_causes() {
        return;
    }
    title(out, "What used the limits", section.name.as_deref());
    let Some(causes) = &known.causes else {
        push_line(
            out,
            if known.reads_causes() {
                "reads this week's conversations, which can take a minute…"
            } else {
                UNSAID
            },
        );
        return;
    };
    push_line(out, "On this computer only, shares overlap.");
    out.push('\n');
    let rows = cause_rows(causes);
    if rows.is_empty() {
        push_line(out, "Nothing stands out.");
        return;
    }
    let width = rows
        .iter()
        .map(|(name, ..)| name.chars().count() + 2)
        .max()
        .unwrap_or_default()
        .max(LABEL);
    let mut line = |name: &str, day: &str, week: &str| {
        push_line(out, &format!("{name:<width$}{day:<10}{week}"));
    };
    line("", "24 hours", "7 days");
    for (name, day, week) in &rows {
        line(name, day, week);
    }
}

/// The name of each cause and its share in the last day and week, those of
/// the day first.
fn cause_rows(causes: &Causes) -> Vec<(String, String, String)> {
    let share = |shares: &[Share], cause: &Cause| {
        let found = shares.iter().find(|share| share.cause == *cause);
        found.map_or_else(|| "-".to_owned(), |found| percent(found.share))
    };
    let only_week = causes
        .week
        .iter()
        .filter(|of| causes.day.iter().all(|day| day.cause != of.cause));
    causes
        .day
        .iter()
        .chain(only_week)
        .map(|of| {
            let cause = &of.cause;
            let (day, week) = (share(&causes.day, cause), share(&causes.week, cause));
            (cause_name(cause), day, week)
        })
        .collect()
}

#[cfg(test)]
mod tests;
