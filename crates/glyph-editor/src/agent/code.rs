//! The colors of code in the changes a conversation shows. What is shown
//! are pieces of files, so the colors of one that starts inside a string or
//! a comment may be wrong.

use std::ops::Range;
use std::path::Path;

use glyph_config::Languages;
use glyph_syntax::Grammar;

use super::conversation::plain_chars;
use crate::markup::{HIGHLIGHT_LIMIT, highlight};

/// The chars of code on a line with their highlight names, in order.
pub(super) type Colored = Vec<(Range<usize>, &'static str)>;

/// Where the files of a conversation are and what their languages are.
#[derive(Debug, Clone, Copy)]
pub(super) struct Around<'a> {
    pub(super) root: &'a Path,
    pub(super) languages: &'a Languages,
}

/// Which of the texts before and after a change a line is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Both,
    Old,
    New,
}

/// Colors pieces of files until they are too much.
#[derive(Debug)]
pub(super) struct Painter<'a> {
    languages: &'a Languages,
    /// The bytes still to be read.
    left: usize,
}

impl<'a> Painter<'a> {
    pub(super) const fn new(languages: &'a Languages) -> Self {
        Self {
            languages,
            left: HIGHLIGHT_LIMIT,
        }
    }

    /// The colors of `lines` of the file at `path`, which follow each other
    /// in it, by the chars of each as `plain` writes them.
    pub(super) fn paint(&mut self, path: &str, lines: &[(Side, &str)]) -> Vec<Colored> {
        let mut colors = vec![Colored::new(); lines.len()];
        let language = self.languages.language_for(Path::new(path));
        let Some(grammar) = language.and_then(|language| Grammar::from_name(&language.grammar))
        else {
            return colors;
        };
        let has = |side| lines.iter().any(|&(of, _)| of == side);
        let sides = match (has(Side::Old), has(Side::New)) {
            (true, true) => &[Side::Old, Side::New][..],
            (true, false) => &[Side::Old],
            (false, _) => &[Side::New],
        };
        for &side in sides {
            let shown = lines.iter().enumerate();
            let shown: Vec<(usize, &str)> = shown
                .filter(|(_, (of, _))| *of == side || *of == Side::Both)
                .map(|(n, &(_, text))| (n, text))
                .collect();
            let bytes: usize = shown.iter().map(|(_, text)| text.len() + 1).sum();
            if bytes > self.left {
                self.left = 0;
                return vec![Colored::new(); lines.len()];
            }
            self.left -= bytes;
            for ((n, _), found) in shown.iter().zip(colors_of(grammar, &shown)) {
                colors[*n] = found;
            }
        }
        colors
    }
}

/// What a piece of a file needs before it to be read as code.
fn opening(grammar: Grammar, lines: &[(usize, &str)]) -> &'static str {
    let first = lines.iter().map(|(_, text)| text.trim_start());
    let is_markup = first
        .filter(|text| !text.is_empty())
        .take(1)
        .any(|text| text.starts_with('<'));
    if grammar == Grammar::Php && !is_markup {
        "<?php\n"
    } else {
        ""
    }
}

fn colors_of(grammar: Grammar, lines: &[(usize, &str)]) -> Vec<Colored> {
    let mut code = opening(grammar, lines).to_owned();
    let mut starts = Vec::with_capacity(lines.len());
    for (_, text) in lines {
        starts.push(code.len());
        code.push_str(text);
        code.push('\n');
    }
    let (spans, _) = highlight(grammar, &code);
    let mut next = 0;
    let of_line = |(&start, (_, text)): (&usize, &(usize, &str))| {
        let end = start + text.len();
        while spans.get(next).is_some_and(|(bytes, _)| bytes.end <= start) {
            next += 1;
        }
        let here = spans[next..]
            .iter()
            .take_while(|(bytes, _)| bytes.start < end);
        let (mut at, mut chars) = (0, 0);
        let mut char_of = |byte: usize| {
            chars += text[at..byte].chars().map(plain_chars).sum::<usize>();
            at = byte;
            chars
        };
        here.map(|(bytes, name)| {
            let from = char_of(bytes.start.max(start) - start);
            (from..char_of(bytes.end.min(end) - start), *name)
        })
        .filter(|(chars, _)| !chars.is_empty())
        .collect()
    };
    starts.iter().zip(lines).map(of_line).collect()
}

/// Whether `name` is of what themes set back. None of it may be missed
/// before a yes.
pub(super) fn is_quiet(name: &str) -> bool {
    ["comment", "markup"]
        .iter()
        .any(|quiet| name.split('.').next() == Some(quiet))
}

#[cfg(test)]
mod tests;
