use std::path::PathBuf;

use super::*;

const NOW: u64 = 1_800_000_000;
const HOUR: u64 = 3_600;

fn now() -> Now {
    Now {
        millis: NOW * SECOND,
        local: page::local(NOW).unwrap_or_else(|| panic!("no such time")),
    }
}

fn folder(name: &str) -> PathBuf {
    PathBuf::from(format!("/h/{name}"))
}

fn open(id: u64, stands: Standing) -> ConversationReport {
    ConversationReport {
        id,
        first: Some(format!("prompt {id}")),
        account: Some(folder("work")),
        model: Some("claude-opus-5-6".to_owned()),
        mode: "auto".to_owned(),
        context: Some(0.41),
        used: 0,
        stands,
        since: None,
        question: None,
        step: None,
        tasks: 0,
    }
}

fn limit(of: LimitSpan, used: f64, resets: u64) -> LimitReport {
    LimitReport {
        of,
        used: Some(used),
        resets: Some(NOW + resets),
        state: None,
    }
}

fn account(name: &str, limits: Vec<LimitReport>) -> AccountReport {
    AccountReport {
        folder: Some(folder(name)),
        name: name.to_owned(),
        limits,
        told: Some(NOW.cast_signed()),
        ..AccountReport::default()
    }
}

fn editor(project: &str, conversations: Vec<ConversationReport>) -> AgentReport {
    AgentReport {
        project: project.to_owned(),
        place: format!("~/{project}"),
        accounts: Vec::new(),
        conversations,
    }
}

fn shown(reports: &[(Option<&str>, &AgentReport)]) -> String {
    text_of(reports, &now()).marked.text
}

#[test]
fn the_page_of_two_editors_with_two_accounts() {
    let asks = ConversationReport {
        first: Some("Move the import to a queue".to_owned()),
        mode: "manual".to_owned(),
        question: Some("run `php artisan migrate`".to_owned()),
        ..open(1, Standing::NeedsUser)
    };
    let fleet = AgentReport {
        accounts: vec![account(
            "work",
            vec![
                limit(LimitSpan::Week, 0.18, 29 * HOUR),
                limit(LimitSpan::FiveHours, 0.64, 1_450),
            ],
        )],
        ..editor("fleet", vec![asks])
    };
    let works = ConversationReport {
        first: Some("Agents dashboard".to_owned()),
        account: Some(folder("private")),
        since: Some((NOW - 72) * SECOND),
        step: Some("run cargo nextest".to_owned()),
        tasks: 2,
        ..open(4, Standing::Works)
    };
    let done = ConversationReport {
        first: Some("Status box colors".to_owned()),
        account: Some(folder("private")),
        ..open(5, Standing::Done { seconds: 160 })
    };
    let glyph = AgentReport {
        accounts: vec![account(
            "private",
            vec![
                limit(LimitSpan::FiveHours, 0.12, 3 * HOUR),
                limit(LimitSpan::Week, 0.4, 96 * HOUR),
            ],
        )],
        ..editor("glyph", vec![done, works])
    };
    let text = shown(&[(None, &glyph), (Some("f"), &fleet)]);
    let expected = "\
Claude in all projects                               2 work · 1 needs you

private   5h 12%  resets in 3 hours   week 40%  resets in 4 days
work      5h 64%  resets in 24:10     week 18%  resets in 1 day, 5 hours

fleet
  ● needs you           Move the import to a queue   work · Opus 5.6 · manual · context 41%
      asks: run `php artisan migrate`
glyph
  ● working 1:12        Agents dashboard             private · Opus 5.6 · auto · context 41%
      run cargo nextest · 2 in background
  ● done in 2:40        Status box colors            private · Opus 5.6 · auto · context 41%"
        .replace("2 work", "1 work");
    assert_eq!(text, expected);
}

#[test]
fn an_editor_alone_without_conversations() {
    let text = shown(&[(None, &editor("glyph", Vec::new()))]);
    assert_eq!(text, "Claude in all projects\n\nglyph  no conversation");
    let nowhere = shown(&[(None, &AgentReport::default())]);
    assert!(nowhere.ends_with("\nno project  no conversation"));
}

#[test]
fn who_needs_the_user_comes_first_then_who_works_then_the_last_used() {
    let used = |id, stands, used| ConversationReport {
        used,
        ..open(id, stands)
    };
    let a = editor(
        "a",
        vec![
            used(1, Standing::Ready, 5),
            used(2, Standing::Ready, 9),
            used(3, Standing::Stopping, 1),
        ],
    );
    let b = editor("B", Vec::new());
    let c = editor(
        "c",
        vec![used(1, Standing::Works, 9), used(2, Standing::NeedsUser, 0)],
    );
    let text = text_of(&[(None, &a), (Some("b"), &b), (Some("c"), &c)], &now());
    let rows: Vec<(Option<String>, Option<u64>)> = text
        .rows
        .into_iter()
        .flatten()
        .map(|row| (row.editor, row.conversation))
        .collect();
    let c = Some("c".to_owned());
    assert_eq!(
        rows,
        [
            (c.clone(), None),
            (c.clone(), Some(2)),
            (c, Some(1)),
            (None, None),
            (None, Some(3)),
            (None, Some(2)),
            (None, Some(1)),
            (Some("b".to_owned()), None),
        ]
    );
}

#[test]
fn two_projects_of_one_name_are_told_apart() {
    let one = editor("app", Vec::new());
    let other = AgentReport {
        place: "~/old/app".to_owned(),
        ..editor("app", Vec::new())
    };
    let text = shown(&[(None, &one), (Some("x"), &other)]);
    assert!(text.ends_with("app  ~/app  no conversation\napp  ~/old/app  no conversation"));
}

#[test]
fn the_limits_told_last_win_and_unused_accounts_are_left_out() {
    let told = |used, told| AgentReport {
        accounts: vec![
            AccountReport {
                told: Some(told),
                ..account("work", vec![limit(LimitSpan::FiveHours, used, HOUR)])
            },
            account("spare", vec![limit(LimitSpan::FiveHours, 0.99, HOUR)]),
        ],
        ..editor("a", vec![open(1, Standing::Ready)])
    };
    let at = NOW.cast_signed();
    let (old, new) = (told(0.1, at - 60), told(0.7, at));
    for reports in [
        [(None, &old), (Some("b"), &new)],
        [(None, &new), (Some("b"), &old)],
    ] {
        let text = shown(&reports);
        assert!(text.contains("work   5h 70%  resets in 1 hour\n"), "{text}");
        assert!(!text.contains("spare"));
        assert!(!text.contains("work · Opus"));
    }
}

#[test]
fn limits_say_when_they_are_old_reset_or_not_known() {
    let with = |account: AccountReport| {
        let report = AgentReport {
            accounts: vec![account],
            ..editor("a", vec![open(1, Standing::Ready)])
        };
        shown(&[(None, &report)])
            .lines()
            .nth(2)
            .unwrap_or_default()
            .to_owned()
    };
    let fresh = account("work", vec![limit(LimitSpan::Week, 0.2, HOUR)]);
    assert_eq!(with(fresh.clone()), "work   week 20%  resets in 1 hour");
    let old = AccountReport {
        told: Some((NOW - OLD).cast_signed()),
        ..fresh.clone()
    };
    assert!(with(old).contains("   as of "));
    let failed = AccountReport {
        failed: true,
        ..fresh
    };
    assert!(with(failed).contains("   as of "));
    let reset = account("work", vec![limit(LimitSpan::Week, 0.2, 0)]);
    assert_eq!(with(reset), "work   week reset");
    assert_eq!(
        with(account("work", Vec::new())),
        "work   limits not known yet"
    );
    let paid = AccountReport {
        note: Some(AccountNote::PaidByUse),
        ..account("work", Vec::new())
    };
    assert_eq!(with(paid), "work   paid by use");
}

#[test]
fn nothing_another_editor_says_breaks_a_line() {
    let odd = ConversationReport {
        first: Some("a\nb\u{1b}[0m".to_owned()),
        question: Some("run\r\nrm \u{202e}x".to_owned()),
        mode: "m\n".to_owned(),
        ..open(1, Standing::NeedsUser)
    };
    let report = AgentReport {
        project: "p\nq".to_owned(),
        ..editor("p", vec![odd])
    };
    let text = text_of(&[(Some("x"), &report)], &now());
    assert_eq!(text.marked.text.lines().count(), text.rows.len());
    assert!(
        !text
            .marked
            .text
            .chars()
            .any(|c| c.is_control() && c != '\n')
    );
}

#[test]
fn a_line_is_followed_to_its_conversation_or_the_nearest() {
    let doing = |id, stands, step: Option<&str>| ConversationReport {
        step: step.map(str::to_owned),
        ..open(id, stands)
    };
    let text = |conversations| text_of(&[(None, &editor("a", conversations))], &now());
    let old = text(vec![
        doing(1, Standing::Works, Some("thinks")),
        doing(2, Standing::Ready, None),
        doing(3, Standing::Ready, None),
    ]);
    let new = text(vec![
        doing(1, Standing::Ready, None),
        doing(2, Standing::NeedsUser, None),
    ]);
    let line = |text: &Text, id| {
        text.rows
            .iter()
            .position(|row| row.as_ref().is_some_and(|row| row.conversation == Some(id)))
            .unwrap_or_else(|| panic!("no {id}"))
    };
    assert_eq!(old.follow(&new, line(&old, 2)), Some(line(&new, 2)));
    assert_eq!(old.follow(&new, line(&old, 1)), Some(line(&new, 1)));
    assert_eq!(old.follow(&new, line(&old, 1) + 1), Some(line(&new, 1)));
    assert_eq!(old.follow(&new, line(&old, 3)), Some(line(&new, 2)));
    assert_eq!(old.follow(&new, 0), None);
    assert_eq!(old.follow(&Text::default(), line(&old, 3)), None);
}

#[test]
fn the_page_changes_with_a_turn_a_reset_and_the_age_of_limits() {
    let of = |since, accounts| AgentReport {
        accounts,
        ..editor(
            "a",
            vec![ConversationReport {
                since,
                ..open(1, Standing::Works)
            }],
        )
    };
    let next = |report: &AgentReport| next_change(&[(None, report)], NOW * SECOND + 250);
    assert_eq!(next(&of(None, Vec::new())), None);
    assert_eq!(next(&of(Some(NOW * SECOND), Vec::new())), Some(750));
    assert_eq!(next(&of(Some(NOW * SECOND + 500), Vec::new())), Some(1_250));
    let told = |resets| vec![account("work", vec![limit(LimitSpan::Week, 0.2, resets)])];
    assert_eq!(next(&of(None, told(100))), Some(750));
    assert_eq!(next(&of(None, told(0))), Some(OLD * SECOND - 250));
    let old = vec![AccountReport {
        told: Some(0),
        ..account("work", Vec::new())
    }];
    assert_eq!(next(&of(None, old)), None);
}
