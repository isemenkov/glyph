//! The fzf words of a query matched against one text: what every ranked
//! picker and tree filter scores with.

use nucleo_matcher::pattern::{Atom, AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Matcher, Utf32Str};

/// A query's words in fzf syntax, smart case and smart normalization.
#[derive(Debug, Clone)]
pub(crate) struct WordPattern {
    words: Pattern,
    /// The words that read ASCII text as chars, see `needs_chars`.
    anchored: Pattern,
}

impl WordPattern {
    pub(crate) fn parse(text: &str) -> Self {
        let mut words = Pattern::parse(text, CaseMatching::Smart, Normalization::Smart);
        let mut anchored = Pattern::default();
        anchored.atoms = words
            .atoms
            .extract_if(.., |atom| needs_chars(atom))
            .collect();
        Self { words, anchored }
    }

    /// The words' scores on `text` added up, `None` when one does not
    /// match. `chars` is a buffer kept between texts.
    pub(crate) fn score(
        &self,
        text: &str,
        chars: &mut Vec<char>,
        matcher: &mut Matcher,
    ) -> Option<u32> {
        self.score_and_len(text, chars, matcher)
            .map(|(score, _)| score)
    }

    /// `score` with the chars in `text`, known from matching it.
    #[inline]
    pub(crate) fn score_and_len(
        &self,
        text: &str,
        chars: &mut Vec<char>,
        matcher: &mut Matcher,
    ) -> Option<(u32, usize)> {
        let hay = haystack(text, chars);
        let len = hay.len();
        let score = self.words.score(hay, matcher)?;
        if self.anchored.atoms.is_empty() {
            return Some((score, len));
        }
        let anchored = self.anchored.score(as_chars(text, chars), matcher)?;
        Some((score.saturating_add(anchored), len))
    }

    /// Appends the char indices of `text` the words match, word by word.
    pub(crate) fn indices(
        &self,
        text: &str,
        chars: &mut Vec<char>,
        matcher: &mut Matcher,
        indices: &mut Vec<u32>,
    ) {
        self.words.indices(haystack(text, chars), matcher, indices);
        if !self.anchored.atoms.is_empty() {
            self.anchored
                .indices(as_chars(text, chars), matcher, indices);
        }
    }
}

/// Whether `atom` must be given ASCII text as chars: `nucleo-matcher`
/// 0.3.1 compares an anchored case-sensitive word with the whole text
/// instead of its start or end when both are ASCII bytes. The other words
/// keep the bytes, as a non-ASCII word can match the chars of a text
/// whose bytes it does not match.
fn needs_chars(atom: &Atom) -> bool {
    matches!(
        atom.kind,
        AtomKind::Prefix | AtomKind::Postfix | AtomKind::Exact
    ) && matches!(
        atom.needle_text(),
        Utf32Str::Ascii(word) if word.iter().any(u8::is_ascii_uppercase)
    )
}

/// `text` as the matcher reads it, its chars kept in `chars` when it is
/// not ASCII, so match indices are char indices. `Utf32Str::new` folds
/// each grapheme to its first char and keeps some non-ASCII text as
/// bytes, which would index neither chars nor bytes.
fn haystack<'a>(text: &'a str, chars: &'a mut Vec<char>) -> Utf32Str<'a> {
    if text.is_ascii() {
        return Utf32Str::Ascii(text.as_bytes());
    }
    as_chars(text, chars)
}

fn as_chars<'a>(text: &str, chars: &'a mut Vec<char>) -> Utf32Str<'a> {
    chars.clear();
    chars.extend(text.chars());
    Utf32Str::Unicode(chars)
}

#[cfg(test)]
mod tests {
    use nucleo_matcher::Config;

    use super::*;

    fn matched(query: &str, text: &str) -> Option<Vec<u32>> {
        let pattern = WordPattern::parse(query);
        let mut matcher = Matcher::new(Config::DEFAULT);
        let mut chars = Vec::new();
        pattern.score(text, &mut chars, &mut matcher)?;
        let mut indices = Vec::new();
        pattern.indices(text, &mut chars, &mut matcher, &mut indices);
        indices.sort_unstable();
        Some(indices)
    }

    #[test]
    fn anchored_capitals_match_ascii_and_other_text_alike() {
        assert_eq!(matched("^Ab", "Abc"), Some(vec![0, 1]));
        assert_eq!(matched("^Ab", "Ab\u{e9}"), Some(vec![0, 1]));
        assert_eq!(matched("Bc$", "aBc"), Some(vec![1, 2]));
        assert_eq!(matched("Bc$", "\u{e9}Bc"), Some(vec![1, 2]));
        assert_eq!(matched("^Ab$", "Ab"), Some(vec![0, 1]));
        assert_eq!(matched("^Ab$", "Abc"), None);
        assert_eq!(matched("^Ab", "abc"), None);
        assert_eq!(matched("^Ab", "xAb"), None);
    }

    #[test]
    fn an_anchored_capital_leaves_the_other_words_as_they_are() {
        assert_eq!(matched("^Ab d", "Abcd"), Some(vec![0, 1, 3]));
        assert_eq!(matched("^Ab x", "Abcd"), None);
        assert_eq!(matched("a\u{301}", "BA"), None);
        assert_eq!(matched("a\u{301} ^B", "BA"), None);
        assert_eq!(matched("^a\u{301}", "ab"), None);
    }

    #[test]
    fn an_anchored_capital_scores_as_its_lower_case_word() {
        let score = |query: &str, text: &str| {
            WordPattern::parse(query).score(
                text,
                &mut Vec::new(),
                &mut Matcher::new(Config::DEFAULT),
            )
        };
        assert!(score("^Ab c", "Ab c") > Some(0));
        assert_eq!(score("^Ab c", "Ab c"), score("^ab c", "Ab c"));
        assert_eq!(score("Bc$", "aBc"), score("bc$", "aBc"));
    }
}
