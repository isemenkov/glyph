use std::time::{Duration, Instant, SystemTime};

use glyph_core::EditTime;

/// How far the clock may leave the instants before it is read anew.
const DRIFT: Duration = Duration::from_secs(1);

/// The clock time of instants. `Instant` stands still while the machine
/// sleeps, so the pair is read anew once the two have drifted apart; until
/// then equal steps of one are equal steps of the other.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Clock {
    instant: Instant,
    clock: SystemTime,
}

impl Clock {
    pub(crate) fn new() -> Self {
        Self {
            instant: Instant::now(),
            clock: SystemTime::now(),
        }
    }

    pub(crate) fn at(&mut self, instant: Instant) -> EditTime {
        self.keep_up(Self::new());
        EditTime {
            instant,
            clock: self.clock_of(instant),
        }
    }

    fn keep_up(&mut self, now: Self) {
        let expected = self.clock_of(now.instant);
        let drift = now
            .clock
            .duration_since(expected)
            .unwrap_or_else(|err| err.duration());
        if drift > DRIFT {
            *self = now;
        }
    }

    fn clock_of(&self, instant: Instant) -> SystemTime {
        let clock = match instant.checked_duration_since(self.instant) {
            Some(after) => self.clock.checked_add(after),
            None => self.clock.checked_sub(self.instant.duration_since(instant)),
        };
        clock.unwrap_or(self.clock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_steps_stay_equal() {
        let mut clock = Clock::new();
        let start = clock.instant;
        let minute = Duration::from_mins(1);
        let first = clock.at(start).clock;
        assert_eq!(clock.at(start + minute).clock, first + minute);
        assert_eq!(clock.at(start).clock, first);
        if let Some(before) = start.checked_sub(minute) {
            assert_eq!(clock.at(before).clock, first - minute);
        }
    }

    #[test]
    fn a_sleep_or_a_set_clock_is_followed() {
        let old = Clock::new();
        let hour = Duration::from_hours(1);
        for (clock, follows) in [
            (old.clock + hour, true),
            (old.clock - hour, true),
            (old.clock + DRIFT, false),
            (old.clock - DRIFT, false),
        ] {
            let mut kept = old;
            kept.keep_up(Clock { clock, ..old });
            let expected = if follows { clock } else { old.clock };
            assert_eq!(kept.clock_of(old.instant), expected);
        }
    }
}
