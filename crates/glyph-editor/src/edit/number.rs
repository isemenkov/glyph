//! Adding to the integer at each selection, its written form kept: sign,
//! `0x` / `0o` / `0b` prefix, letter case, leading zeros and `_`
//! separators.

use std::collections::BTreeMap;

use glyph_core::{Assoc, ChangeSet, Direction, Edit, Range, RopeSlice, Transaction};

use crate::command::Context;
use crate::commands::snap_out;
use crate::cursor;
use crate::error::EditorError;
use crate::mode::Mode;

pub(crate) fn increment(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let count = i128::try_from(ctx.count()).unwrap_or(i128::MAX);
    add(ctx, count)
}

pub(crate) fn decrement(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let count = i128::try_from(ctx.count()).unwrap_or(i128::MAX);
    add(ctx, -count)
}

/// Changes the number of each range once, however many ranges share it;
/// a range then covers its number, one without a number stays.
fn add(ctx: &mut Context<'_>, amount: i128) -> Result<(), EditorError> {
    let mode = ctx.mode();
    if mode == Mode::Insert {
        return Ok(());
    }
    ctx.check_writable()?;
    let text = ctx.text().slice(..);
    let selection = ctx.selection().clone();
    let numbers: Vec<Option<Number>> = selection
        .iter()
        .map(|&range| number_of(text, range))
        .collect();
    let mut replaced: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    for number in numbers.iter().flatten() {
        if let Some(new) = number.plus(amount) {
            replaced.insert(number.from, (number.to, new));
        }
    }
    if replaced.is_empty() {
        let message = if numbers.iter().any(Option::is_some) {
            "the number is at its limit"
        } else {
            "no number to change"
        };
        ctx.editor_mut().set_message(message);
        return Ok(());
    }
    let edits = replaced
        .iter()
        .map(|(&from, (to, new))| Edit::replace(from, *to, new.as_str()));
    let changes = ChangeSet::from_edits(text.len_chars(), edits)?;
    let mut found = numbers.iter();
    let after = selection.transform(|range| {
        let new = found
            .next()
            .and_then(Option::as_ref)
            .and_then(|number| Some((number.from, replaced.get(&number.from)?)));
        let (from, to) = match new {
            Some((from, (_, new))) => {
                let from = changes.map_pos(from, Assoc::Before);
                (from, from + new.chars().count())
            }
            None => (
                changes.map_pos(range.from(), Assoc::After),
                changes.map_pos(range.to(), Assoc::Before),
            ),
        };
        match range.direction() {
            Direction::Forward => Range::new(from, to),
            Direction::Backward => Range::new(to, from),
        }
    });
    ctx.apply(&Transaction::new(changes).with_selection(after))?;
    let text = ctx.text().slice(..);
    let snapped = ctx
        .selection()
        .transform(|range| snap_out(text, range, mode));
    ctx.set_selection(snapped)
}

/// The first number `range` touches, else the first after it on its last
/// line.
fn number_of(text: RopeSlice<'_>, range: Range) -> Option<Number> {
    let last = range.to().saturating_sub(1).max(range.from());
    let end = cursor::line_content_end(text, text.char_to_line(last));
    find(text.slice(..end), range.from())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Number {
    from: usize,
    to: usize,
    /// `None` when it does not fit an `i128`.
    value: Option<i128>,
    form: Form,
}

/// How a number is written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Form {
    /// `0x`, `0o`, `0b` in either case with a `_` that follows it; empty
    /// for a decimal.
    prefix: String,
    radix: u32,
    upper: bool,
    digits: usize,
    /// The fewest digits to write, zeros filling them up.
    width: usize,
    /// How many digits follow each `_`, ascending.
    separators: Vec<usize>,
}

impl Number {
    /// The text with `amount` added, stopping at the limits of `i128` and
    /// at 0 for a prefixed number, which has no sign. `None` when the
    /// value stays or is unknown.
    fn plus(&self, amount: i128) -> Option<String> {
        let value = self.value?;
        let mut new = value.saturating_add(amount);
        if self.form.radix != 10 {
            new = new.max(0);
        }
        (new != value).then(|| self.form.write(new))
    }
}

impl Form {
    fn write(&self, value: i128) -> String {
        let radix = u128::from(self.radix);
        let mut left = value.unsigned_abs();
        let mut reversed = String::new();
        let mut digits = 0;
        while left > 0 || digits < self.width.max(1) {
            if self.separated_at(digits) {
                reversed.push('_');
            }
            let digit = u32::try_from(left % radix)
                .ok()
                .and_then(|digit| char::from_digit(digit, self.radix))
                .unwrap_or('0');
            reversed.push(if self.upper {
                digit.to_ascii_uppercase()
            } else {
                digit
            });
            left /= radix;
            digits += 1;
        }
        let sign = if value < 0 { "-" } else { "" };
        let written: String = reversed.chars().rev().collect();
        format!("{sign}{}{written}", self.prefix)
    }

    /// Whether a `_` goes before the last `digits` digits: where one was,
    /// and in the digits the number grew by at the leftmost group's size.
    fn separated_at(&self, digits: usize) -> bool {
        let Some((&last, before)) = self.separators.split_last() else {
            return false;
        };
        let group = last - before.last().copied().unwrap_or(0);
        self.separators.contains(&digits)
            || (digits >= self.digits && (digits - last).is_multiple_of(group))
    }
}

/// The first number of `text` that ends after `pos`.
fn find(text: RopeSlice<'_>, pos: usize) -> Option<Number> {
    let len = text.len_chars();
    let mut at = pos.min(len);
    while at > 0 && is_word(text.char(at - 1)) {
        at -= 1;
    }
    loop {
        at += text.slice(at..).chars().position(|c| c.is_ascii_digit())?;
        let number = prefixed(text, at).unwrap_or_else(|| decimal(text, at));
        if number.to > pos {
            return Some(number);
        }
        at = number.to;
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn char_before(text: RopeSlice<'_>, pos: usize) -> Option<char> {
    pos.checked_sub(1).and_then(|before| text.get_char(before))
}

fn digit_at(text: RopeSlice<'_>, pos: usize, radix: u32) -> Option<char> {
    text.get_char(pos).filter(|c| c.is_digit(radix))
}

/// The hex, octal or binary number at `from`; not in the middle of a word
/// such as `a0b1`, though `sub_0x40` has one.
fn prefixed(text: RopeSlice<'_>, from: usize) -> Option<Number> {
    if text.get_char(from) != Some('0') || char_before(text, from).is_some_and(char::is_alphabetic)
    {
        return None;
    }
    let letter = text.get_char(from + 1)?;
    let radix = match letter {
        'x' | 'X' => 16,
        'o' | 'O' => 8,
        'b' | 'B' => 2,
        _ => return None,
    };
    let mut prefix = format!("0{letter}");
    let mut to = from + 2;
    if text.get_char(to) == Some('_') {
        prefix.push('_');
        to += 1;
    }
    let mut digits = String::new();
    let mut breaks = Vec::new();
    loop {
        if let Some(digit) = digit_at(text, to, radix) {
            digits.push(digit);
            to += 1;
        } else if !digits.is_empty()
            && text.get_char(to) == Some('_')
            && digit_at(text, to + 1, radix).is_some()
        {
            breaks.push(digits.len());
            to += 1;
        } else {
            break;
        }
    }
    if digits.is_empty() || digit_at(text, to, 10).is_some() {
        return None;
    }
    let upper = digits
        .chars()
        .find(char::is_ascii_alphabetic)
        .unwrap_or(letter)
        .is_ascii_uppercase();
    Some(Number {
        from,
        to,
        value: parse(&digits, radix, false),
        form: Form {
            prefix,
            radix,
            upper,
            digits: digits.len(),
            width: digits.len(),
            separators: from_the_right(&breaks, digits.len()),
        },
    })
}

/// The decimal whose digits start at `start`. Inside a word, as in
/// `test_1_200`, a `_` is part of the word and not a separator. A `-` is
/// the sign unless it follows an operand, as in `a-1` or `2026-12`.
fn decimal(text: RopeSlice<'_>, start: usize) -> Number {
    let mut digits = String::new();
    let mut breaks = Vec::new();
    let mut to = start;
    while let Some(digit) = digit_at(text, to, 10) {
        digits.push(digit);
        to += 1;
    }
    let before = char_before(text, start);
    if digits.len() <= 3 && !before.is_some_and(is_word) {
        while let Some(group) = thousands(text, to) {
            breaks.push(digits.len());
            digits.push_str(&group);
            to += 4;
        }
    }
    let negative = before == Some('-')
        && !char_before(text, start - 1).is_some_and(|c| is_word(c) || matches!(c, ')' | ']'));
    Number {
        from: start - usize::from(negative),
        to,
        value: parse(&digits, 10, negative),
        form: Form {
            prefix: String::new(),
            radix: 10,
            upper: false,
            digits: digits.len(),
            width: if digits.starts_with('0') {
                digits.len()
            } else {
                1
            },
            separators: from_the_right(&breaks, digits.len()),
        },
    }
}

/// The three digits after a `_` at `pos`, when there are exactly three.
fn thousands(text: RopeSlice<'_>, pos: usize) -> Option<String> {
    if text.get_char(pos) != Some('_') || digit_at(text, pos + 4, 10).is_some() {
        return None;
    }
    (pos + 1..pos + 4)
        .map(|at| digit_at(text, at, 10))
        .collect()
}

fn from_the_right(breaks: &[usize], digits: usize) -> Vec<usize> {
    breaks.iter().rev().map(|at| digits - at).collect()
}

fn parse(digits: &str, radix: u32, negative: bool) -> Option<i128> {
    let value = u128::from_str_radix(digits, radix).ok()?;
    if negative {
        0_i128.checked_sub_unsigned(value)
    } else {
        i128::try_from(value).ok()
    }
}

#[cfg(test)]
mod tests {
    use glyph_core::Rope;
    use proptest::prelude::*;

    use super::*;

    fn found(text: &str, pos: usize) -> Option<Number> {
        find(Rope::from_str(text).slice(..), pos)
    }

    fn plus(text: &str, amount: i128) -> Option<String> {
        found(text, 0).and_then(|number| number.plus(amount))
    }

    fn part(text: &str, pos: usize) -> Option<String> {
        found(text, pos).map(|n| text.chars().skip(n.from).take(n.to - n.from).collect())
    }

    #[test]
    fn adds_in_the_same_form() {
        for (text, amount, new) in [
            ("9", 1, "10"),
            ("10", 5, "15"),
            ("10", -1, "9"),
            ("-1", 1, "0"),
            ("0", -1, "-1"),
            ("-9", -1, "-10"),
            ("007", 1, "008"),
            ("-007", 1, "-006"),
            ("000", -1, "-001"),
            ("099", 1, "100"),
            ("999", 1, "1000"),
            ("0x0f", 1, "0x10"),
            ("0x10", -1, "0x0f"),
            ("0xFF", 1, "0x100"),
            ("0xFE", 1, "0xFF"),
            ("0xfe", 1, "0xff"),
            ("0x09", 1, "0x0a"),
            ("0X09", 1, "0X0A"),
            ("0b11", 1, "0b100"),
            ("0o17", 1, "0o20"),
            ("1_000", -1, "999"),
            ("999_999", 1, "1_000_000"),
            ("0xfff_fff_ffff", 1, "0x1_000_000_0000"),
            ("1_000", 1_000_000_000, "1_000_001_000"),
            ("999_999_999", 1, "1_000_000_000"),
            ("0xffff_ffff", 1, "0x1_0000_0000"),
            ("0b_1111_1111", 1, "0b_1_0000_0000"),
            ("0xdeadbeef_01_0002", 1, "0xdeadbeef_01_0003"),
        ] {
            assert_eq!(
                plus(text, amount).as_deref(),
                Some(new),
                "{text} + {amount}"
            );
        }
    }

    #[test]
    fn stops_at_the_limits() {
        let max = i128::MAX.to_string();
        let min = i128::MIN.to_string();
        assert_eq!(plus("5", i128::MAX), Some(max.clone()));
        assert_eq!(plus("-5", i128::MIN), Some(min.clone()));
        assert_eq!(plus(&max, 1), None);
        assert_eq!(plus(&min, -1), None);
        assert_eq!(plus(&min, 1), Some((i128::MIN + 1).to_string()));
        assert_eq!(plus("0x02", -5).as_deref(), Some("0x00"));
        assert_eq!(plus("0x00", -1), None);
        let long = "9".repeat(60);
        assert_eq!(part(&long, 0), Some(long.clone()));
        assert_eq!(plus(&long, -1), None);
    }

    #[test]
    fn finds_the_number_touched_or_the_next() {
        for (text, pos, number) in [
            ("a 12 34", 0, "12"),
            ("a 12 34", 3, "12"),
            ("a 12 34", 4, "34"),
            ("x -5", 2, "-5"),
            ("x -5", 3, "-5"),
            ("a-5", 0, "5"),
            ("2026-12", 5, "12"),
            ("f(x)-1", 0, "1"),
            ("-0x1f", 0, "0x1f"),
            ("0x1f", 1, "0x1f"),
            ("0x1f", 3, "0x1f"),
            ("0xffu8", 0, "0xff"),
            ("0x1_g", 0, "0x1"),
            ("0b12", 0, "0"),
            ("0b12", 1, "12"),
            ("0x", 0, "0"),
            ("a0b1", 0, "0"),
            ("sub_0x40", 0, "0x40"),
            ("x86_64", 0, "86"),
            ("x86_64", 3, "64"),
            ("1920x1080", 4, "1080"),
            ("test_1_200", 0, "1"),
            ("1_000u32", 0, "1_000"),
            ("1_000u32", 5, "32"),
            ("1_0000", 0, "1"),
            ("1__000", 0, "1"),
            ("\u{e9}1_000", 0, "1"),
            ("1.5", 1, "5"),
        ] {
            assert_eq!(
                part(text, pos).as_deref(),
                Some(number),
                "{text:?} at {pos}"
            );
        }
        for (text, pos) in [("", 0), ("abc", 0), ("12 a", 2), ("12", 2), ("\u{663}", 0)] {
            assert_eq!(part(text, pos), None, "{text:?} at {pos}");
        }
    }

    fn separated() -> impl Strategy<Value = String> {
        any::<i128>().prop_map(|value| {
            let digits = value.unsigned_abs().to_string();
            let mut text = String::new();
            for (i, digit) in digits.chars().enumerate() {
                if i > 0 && (digits.len() - i).is_multiple_of(3) {
                    text.push('_');
                }
                text.push(digit);
            }
            if value < 0 { format!("-{text}") } else { text }
        })
    }

    proptest! {
        #[test]
        fn writing_a_number_gives_its_text(
            text in prop_oneof![
                any::<i128>().prop_map(|value| value.to_string()),
                separated(),
                "-?0{0,3}[1-9][0-9]{0,30}",
                "0[xX]_?[0-9a-f]{1,8}(_[0-9a-f]{1,4}){0,4}",
                "0x[0-9A-F]{1,8}(_[0-9A-F]{4}){0,4}",
                "0[oO][0-7]{1,8}(_[0-7]{1,3}){0,4}",
                "0[bB][01]{1,8}(_[01]{1,8}){0,4}",
            ],
        ) {
            let number = found(&text, 0);
            prop_assert!(number.is_some());
            if let Some(number) = number {
                prop_assert_eq!((number.from, number.to), (0, text.len()));
                let written = number.value.map(|value| number.form.write(value));
                let same_case = !text.starts_with("0X");
                if same_case {
                    prop_assert_eq!(written, Some(text));
                } else {
                    prop_assert_eq!(
                        written.map(|written| written.to_lowercase()),
                        Some(text.to_lowercase())
                    );
                }
            }
        }

        #[test]
        fn adding_and_taking_away_gives_the_value_back(
            value in -1_000_000_i128..1_000_000,
            amount in -1_000_000_i128..1_000_000,
        ) {
            let there = plus(&value.to_string(), amount).unwrap_or_else(|| value.to_string());
            prop_assert_eq!(&there, &(value + amount).to_string());
        }

        #[test]
        fn a_found_number_ends_after_the_position(text in "[-0-9a-fx_ .]{0,24}", pos in 0_usize..24) {
            if let Some(number) = found(&text, pos) {
                prop_assert!(number.from < number.to && number.to > pos);
                prop_assert!(number.to <= text.len());
                let written = number.value.map(|value| number.form.write(value).len());
                prop_assert!(written.is_none_or(|len| len <= number.to - number.from));
            }
        }
    }
}
