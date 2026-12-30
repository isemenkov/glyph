//! `earlier` and `later`: through the undo history in the order the
//! changes were made, by a number of changes or a time.

use std::num::NonZeroU64;
use std::time::{Duration, SystemTime};

use glyph_core::grapheme::snap_to_grapheme_prev;
use glyph_core::{History, Revision};

use crate::command::Context;
use crate::commands::settle_cursors;
use crate::error::EditorError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    Earlier,
    Later,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Distance {
    Changes(usize),
    Time(Duration),
}

pub(crate) fn earlier(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    travel(ctx, Way::Earlier, Distance::Changes(ctx.count()))
}

pub(crate) fn later(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    travel(ctx, Way::Later, Distance::Changes(ctx.count()))
}

/// `:earlier` and `:later` with what was typed after them; one change
/// for nothing.
///
/// # Errors
///
/// `NotAHistoryDistance`; as `Editor::go_to_revision`.
pub(crate) fn typed(
    ctx: &mut Context<'_>,
    way: Way,
    argument: Option<&str>,
) -> Result<(), EditorError> {
    let distance = match argument {
        None => Distance::Changes(1),
        Some(text) => {
            parse(text).ok_or_else(|| EditorError::NotAHistoryDistance(text.to_owned()))?
        }
    };
    travel(ctx, way, distance)
}

/// A positive number of changes, or of seconds, minutes, hours or days
/// with `s`, `m`, `h` or `d` after it.
fn parse(text: &str) -> Option<Distance> {
    let units = [('s', 1), ('m', 60), ('h', 60 * 60), ('d', 24 * 60 * 60)];
    let timed = units
        .into_iter()
        .find_map(|(unit, seconds)| Some((text.strip_suffix(unit)?, seconds)));
    let (digits, seconds) = timed.map_or((text, None), |(digits, s)| (digits, Some(s)));
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = digits.parse::<NonZeroU64>().ok()?.get();
    Some(match seconds {
        Some(seconds) => Distance::Time(Duration::from_secs(number.saturating_mul(seconds))),
        None => Distance::Changes(usize::try_from(number).unwrap_or(usize::MAX)),
    })
}

fn travel(ctx: &mut Context<'_>, way: Way, distance: Distance) -> Result<(), EditorError> {
    ctx.not_a_change();
    let instant = ctx.now();
    let now = ctx.editor_mut().clock.at(instant).clock;
    let history = ctx.document().history();
    let from = history.current();
    let newest = Revision::new(history.revision_count() - 1);
    let to = match distance {
        Distance::Changes(n) => Revision::new(match way {
            Way::Earlier => from.index().saturating_sub(n),
            Way::Later => from.index().saturating_add(n).min(newest.index()),
        }),
        Distance::Time(time) => at_distance(history, way, time, now),
    };
    let view = ctx.view_id();
    let message = if ctx.editor_mut().go_to_revision(view, to)? {
        settle_cursors(ctx, snap_to_grapheme_prev)?;
        match distance {
            Distance::Changes(_) => steps_text(from, to),
            Distance::Time(_) => ctx.document().edit_time(to).map_or_else(
                || "before the first change".to_owned(),
                |at| clock_text(&at, &jiff::ZonedDateTime::now()),
            ),
        }
    } else {
        match way {
            Way::Earlier if from == Revision::ROOT => "already at the oldest change",
            Way::Later if from == newest => "already at the newest change",
            _ => "no change in that time",
        }
        .to_owned()
    };
    ctx.editor_mut().set_message(message);
    Ok(())
}

/// The revision `time` before or after the current one, counted from its
/// last edit, so that a repeated step goes on. Back from the newest
/// revision counts from `now`; on from the root, which has no time,
/// counts from the first edit.
fn at_distance(history: &History, way: Way, time: Duration, now: SystemTime) -> Revision {
    let from = history.current();
    let newest = Revision::new(history.revision_count() - 1);
    match way {
        Way::Earlier => {
            let base = if from == newest {
                Some(now)
            } else {
                history.edited_at(from)
            };
            base.and_then(|base| base.checked_sub(time))
                .map_or(Revision::ROOT, |at| history.revision_at(at).min(from))
        }
        Way::Later => {
            let base = if from == Revision::ROOT {
                history.edited_at(Revision::new(1))
            } else {
                history.edited_at(from)
            };
            base.and_then(|base| base.checked_add(time))
                .map_or(newest, |at| history.revision_at(at).max(from))
        }
    }
}

fn steps_text(from: Revision, to: Revision) -> String {
    let steps = from.index().abs_diff(to.index());
    let changes = if steps == 1 { "change" } else { "changes" };
    let way = if to < from { "back" } else { "forward" };
    format!("{steps} {changes} {way}")
}

/// The time of day of `at`, with its date unless that is `now`'s.
pub(crate) fn clock_text(at: &jiff::ZonedDateTime, now: &jiff::ZonedDateTime) -> String {
    let time = format!("{:02}:{:02}", at.hour(), at.minute());
    let date = |t: &jiff::ZonedDateTime| (t.year(), t.month(), t.day());
    if date(at) == date(now) {
        return format!("at {time}");
    }
    let (year, month, day) = date(at);
    format!("at {year:04}-{month:02}-{day:02} {time}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_changes_or_times() {
        let secs = |n| Some(Distance::Time(Duration::from_secs(n)));
        for (text, expected) in [
            ("1", Some(Distance::Changes(1))),
            ("12", Some(Distance::Changes(12))),
            ("5s", secs(5)),
            ("10m", secs(600)),
            ("2h", secs(7200)),
            ("3d", secs(259_200)),
            ("18446744073709551615d", secs(u64::MAX)),
            ("18446744073709551616", None),
            ("", None),
            ("0", None),
            ("0m", None),
            ("m", None),
            ("-1", None),
            ("+1", None),
            ("1f", None),
            ("1M", None),
            ("1 m", None),
            ("1mm", None),
            ("1é", None),
        ] {
            assert_eq!(parse(text), expected, "{text}");
        }
    }

    #[test]
    fn steps_are_counted_with_their_way() {
        let text = |from, to| steps_text(Revision::new(from), Revision::new(to));
        assert_eq!(text(3, 0), "3 changes back");
        assert_eq!(text(3, 2), "1 change back");
        assert_eq!(text(0, 1), "1 change forward");
        assert_eq!(text(1, 3), "2 changes forward");
    }

    #[test]
    fn the_date_shows_on_another_day() {
        let at = |seconds| {
            jiff::Timestamp::from_second(seconds)
                .unwrap()
                .to_zoned_datetime(jiff::tz::TimeZone::UTC)
        };
        let day = 24 * 60 * 60;
        let two = 14 * 60 * 60 + 2 * 60;
        assert_eq!(clock_text(&at(two), &at(day - 1)), "at 14:02");
        assert_eq!(clock_text(&at(two), &at(day)), "at 1970-01-01 14:02");
        assert_eq!(clock_text(&at(300), &at(400)), "at 00:05");
    }
}
