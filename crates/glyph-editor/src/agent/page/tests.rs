use glyph_agent::{PlanLimits, PlanUse};

use super::*;

/// Friday 2027-01-15, 08:00 UTC.
const NOW: i64 = 1_800_000_000;

fn at(seconds: i64) -> ZonedDateTime {
    jiff::Timestamp::from_second(seconds).map_or_else(
        |err| panic!("{err}"),
        |at| at.to_zoned_datetime(TimeZone::UTC),
    )
}

fn window(span: Span, used: f64) -> Window {
    Window {
        span,
        used: Some(used),
        resets: None,
        state: None,
    }
}

fn known(plan: PlanUse) -> Known {
    let mut known = Known::default();
    known.take(plan);
    known.at = None;
    known
}

fn section(known: &Known) -> Section<'_> {
    Section {
        name: None,
        sign_in: "claude auth login".to_owned(),
        known,
    }
}

fn limits_text(known: &Known) -> String {
    let mut out = String::new();
    limits(&mut out, &section(known), &at(NOW));
    out
}

#[test]
fn a_time_has_its_day_unless_it_is_today() {
    for (seconds, expected) in [
        (NOW + 3_600, "09:00"),
        (NOW - 3_600, "07:00"),
        (NOW + 24 * 3_600, "Sat 08:00"),
        (NOW + 6 * 24 * 3_600, "Thu 08:00"),
        (NOW + 7 * 24 * 3_600, "2027-01-22 08:00"),
        (NOW - 24 * 3_600, "2027-01-14 08:00"),
    ] {
        assert_eq!(clock(&at(seconds), &at(NOW)), expected);
    }
}

#[test]
fn numbers_are_short() {
    for (n, expected) in [
        (0, "0"),
        (999, "999"),
        (1_499, "1k"),
        (62_400, "62k"),
        (999_499, "999k"),
        (999_500, "1.0M"),
        (1_250_000, "1.3M"),
    ] {
        assert_eq!(short(n), expected);
    }
    for (seconds, expected) in [
        (59, "59 s"),
        (60, "1 min"),
        (3_599, "59 min"),
        (7_500, "2 h 5 min"),
    ] {
        assert_eq!(long(Duration::from_secs(seconds)), expected);
    }
    assert_eq!(bar(0.42), "████████░░░░░░░░░░░░  42%");
    assert_eq!(bar(0.0), format!("{}   0%", "░".repeat(20)));
    assert_eq!(bar(1.3), format!("{} 130%", "█".repeat(20)));
}

#[test]
fn models_by_their_names() {
    for (id, expected) in [
        ("claude-opus-5-6", "Opus 5.6"),
        ("claude-haiku-5-5-20261001", "Haiku 5.5"),
        ("claude-sonnet-6", "Sonnet 6"),
        ("claude-next", "claude-next"),
        ("claude-", "claude-"),
        ("other-1", "other-1"),
    ] {
        assert_eq!(model_name(id), expected);
    }
}

#[test]
fn every_window_with_its_reset() {
    let mut known = known(PlanUse::Plan(PlanLimits {
        name: Some("pro".to_owned()),
        windows: vec![
            window(Span::WeekOf("Opus".to_owned()), 0.06),
            window(Span::Week, 0.18),
            window(Span::FiveHours, 0.42),
            window(Span::Other("news".to_owned()), 0.9),
        ],
        extra: Some(Extra::default()),
    }));
    known.at = Some(NOW);
    assert_eq!(
        limits_text(&known),
        "five hours      ████████░░░░░░░░░░░░  42%\n\
         week            ███░░░░░░░░░░░░░░░░░  18%\n\
         week, Opus      █░░░░░░░░░░░░░░░░░░░   6%\n\
         extra usage     off\n"
    );
    known.windows = vec![Window {
        resets: u64::try_from(NOW).ok(),
        ..window(Span::Week, 0.9)
    }];
    let text = limits_text(&known);
    assert!(text.starts_with("week            not known since it reset "));
    assert!(!text.contains('%'), "{text}");
}

#[test]
fn extra_usage_with_what_it_cost() {
    let extra = |spent, limit, used| {
        extra_text(&Extra {
            on: true,
            used,
            spent,
            limit,
            currency: Some("EUR".to_owned()),
        })
    };
    assert_eq!(extra(None, None, None), "on");
    assert_eq!(
        extra(Some(12.3), Some(50.0), Some(0.25)),
        "█████░░░░░░░░░░░░░░░  25%  12.30 EUR of 50.00 EUR this month"
    );
    assert_eq!(
        extra(Some(1.0), None, None),
        "1.00 EUR this month, without a limit"
    );
}

#[test]
fn without_a_plan_the_login_decides_the_words() {
    let mut known = known(PlanUse::None);
    known.at = Some(NOW);
    for (login, expected) in [
        (Login::None, "    claude auth login\n"),
        (Login::Paid, "no plan limits, paid by use\n"),
        (Login::Other, "no plan limits are known for this login\n"),
    ] {
        known.login = Some(login);
        let text = limits_text(&known);
        assert!(text.ends_with(expected), "{text}");
    }
    let mut out = String::new();
    causes(&mut out, &section(&known));
    assert_eq!(out, "");
}

#[test]
fn no_answer_keeps_the_numbers_known() {
    let mut known = known(PlanUse::Unknown);
    assert_eq!(
        limits_text(&known),
        "No answer about the limits: Claude Code did not say\n"
    );
    known.windows = vec![window(Span::Week, 0.5)];
    known.at = Some(NOW);
    assert_eq!(
        limits_text(&known),
        "No answer about the limits the last time: Claude Code did not say\n\n\
         week            ██████████░░░░░░░░░░  50%\n"
    );
}

#[test]
fn what_a_conversation_took() {
    let taken = Taken {
        time: Some(Duration::from_mins(12)),
        answering: Some(Duration::from_mins(7)),
        lines: Some((48, 12)),
        price: Some(1.84),
        models: vec![ModelTokens {
            model: "claude-opus-5-6".to_owned(),
            read: 12_000,
            cached: 840_000,
            written: 9_000,
        }],
    };
    let context = Fill {
        tokens: Some(62_000),
        room: Some(200_000),
        share: Some(0.31),
        parts: vec![(Filled::Messages, 41_000), (Filled::Tools, 14_000)],
    };
    let text = |taken, context, by_plan| {
        let mut out = String::new();
        let shown = Shown {
            title: String::new(),
            taken,
            context,
            by_plan,
        };
        conversation_part(&mut out, &shown);
        out
    };
    assert_eq!(
        text(Some(&taken), Some(&context), true),
        "context         31%, 62k of 200k tokens\n\
        \x20 messages 41k · tools 14k\n\
         time            12 min, Claude answered for 7 min\n\
         lines           +48 -12\n\
         at API prices   about $1.84, not billed: your plan pays\n\
         \n\
         model           read     from cache   written\n\
         Opus 5.6        12k      840k         9k\n"
    );
    let empty = Taken::default();
    let bare = text(Some(&empty), None, false);
    assert_eq!(bare.matches(UNSAID).count(), 4, "{bare}");
    let small = Taken {
        price: Some(0.001),
        ..taken.clone()
    };
    assert!(text(Some(&small), None, false).contains("less than $0.01\n"));
    assert_eq!(
        text(None, None, true),
        "The numbers come with the next answer.\n"
    );
}

#[test]
fn causes_of_the_day_and_the_week() {
    let share = |cause, share| Share { cause, share };
    let mut known = Known::default();
    known.at = Some(NOW);
    known.causes = Some(Causes {
        day: vec![
            share(Cause::LongConversations, 0.38),
            share(Cause::Helper("tests".to_owned()), 0.21),
        ],
        week: vec![
            share(Cause::Scheduled, 0.5),
            share(Cause::LongConversations, 0.41),
        ],
    });
    let text = |known: &Known| {
        let mut out = String::new();
        causes(&mut out, &section(known));
        out
    };
    assert_eq!(
        text(&known),
        "\n## What used the limits\n\n\
         On this computer only, shares overlap.\n\n\
        \x20                   24 hours  7 days\n\
         long conversations  38%       41%\n\
         helper agent tests  21%       -\n\
         scheduled prompts   -         50%\n"
    );
    known.causes = Some(Causes::default());
    assert!(text(&known).ends_with("Nothing stands out.\n"));
    known.causes = None;
    assert!(text(&known).ends_with("Claude Code did not say\n"));
}
