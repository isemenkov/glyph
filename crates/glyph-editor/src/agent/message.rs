//! The message that hands the comments to the agent. Its wording was
//! tried with the agent, so a change of it needs another try.

use std::fmt::Write as _;
use std::ops::Range;

use super::comments::CommentKind;

const HEAD: &str = "\
I reviewed your changes. Handle every numbered comment.
- change: edit the files as asked.
- question: answer it and do not edit any file for it.
Line numbers are those of the files as they are now. Where a number and
the quoted text disagree, trust the text. Answer by number.";

/// As `HEAD`, for the no to a plan.
const PLAN_HEAD: &str = "\
I reviewed your plan. Do not carry it out yet. Handle every numbered
comment, then offer the changed plan.
- change: change the plan as asked.
- question: answer it in your text, and change the plan only where the
  answer calls for it.
Line numbers are those of the plan and of the files as they are now.
Where a number and the quoted text disagree, trust the text. Answer by
number.";

/// Lines a quote shows whole.
const WHOLE: usize = 20;
/// Lines shown of each end of a longer one.
const ENDS: usize = 5;

/// What a comment is on, lines counted from zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Subject {
    Lines { path: String, lines: Range<usize> },
    Removed { path: String, lines: Range<usize> },
    Gone { path: String, lines: Range<usize> },
    File { path: String },
    Answer,
    EarlierAnswer,
    Plan { lines: Range<usize> },
    PlanGone { lines: Range<usize> },
    EarlierPlan,
}

impl Subject {
    fn text(&self) -> String {
        match self {
            Self::Lines { path, lines } => format!("{path} {}", numbers(lines)),
            Self::Removed { path, lines } if lines.len() > 1 => {
                format!("{path}, removed lines, were {}", numbers(lines))
            }
            Self::Removed { path, lines } => {
                format!("{path}, removed line, was {}", numbers(lines))
            }
            Self::Gone { path, lines } if lines.len() > 1 => {
                format!("{path}, the lines are gone, were {}", numbers(lines))
            }
            Self::Gone { path, lines } => {
                format!("{path}, the line is gone, was {}", numbers(lines))
            }
            Self::File { path } => format!("{path}, the whole file"),
            Self::Answer => "your answer".to_owned(),
            Self::EarlierAnswer => "an answer in an earlier conversation".to_owned(),
            Self::Plan { lines } => format!("your plan, {}", numbers(lines)),
            Self::PlanGone { lines } if lines.len() > 1 => {
                format!("your plan, the lines are gone, were {}", numbers(lines))
            }
            Self::PlanGone { lines } => {
                format!("your plan, the line is gone, was {}", numbers(lines))
            }
            Self::EarlierPlan => "a plan in an earlier conversation".to_owned(),
        }
    }
}

/// `line 42` or `lines 57-58`, from lines counted from zero.
pub(super) fn numbers(lines: &Range<usize>) -> String {
    if lines.len() > 1 {
        format!("lines {}-{}", lines.start + 1, lines.end)
    } else {
        format!("line {}", lines.start + 1)
    }
}

/// A comment as the message tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Told {
    pub(super) number: usize,
    pub(super) kind: CommentKind,
    pub(super) subject: Subject,
    /// The text it was written on; `None` for a whole file.
    pub(super) quote: Option<String>,
    /// The text there now, when it is another.
    pub(super) now: Option<String>,
    /// The lines around it, when its text is there more than once.
    pub(super) around: Option<String>,
    pub(super) text: String,
}

/// The comments as a prompt, or with `plan` as the no to a plan.
pub(super) fn message(comments: &[Told], plan: bool) -> String {
    let mut out = if plan { PLAN_HEAD } else { HEAD }.to_owned();
    for comment in comments {
        let _ = write!(
            out,
            "\n\n{}. {}, {}",
            comment.number,
            comment.kind.name(),
            comment.subject.text()
        );
        if let Some(quote) = &comment.quote {
            if comment.now.is_some() {
                out.push_str("\n   It was written on:");
            }
            push_quote(&mut out, quote);
        }
        if let Some(now) = &comment.now {
            out.push_str("\n   The text there now:");
            push_quote(&mut out, now);
        }
        if let Some(around) = &comment.around {
            out.push_str("\n   This text is there more than once; with the lines around it:");
            push_quote(&mut out, around);
        }
        for line in lines(comment.text.trim_end()) {
            push_line(&mut out, "   ", line);
        }
    }
    out
}

fn push_quote(out: &mut String, quote: &str) {
    let lines: Vec<&str> = lines(quote).collect();
    if lines.len() <= WHOLE {
        for line in lines {
            push_line(out, "   > ", line);
        }
        return;
    }
    for line in &lines[..ENDS] {
        push_line(out, "   > ", line);
    }
    let _ = write!(out, "\n   ({} lines left out)", lines.len() - 2 * ENDS);
    for line in &lines[lines.len() - ENDS..] {
        push_line(out, "   > ", line);
    }
}

fn push_line(out: &mut String, before: &str, line: &str) {
    out.push('\n');
    out.push_str(format!("{before}{line}").trim_end());
}

/// Lines by any break, so that none in a text starts a line of its own.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split("\r\n").flat_map(|part| {
        part.split([
            '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
        ])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEN: &str = "

1. change, src/net.rs line 42
   > for _ in 0..10 {
   Take the count from the config, not a literal.

2. question, src/net.rs lines 57-58
   > let guard = self.state.lock();
   > self.connect()?;
   Why is the lock held here?

3. change, src/config.rs, removed line, was line 12
   > if port == 0 { return Err(Error::Port); }
   Keep this check.

4. change, src/net.rs line 81
   >     x += 1;
   This text is there more than once; with the lines around it:
   > fn b() {
   >     x += 1;
   > }
   Only here.

5. change, src/net.rs lines 91-113
   > let v1 = 1;
   > let v2 = 2;
   > let v3 = 3;
   > let v4 = 4;
   > let v5 = 5;
   (13 lines left out)
   > let v19 = 19;
   > let v20 = 20;
   > let v21 = 21;
   > let v22 = 22;
   > let v23 = 23;
   Too long.

6. change, src/net.rs line 121
   It was written on:
   > let tries = 3;
   The text there now:
   > let tries = 4;
   Name it.

7. change, src/config.rs, the lines are gone, were lines 4-5
   > a();
   > b();
   Where did this go?

8. change, src/config.rs, the whole file
   Split this file.

9. change, your answer
   > It is safe.
   First line.

   10. change, last line.

10. change, an answer in an earlier conversation
   > Done.
   Is it?";

    fn told(number: usize, subject: Subject, quote: &str, text: &str) -> Told {
        Told {
            number,
            kind: CommentKind::Change,
            subject,
            quote: Some(quote.to_owned()),
            now: None,
            around: None,
            text: text.to_owned(),
        }
    }

    fn lines_at(path: &str, lines: Range<usize>) -> Subject {
        Subject::Lines {
            path: path.to_owned(),
            lines,
        }
    }

    #[test]
    fn ten_comments_are_told_by_number() {
        let long: Vec<String> = (1..=23).map(|n| format!("let v{n} = {n};")).collect();
        let net = "src/net.rs";
        let config = || "src/config.rs".to_owned();
        let comments = [
            told(
                1,
                lines_at(net, 41..42),
                "for _ in 0..10 {",
                "Take the count from the config, not a literal.",
            ),
            Told {
                kind: CommentKind::Question,
                ..told(
                    2,
                    lines_at(net, 56..58),
                    "let guard = self.state.lock();\nself.connect()?;",
                    "Why is the lock held here?",
                )
            },
            told(
                3,
                Subject::Removed {
                    path: config(),
                    lines: 11..12,
                },
                "if port == 0 { return Err(Error::Port); }",
                "Keep this check.",
            ),
            Told {
                around: Some("fn b() {\n    x += 1;\n}".to_owned()),
                ..told(4, lines_at(net, 80..81), "    x += 1;", "Only here.")
            },
            told(5, lines_at(net, 90..113), &long.join("\n"), "Too long."),
            Told {
                now: Some("let tries = 4;".to_owned()),
                ..told(6, lines_at(net, 120..121), "let tries = 3;", "Name it.")
            },
            told(
                7,
                Subject::Gone {
                    path: config(),
                    lines: 3..5,
                },
                "a();\nb();",
                "Where did this go?",
            ),
            Told {
                quote: None,
                ..told(8, Subject::File { path: config() }, "", "Split this file.")
            },
            told(
                9,
                Subject::Answer,
                "It is safe.",
                "First line.\n\n10. change, last line.",
            ),
            told(10, Subject::EarlierAnswer, "Done.", "Is it?"),
        ];
        let said = message(&comments, false);
        assert_eq!(said.strip_prefix(HEAD), Some(TEN));
    }

    #[test]
    fn no_text_starts_a_line_of_its_own() {
        let text = "a\r\n1. change\r2. change\u{2028}3. change\u{85}4. change";
        let said = message(&[told(1, Subject::Answer, text, text)], false);
        let comments = &said[HEAD.len()..];
        let own = comments
            .split(['\n', '\r', '\u{2028}', '\u{85}'])
            .filter(|line| !line.is_empty() && !line.starts_with("   "));
        assert_eq!(own.collect::<Vec<_>>(), ["1. change, your answer"]);
    }
}
