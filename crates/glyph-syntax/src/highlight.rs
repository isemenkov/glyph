use std::collections::HashSet;
use std::ops::Range;

use glyph_core::Rope;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, Query, QueryCursor};

use crate::grammar::Grammar;
use crate::parse::{Syntax, Tree, merged};

/// Lines longer than this many bytes get no highlights: the query takes
/// about 0.4 µs per byte of one dense line, 1.7 ms at 4 KiB, about what
/// 200 lines of code take.
pub const HIGHLIGHT_LINE_LIMIT: usize = 4 * 1024;

/// Past this many changed ranges and edits apart from each other the
/// whole text counts as changed: each costs the worker up to four
/// queries, and the caller asks for a few screens of lines again at most.
const WIDENED_RANGES: usize = 256;

/// A captured node, the pattern that captured it and the capture's index.
type Capture = (Range<usize>, usize, u32);

/// A capture name of a grammar's highlight query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Highlight {
    grammar: Grammar,
    index: u32,
}

impl Highlight {
    /// Dotted, most general part first, such as `function.method`.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.grammar
            .highlight_names()
            .get(self.index as usize)
            .copied()
            .unwrap_or_default()
    }
}

/// Bytes of the text drawn as one highlight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub bytes: Range<usize>,
    pub highlight: Highlight,
}

/// The highlights of `bytes` from the syntax's tree, sorted and not
/// overlapping, cut to `bytes`. Where captures of one tree overlap the
/// smaller node wins; for one range the later pattern of the query wins,
/// as in `tree-sitter-highlight`. An injected layer paints over its host
/// inside its ranges. Precedence goes by the whole nodes, so a byte's
/// highlight does not depend on `bytes`. Empty without a tree.
#[must_use]
pub fn highlights(syntax: &Syntax, text: &Rope, bytes: Range<usize>) -> Vec<Span> {
    let Some(tree) = syntax.tree() else {
        return Vec::new();
    };
    let bytes = bytes.start.min(text.len_bytes())..bytes.end.min(text.len_bytes());
    if bytes.is_empty() {
        return Vec::new();
    }
    let mut painted: Vec<Option<Highlight>> = vec![None; bytes.len()];
    let mut captures: Vec<Capture> = Vec::new();
    let mut cursor = QueryCursor::new();
    for layer in tree.over(&bytes) {
        let Ok(query) = layer.grammar.highlight_query() else {
            continue;
        };
        let clips: Vec<Range<usize>> = layer
            .clips(&bytes)
            .into_iter()
            .filter(|clip| !clip.is_empty())
            .collect();
        let (Some(first), Some(last)) = (clips.first(), clips.last()) else {
            continue;
        };
        captures.clear();
        let range = first.start..last.end;
        captured(&mut cursor, query, layer.root, text, &range, |capture| {
            if overlap(&capture.0, &range) {
                captures.push(capture);
            }
        });
        captures.sort_unstable_by(|a, b| {
            (a.0.start.cmp(&b.0.start))
                .then(b.0.end.cmp(&a.0.end))
                .then(a.1.cmp(&b.1))
        });
        for (node, _, index) in &captures {
            let highlight = Some(Highlight {
                grammar: layer.grammar,
                index: *index,
            });
            let from = clips.partition_point(|clip| clip.end <= node.start);
            for clip in clips[from..]
                .iter()
                .take_while(|clip| clip.start < node.end)
            {
                let start = node.start.max(clip.start) - bytes.start;
                let end = node.end.min(clip.end) - bytes.start;
                if start < end {
                    painted[start..end].fill(highlight);
                }
            }
        }
    }
    spans(&painted, bytes.start)
}

fn overlap(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

/// Calls `each` with the captures of `query`'s matches that reach into
/// `bytes`; a captured node of such a match may lie outside them.
fn captured(
    cursor: &mut QueryCursor,
    query: &Query,
    root: Node<'_>,
    text: &Rope,
    bytes: &Range<usize>,
    mut each: impl FnMut(Capture),
) {
    cursor.set_byte_range(bytes.clone());
    let source = |node: Node<'_>| {
        text.get_byte_slice(node.byte_range())
            .into_iter()
            .flat_map(|slice| slice.chunks())
            .map(str::as_bytes)
    };
    let mut matches = cursor.matches(query, root, source);
    while let Some(found) = matches.next() {
        for capture in found.captures() {
            let node = capture.node.byte_range();
            each((node, found.pattern_index, capture.index));
        }
    }
}

/// `changed`, the changed ranges of `new` against `old`, and whole every
/// highlighted node whose highlight may differ outside them. It can
/// depend on the node's children, text and siblings (a child makes a
/// comment a doc comment, an info string takes a fence's color), while
/// Tree-sitter's changed ranges cover the child or sibling alone. So
/// where a changed range or an edit is, the nodes the two trees capture
/// otherwise count, and every one crossing a line end: the text before
/// the edit, which its lines were colored by, is not here to compare.
pub(crate) fn widened(
    old: &Tree,
    new: &Tree,
    text: &Rope,
    changed: &[Range<usize>],
) -> Vec<Range<usize>> {
    let len = text.len_bytes();
    let met = merged(
        (changed.iter().chain(&old.edits))
            .map(|range| range.start.min(len)..range.end.min(len))
            .collect(),
    );
    if met.len() > WIDENED_RANGES {
        return std::iter::once(0..len).collect();
    }
    let crosses_lines = |node: &Range<usize>| {
        let last = node.end.saturating_sub(1).max(node.start);
        text.byte_to_line(node.start.min(len)) != text.byte_to_line(last.min(len))
    };
    let mut widened = changed.to_vec();
    let mut cursor = QueryCursor::new();
    for end in met.iter().flat_map(ends) {
        let before = nodes(&mut cursor, old, text, &end);
        let after = nodes(&mut cursor, new, text, &end);
        for (node, _) in before.symmetric_difference(&after) {
            widened.push(node.clone());
        }
        for (node, _) in before.intersection(&after) {
            if overlap(node, &end) && crosses_lines(node) {
                widened.push(node.clone());
            }
        }
    }
    merged(widened)
}

/// The first and the last byte of `range`, not empty: a node sharing
/// bytes with it and reaching past it holds one of them.
fn ends(range: &Range<usize>) -> impl Iterator<Item = Range<usize>> + use<> {
    let last = range.end - 1;
    let first = (range.start < last).then_some(range.start);
    first.into_iter().chain([last]).map(|byte| byte..byte + 1)
}

/// The nodes the matches reaching into `bytes` highlight, in every layer.
fn nodes(
    cursor: &mut QueryCursor,
    tree: &Tree,
    text: &Rope,
    bytes: &Range<usize>,
) -> HashSet<(Range<usize>, Highlight)> {
    let mut nodes = HashSet::new();
    for layer in tree.over(bytes) {
        let Ok(query) = layer.grammar.highlight_query() else {
            continue;
        };
        for clip in layer.clips(bytes) {
            captured(cursor, query, layer.root, text, &clip, |capture| {
                let (node, _, index) = capture;
                let grammar = layer.grammar;
                nodes.insert((node, Highlight { grammar, index }));
            });
        }
    }
    nodes
}

fn spans(painted: &[Option<Highlight>], offset: usize) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut start = 0;
    for run in painted.chunk_by(|a, b| a == b) {
        let at = start;
        start += run.len();
        if let Some(highlight) = run[0] {
            spans.push(Span {
                bytes: offset + at..offset + at + run.len(),
                highlight,
            });
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::{Changed, parse};

    const RUST_SAMPLE: &str = "fn main() {\n    let s = \"a\\n\"; // c\n    foo.bar(1);\n}\n";
    const TOML_SAMPLE: &str = "# c\n[a.b]\nk = \"v\"\nn = 1\nt = true\n";
    const JSON_SAMPLE: &str = "{\"a\": [1, null, \"x\\t\"]}";
    const ATTRIBUTE_OVER_STRING: &str = "#[doc = \"x\ny\nz\"]\nstruct S;\n";

    fn syntax(grammar: Grammar, text: &Rope) -> Syntax {
        let mut syntax = Syntax::new(grammar);
        if let Some(tree) = parse(grammar, text, None) {
            syntax.set_tree(tree);
        }
        syntax
    }

    fn named(grammar: Grammar, source: &str, bytes: Range<usize>) -> Vec<(String, &'static str)> {
        let text = Rope::from_str(source);
        highlights(&syntax(grammar, &text), &text, bytes)
            .into_iter()
            .map(|span| (source[span.bytes].to_owned(), span.highlight.name()))
            .collect()
    }

    fn all(grammar: Grammar, source: &str) -> Vec<(String, &'static str)> {
        named(grammar, source, 0..source.len())
    }

    fn pairs(list: &[(&str, &'static str)]) -> Vec<(String, &'static str)> {
        list.iter()
            .map(|&(text, name)| (text.to_owned(), name))
            .collect()
    }

    #[test]
    fn rust_sample() {
        assert_eq!(
            all(Grammar::Rust, RUST_SAMPLE),
            pairs(&[
                ("fn", "keyword"),
                ("main", "function"),
                ("()", "punctuation.bracket"),
                ("{", "punctuation.bracket"),
                ("let", "keyword"),
                ("\"a", "string"),
                ("\\n", "escape"),
                ("\"", "string"),
                (";", "punctuation.delimiter"),
                ("// c", "comment"),
                (".", "punctuation.delimiter"),
                ("bar", "function.method.call"),
                ("(", "punctuation.bracket"),
                ("1", "constant.builtin"),
                (")", "punctuation.bracket"),
                (";", "punctuation.delimiter"),
                ("}", "punctuation.bracket"),
            ])
        );
    }

    #[test]
    fn toml_sample() {
        assert_eq!(
            all(Grammar::Toml, TOML_SAMPLE),
            pairs(&[
                ("# c", "comment"),
                ("[", "punctuation.bracket"),
                ("a", "type"),
                (".", "punctuation.delimiter"),
                ("b", "type"),
                ("]", "punctuation.bracket"),
                ("k", "property"),
                ("=", "operator"),
                ("\"v\"", "string"),
                ("n", "property"),
                ("=", "operator"),
                ("1", "number"),
                ("t", "property"),
                ("=", "operator"),
                ("true", "constant.builtin"),
            ])
        );
    }

    #[test]
    fn json_sample() {
        assert_eq!(
            all(Grammar::Json, JSON_SAMPLE),
            pairs(&[
                ("\"a\"", "string.special.key"),
                ("1", "number"),
                ("null", "constant.builtin"),
                ("\"x", "string"),
                ("\\t", "escape"),
                ("\"", "string"),
            ])
        );
    }

    #[test]
    fn inner_node_beats_its_parent() {
        let source = "#[derive(Debug)]\nstruct S;\n";
        let found = all(Grammar::Rust, source);
        assert_eq!(
            found,
            pairs(&[
                ("#", "attribute"),
                ("[", "punctuation.bracket"),
                ("derive", "attribute"),
                ("(", "punctuation.bracket"),
                ("Debug", "constructor"),
                (")]", "punctuation.bracket"),
                ("struct", "keyword"),
                ("S", "type"),
                (";", "punctuation.delimiter"),
            ])
        );
    }

    #[test]
    fn last_pattern_wins_for_one_node() {
        let found = all(Grammar::Rust, "fn f() { Some(x); MAX; }\n");
        let found: Vec<_> = found
            .into_iter()
            .filter(|(text, _)| text == "Some" || text == "MAX")
            .collect();
        assert_eq!(
            found,
            pairs(&[("Some", "function.call"), ("MAX", "constructor")])
        );
    }

    #[test]
    fn byte_range_clips_the_spans() {
        let source = "fn main() {}\n";
        assert_eq!(
            named(Grammar::Rust, source, 1..5),
            pairs(&[("n", "keyword"), ("ma", "function")])
        );
        assert_eq!(named(Grammar::Rust, source, 5..5), []);
        assert_eq!(named(Grammar::Rust, source, 100..200), []);
    }

    #[test]
    fn predicates_read_nodes_split_across_chunks() {
        let name = "Abcdefghijklmnopqrstuvwxyz".repeat(4);
        let source = format!("fn f() {{ {name}; }}\n");
        let text = Rope::from_str(&source);
        assert!(text.chunks().count() > 1);
        let found = all(Grammar::Rust, &source);
        assert!(found.contains(&(name, "constructor")), "{found:?}");
    }

    #[test]
    fn a_line_inside_two_nodes_starting_above_keeps_its_colors() {
        let line = "#[doc = \"x\n".len().."#[doc = \"x\ny\n".len();
        let expected = pairs(&[("y\n", "string")]);
        assert_eq!(
            named(Grammar::Rust, ATTRIBUTE_OVER_STRING, line.clone()),
            expected
        );
        assert_eq!(
            named(Grammar::Rust, ATTRIBUTE_OVER_STRING, 0..line.end),
            pairs(&[
                ("#", "attribute"),
                ("[", "punctuation.bracket"),
                ("doc = ", "attribute"),
                ("\"x\ny\n", "string"),
            ])
        );
        let whole = all(Grammar::Rust, ATTRIBUTE_OVER_STRING);
        assert!(
            whole.contains(&("\"x\ny\nz\"".to_owned(), "string")),
            "{whole:?}"
        );
    }

    #[test]
    fn every_line_alone_matches_the_whole_text() {
        let samples = [
            (Grammar::Rust, RUST_SAMPLE),
            (Grammar::Rust, ATTRIBUTE_OVER_STRING),
            (Grammar::Rust, "#[derive(Debug)]\nstruct S;\n"),
            (Grammar::Toml, TOML_SAMPLE),
            (Grammar::Json, JSON_SAMPLE),
            (
                Grammar::Json,
                "{\n  \"a\": [\n    1,\n    \"x\\t\"\n  ]\n}\n",
            ),
            (Grammar::Php, crate::fixtures::PHP_PAGE),
            (Grammar::Html, crate::fixtures::HTML),
        ];
        for (grammar, source) in samples {
            let text = Rope::from_str(source);
            let syntax = syntax(grammar, &text);
            let whole = highlights(&syntax, &text, 0..text.len_bytes());
            for line in 0..text.len_lines() {
                let bytes = text.line_to_byte(line)..text.line_to_byte(line + 1);
                let cut: Vec<Span> = whole
                    .iter()
                    .filter_map(|span| {
                        let start = span.bytes.start.max(bytes.start);
                        let end = span.bytes.end.min(bytes.end);
                        (start < end).then_some(Span {
                            bytes: start..end,
                            highlight: span.highlight,
                        })
                    })
                    .collect();
                assert_eq!(
                    highlights(&syntax, &text, bytes.clone()),
                    cut,
                    "{grammar:?} line {line} of {source:?}"
                );
            }
        }
    }

    #[test]
    fn the_line_limit_is_4_kib() {
        assert_eq!(HIGHLIGHT_LINE_LIMIT, 4096);
    }

    #[test]
    fn no_tree_no_highlights() {
        let text = Rope::from_str("fn a() {}");
        assert_eq!(highlights(&Syntax::new(Grammar::Rust), &text, 0..9), []);
    }

    /// `source` with `edits` made, each the bytes it replaces and their
    /// text, and what the tree parsed from the old one changed.
    fn changed(
        grammar: Grammar,
        source: &str,
        edits: &[(Range<usize>, &str)],
    ) -> (String, Changed) {
        let before = Rope::from_str(source);
        let edits = edits.iter().map(|(bytes, text)| {
            let (from, to) = (
                before.byte_to_char(bytes.start),
                before.byte_to_char(bytes.end),
            );
            glyph_core::Edit::replace(from, to, *text)
        });
        let changes = glyph_core::ChangeSet::from_edits(before.len_chars(), edits)
            .unwrap_or_else(|err| panic!("{err}"));
        let mut syntax = syntax(grammar, &before);
        syntax.edit(&crate::input_edits(&changes, &before, syntax.tree()));
        let mut after = before.clone();
        changes
            .apply(&mut after)
            .unwrap_or_else(|err| panic!("{err}"));
        let old = syntax.tree().unwrap_or_else(|| panic!("no tree"));
        let new = parse(grammar, &after, Some(old)).unwrap_or_else(|| panic!("no tree"));
        (after.to_string(), Changed::between(old, &new, &after))
    }

    /// The lines of the text after that the highlight ranges reach.
    fn changed_lines(grammar: Grammar, source: &str, edits: &[(Range<usize>, &str)]) -> Vec<usize> {
        let (after, changed) = changed(grammar, source, edits);
        let line = |byte: usize| after[..byte].matches('\n').count();
        let mut lines: Vec<usize> = (changed.highlights.iter())
            .flat_map(|range| line(range.start)..=line(range.end - 1))
            .collect();
        lines.dedup();
        lines
    }

    #[test]
    fn a_comment_turned_into_a_doc_comment_changes_whole() {
        for source in [
            "fn a() {}\n/* a\n b\n*/\nfn b() {}\n",
            "fn a() {}\n/** a\n b\n*/\nfn b() {}\n",
        ] {
            assert_eq!(
                changed_lines(Grammar::Rust, source, &[(12..12, "*")]),
                [1, 2, 3],
                "{source}"
            );
        }
        assert_eq!(
            changed_lines(Grammar::Rust, "fn a() {}\n/// a\n", &[(12..13, "")]),
            [1]
        );
    }

    #[test]
    fn a_comment_in_an_injected_layer_changes_whole() {
        let source = "text\n\n```rust\n/* a\n b\n*/\nfn a() {}\n```\n";
        let at = source.find("/*").unwrap_or_default() + 2;
        assert_eq!(
            changed_lines(Grammar::Markdown, source, &[(at..at, "*")]),
            [3, 4, 5]
        );
    }

    #[test]
    fn a_node_colored_by_its_sibling_changes_with_it() {
        let source = "```\na\nb\n```\n\ntext\n";
        assert_eq!(
            changed_lines(Grammar::Markdown, source, &[(3..3, "x")]),
            [0, 1, 2]
        );
    }

    #[test]
    fn a_multi_line_node_with_edited_text_changes_whole() {
        let source = "fn a() {\n    b(\"x\ny\nz\");\n    c();\n}\n";
        let at = source.find('y').unwrap_or_default();
        assert_eq!(
            changed_lines(Grammar::Rust, source, &[(at..at, "y")]),
            [1, 2, 3]
        );
    }

    #[test]
    fn typing_outside_multi_line_highlights_adds_nothing() {
        let source = "/* a\nb */\nfn a() {\n    bc(1); // d\n    e();\n}\n";
        for needle in ["c(1)", "(1)", "d\n", "\n    e"] {
            let at = source.find(needle).unwrap_or_default();
            let (_, changed) = changed(Grammar::Rust, source, &[(at..at, "x")]);
            assert_eq!(changed.highlights, changed.syntax, "{needle}");
        }
    }

    #[test]
    fn a_multi_line_node_ending_inside_an_edit_changes_whole() {
        let source = "/* a\nb */\nfn a() {}\n";
        let at = source.find("\nfn").unwrap_or_default();
        assert_eq!(
            changed_lines(Grammar::Rust, source, &[(at..at, " ab")]),
            [0, 1]
        );
    }

    #[test]
    fn a_multi_line_node_starting_where_an_edit_ends_adds_nothing() {
        let (after, changed) = changed(Grammar::Markdown, "~~~\na\nb\n~~~\n", &[(3..3, " ")]);
        let content = after.find('a').unwrap_or_default();
        assert!(
            changed.highlights.iter().all(|range| range.end <= content),
            "{changed:?}"
        );
    }

    #[test]
    fn a_multi_line_node_right_after_an_edit_changes_whole() {
        assert_eq!(
            changed_lines(Grammar::Rust, "fn a() {}/* a\nb */\n", &[(9..9, " ")]),
            [0, 1]
        );
    }

    #[test]
    fn ranges_that_only_touch_do_not_overlap() {
        assert!(!overlap(&(0..2), &(2..4)));
        assert!(!overlap(&(2..4), &(0..2)));
        assert!(overlap(&(0..3), &(2..4)));
        assert!(overlap(&(2..4), &(0..3)));
    }

    #[test]
    fn the_ends_of_a_range_are_its_first_and_last_byte() {
        assert_eq!(ends(&(3..6)).collect::<Vec<_>>(), [3..4, 5..6]);
    }

    #[test]
    fn many_edits_apart_change_the_whole_text() {
        let source = "a;\n\n\n\n".repeat(WIDENED_RANGES + 1);
        let edits: Vec<(Range<usize>, &str)> = (0..=WIDENED_RANGES)
            .map(|n| (n * 6 + 1..n * 6 + 1, "b"))
            .collect();
        let (after, all) = changed(Grammar::Rust, &source, &edits);
        assert_eq!(all.highlights, std::slice::from_ref(&(0..after.len())));
        let (_, fewer) = changed(Grammar::Rust, &source, &edits[1..]);
        assert_eq!(fewer.highlights, fewer.syntax);
    }

    /// The highlight name on the `nth` `needle` of the source, which one
    /// span must cover whole.
    fn on(grammar: Grammar, source: &str, needle: &str, nth: usize) -> &'static str {
        let at = crate::fixtures::find(source, needle, nth);
        let text = Rope::from_str(source);
        highlights(&syntax(grammar, &text), &text, 0..source.len())
            .into_iter()
            .find(|span| span.bytes.start <= at && at + needle.len() <= span.bytes.end)
            .map_or("", |span| span.highlight.name())
    }

    /// A grammar, its source and tokens: text, occurrence, capture name.
    type Tokens = (
        Grammar,
        &'static str,
        &'static [(&'static str, usize, &'static str)],
    );

    #[test]
    #[allow(clippy::too_many_lines)]
    fn new_grammars_capture_their_tokens() {
        use crate::fixtures::{GO, JAVASCRIPT, LUA, PHP, PYTHON, TSX, TYPESCRIPT};
        let cases: [Tokens; 7] = [
            (
                Grammar::Go,
                GO,
                &[
                    ("func", 0, "keyword"),
                    ("package", 0, "keyword"),
                    ("\"moved\"", 0, "string"),
                    ("// Package", 0, "comment"),
                    ("Move", 0, "function.method"),
                    ("New", 0, "function"),
                    ("Println", 0, "function.method.call"),
                    ("Point", 0, "type"),
                    ("float64", 0, "type.builtin"),
                    ("X", 1, "property"),
                    ("X", 2, "property"),
                    ("1.5", 0, "number"),
                    ("Limit", 0, "constant"),
                    ("dx", 0, "variable.parameter"),
                    ("shapes", 1, "module"),
                ],
            ),
            (
                Grammar::Python,
                PYTHON,
                &[
                    ("class", 0, "keyword"),
                    ("def", 0, "keyword"),
                    ("\"log\"", 0, "string"),
                    ("# Shapes", 0, "comment"),
                    ("__init__", 0, "function"),
                    ("area", 0, "function"),
                    ("sqrt", 0, "function.method.call"),
                    ("open", 0, "function.builtin"),
                    ("Point", 0, "type"),
                    ("int", 0, "type"),
                    ("x", 1, "property"),
                    ("1.5", 0, "number"),
                    ("LIMIT", 0, "constant"),
                    ("self", 0, "variable.builtin"),
                    ("dx", 0, "variable.parameter"),
                ],
            ),
            (
                Grammar::Lua,
                LUA,
                &[
                    ("local", 0, "keyword"),
                    ("then", 0, "keyword"),
                    ("end", 0, "keyword"),
                    ("\"area\"", 0, "string"),
                    ("-- Shapes", 0, "comment"),
                    ("area", 0, "function"),
                    ("scale", 0, "function.method"),
                    ("double", 0, "function"),
                    ("print", 0, "function.builtin"),
                    ("area", 2, "function.call"),
                    ("size", 0, "property"),
                    ("x", 1, "property"),
                    ("2.5", 0, "number"),
                    ("w", 0, "variable.parameter"),
                    ("self", 0, "variable.builtin"),
                ],
            ),
            (
                Grammar::Php,
                PHP,
                &[
                    ("<?php", 0, "tag"),
                    ("function", 0, "keyword"),
                    ("\"made\"", 0, "string"),
                    ("// Shapes", 0, "comment"),
                    ("area", 0, "function.method"),
                    ("make", 0, "function"),
                    ("Shape", 0, "type"),
                    ("Point", 0, "type"),
                    ("int", 0, "type.builtin"),
                    ("x", 0, "property"),
                    ("1.5", 0, "number"),
                    ("LIMIT", 0, "constant"),
                    ("x", 1, "variable.parameter"),
                    ("App", 0, "module"),
                ],
            ),
            (
                Grammar::Javascript,
                JAVASCRIPT,
                &[
                    ("class", 0, "keyword"),
                    ("const", 0, "keyword"),
                    ("\"./math\"", 0, "string"),
                    ("// Shapes", 0, "comment"),
                    ("area", 0, "function"),
                    ("move", 0, "function.method"),
                    ("sqrt", 1, "function.call"),
                    ("View", 0, "function"),
                    ("Point", 0, "type"),
                    ("size", 0, "property"),
                    ("2.5", 0, "number"),
                    ("LIMIT", 0, "constant"),
                    ("dx", 0, "variable.parameter"),
                    ("div", 0, "tag"),
                    ("className", 0, "attribute"),
                ],
            ),
            (
                Grammar::Typescript,
                TYPESCRIPT,
                &[
                    ("interface", 0, "keyword"),
                    ("class", 0, "keyword"),
                    ("\"./math\"", 0, "string"),
                    ("// Shapes", 0, "comment"),
                    ("make", 0, "function"),
                    ("area", 0, "function.method"),
                    ("area", 1, "function.method"),
                    ("double", 0, "function"),
                    ("Shape", 0, "type"),
                    ("Point", 0, "type"),
                    ("Size", 0, "type"),
                    ("Color", 0, "type"),
                    ("number", 0, "type.builtin"),
                    ("width", 0, "property"),
                    ("2.5", 0, "number"),
                    ("LIMIT", 0, "constant"),
                    ("Red", 0, "constant"),
                    ("size", 0, "variable.parameter"),
                ],
            ),
            (
                Grammar::Tsx,
                TSX,
                &[
                    ("interface", 0, "keyword"),
                    ("\"view\"", 0, "string"),
                    ("// A view", 0, "comment"),
                    ("label", 0, "function"),
                    ("View", 0, "function"),
                    ("trim", 0, "function.method.call"),
                    ("Props", 0, "type"),
                    ("string", 0, "type.builtin"),
                    ("title", 1, "property"),
                    ("props", 0, "variable.parameter"),
                    ("div", 0, "tag"),
                    ("className", 0, "attribute"),
                ],
            ),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .flat_map(|&(grammar, source, expected)| {
                expected.iter().filter_map(move |&(needle, nth, name)| {
                    let found = on(grammar, source, needle, nth);
                    (found != name).then(|| format!("{grammar}: {needle} #{nth} is {found:?}"))
                })
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn calls_are_apart_from_definitions() {
        let cases: [Tokens; 10] = [
            (
                Grammar::Rust,
                "fn f() {}\nimpl S { fn m(&self) {} }\nfn g(s: S) { f(); a::f(); s.m(); f::<u8>(); s.m::<u8>(); }\n",
                &[
                    ("f", 0, "function"),
                    ("m", 0, "function"),
                    ("f", 1, "function.call"),
                    ("f", 2, "function.call"),
                    ("m", 1, "function.method.call"),
                    ("f", 3, "function.call"),
                    ("m", 2, "function.method.call"),
                ],
            ),
            (
                Grammar::Go,
                "package p\nfunc f() {}\nfunc (s S) m() {}\nfunc g(s S) { f(); s.m(); len(s) }\n",
                &[
                    ("f", 0, "function"),
                    ("m", 0, "function.method"),
                    ("f", 1, "function.call"),
                    ("m", 1, "function.method.call"),
                    ("len", 0, "function.builtin"),
                ],
            ),
            (
                Grammar::Python,
                "def f():\n    pass\nf()\ns.m()\nprint(s)\n",
                &[
                    ("f", 0, "function"),
                    ("f", 1, "function.call"),
                    ("m", 0, "function.method.call"),
                    ("print", 0, "function.builtin"),
                ],
            ),
            (
                Grammar::Lua,
                "function f() end\nfunction M:m() end\nf()\nM.f()\nM:m()\nprint(f)\n",
                &[
                    ("f", 0, "function"),
                    ("m", 0, "function.method"),
                    ("f", 1, "function.call"),
                    ("f", 2, "function.call"),
                    ("m", 1, "function.method.call"),
                    ("print", 0, "function.builtin"),
                ],
            ),
            (
                Grammar::Php,
                "<?php\nfunction f() {}\nclass S { function m() {} }\nf(); \\a\\f(); $s->m(); $s?->m(); S::m();\n",
                &[
                    ("f", 0, "function"),
                    ("m", 0, "function.method"),
                    ("f", 1, "function.call"),
                    ("f", 2, "function.call"),
                    ("m", 1, "function.method.call"),
                    ("m", 2, "function.method.call"),
                    ("m", 3, "function.method.call"),
                ],
            ),
            (
                Grammar::Javascript,
                "function f() {}\nclass S { m() {} }\nf(); s.m(); new Foo(); Bar(); require(\"x\");\n",
                &[
                    ("f", 0, "function"),
                    ("m", 0, "function.method"),
                    ("f", 1, "function.call"),
                    ("m", 1, "function.method.call"),
                    ("Foo", 0, "constructor"),
                    ("Bar", 0, "constructor"),
                    ("require", 0, "function.builtin"),
                ],
            ),
            (
                Grammar::Typescript,
                "function f(): void {}\nclass S { m(): void {} }\nf(); s.m();\n",
                &[
                    ("f", 0, "function"),
                    ("m", 0, "function.method"),
                    ("f", 1, "function.call"),
                    ("m", 1, "function.method.call"),
                ],
            ),
            (
                Grammar::Tsx,
                "function f(): void {}\nconst v = <p>{f()}{s.m()}</p>;\n",
                &[
                    ("f", 0, "function"),
                    ("f", 1, "function.call"),
                    ("m", 0, "function.method.call"),
                ],
            ),
            (
                Grammar::Css,
                "a { color: rgb(0, 0, 0); }\n",
                &[("rgb", 0, "function.call")],
            ),
            (
                Grammar::Scss,
                "@mixin m() {}\n@function f($n) { @return $n; }\na { @include m; width: f(1px); }\n",
                &[
                    ("m", 0, "function"),
                    ("f", 0, "function"),
                    ("m", 1, "function.call"),
                    ("f", 1, "function.call"),
                ],
            ),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .flat_map(|&(grammar, source, expected)| {
                expected.iter().filter_map(move |&(needle, nth, name)| {
                    let found = on(grammar, source, needle, nth);
                    (found != name).then(|| format!("{grammar}: {needle} #{nth} is {found:?}"))
                })
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn injected_code_takes_the_colors_of_its_language() {
        use crate::fixtures::{HTML, PHP_PAGE};
        let cases: [Tokens; 2] = [
            (
                Grammar::Php,
                PHP_PAGE,
                &[
                    ("function", 0, "keyword"),
                    ("title", 0, "function"),
                    ("<?php", 0, "tag"),
                    ("h1", 0, "tag"),
                    ("class", 0, "attribute"),
                    ("function", 1, "keyword"),
                    ("greet", 0, "function"),
                    ("\"hello \"", 0, "string"),
                    ("who", 0, "variable.parameter"),
                ],
            ),
            (
                Grammar::Html,
                HTML,
                &[
                    ("DOCTYPE", 0, "constant"),
                    ("&amp;", 0, "escape"),
                    ("<!-- The list -->", 0, "comment"),
                    ("div", 0, "tag"),
                    ("card", 0, "property"),
                    ("color", 0, "property"),
                    ("\"limit\"", 0, "string.special.key"),
                    ("padding", 0, "property"),
                    ("function", 0, "keyword"),
                    ("area", 0, "function"),
                    ("\"size\"", 0, "string"),
                ],
            ),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .flat_map(|&(grammar, source, expected)| {
                expected.iter().filter_map(move |&(needle, nth, name)| {
                    let found = on(grammar, source, needle, nth);
                    (found != name).then(|| format!("{grammar}: {needle} #{nth} is {found:?}"))
                })
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
        let text = Rope::from_str(HTML);
        let at = crate::fixtures::find(HTML, "{{ plain }}", 0);
        let plain = highlights(&syntax(Grammar::Html, &text), &text, at..at + 11);
        assert_eq!(plain, []);
    }

    #[test]
    fn vue_blocks_take_the_colors_of_their_languages() {
        use crate::fixtures::{VUE_OPTIONS, VUE_SETUP};
        let cases: [Tokens; 2] = [
            (
                Grammar::Vue,
                VUE_OPTIONS,
                &[
                    ("template", 0, "tag"),
                    ("cart-line", 0, "tag"),
                    ("class", 0, "attribute"),
                    ("\"cart\"", 0, "string"),
                    ("<!-- Lines -->", 0, "comment"),
                    ("v-for", 0, "attribute"),
                    ("item", 0, "variable"),
                    ("in", 0, "keyword"),
                    ("@", 0, "punctuation.special"),
                    ("remove", 0, "attribute"),
                    ("drop", 0, "function.call"),
                    ("{{", 0, "punctuation.special"),
                    ("toFixed", 0, "function.method.call"),
                    ("prevent", 0, "attribute"),
                    ("#", 0, "punctuation.special"),
                    ("import", 0, "keyword"),
                    ("'Cart'", 0, "string"),
                    ("total", 2, "function.method"),
                    ("padding", 0, "property"),
                ],
            ),
            (
                Grammar::Vue,
                VUE_SETUP,
                &[
                    ("interface", 0, "keyword"),
                    ("string", 0, "type.builtin"),
                    ("defineProps", 0, "function.call"),
                    ("bump", 0, "function"),
                    ("number", 1, "type.builtin"),
                    ("label", 1, "property"),
                    ("doubled", 1, "variable"),
                    ("color", 0, "property"),
                ],
            ),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .flat_map(|&(grammar, source, expected)| {
                expected.iter().filter_map(move |&(needle, nth, name)| {
                    let found = on(grammar, source, needle, nth);
                    (found != name).then(|| format!("{grammar}: {needle} #{nth} is {found:?}"))
                })
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn markdown_takes_markup_colors_and_fences_their_languages() {
        use crate::fixtures::{MARKDOWN, find};
        use crate::inject::LanguageNames;
        let names = LanguageNames::new([
            ("ts".to_owned(), Grammar::Typescript),
            ("py".to_owned(), Grammar::Python),
        ]);
        let text = Rope::from_str(MARKDOWN);
        let mut syntax = Syntax::new(Grammar::Markdown);
        let Some(tree) = crate::parse::parse_with(Grammar::Markdown, &text, None, &names) else {
            panic!("no tree");
        };
        assert!(!tree.has_error());
        syntax.set_tree(tree);
        let spans = highlights(&syntax, &text, 0..MARKDOWN.len());
        let on = |needle: &str, nth: usize| {
            let at = find(MARKDOWN, needle, nth);
            spans
                .iter()
                .find(|span| span.bytes.start <= at && at + needle.len() <= span.bytes.end)
                .map_or("", |span| span.highlight.name())
        };
        let expected: &[(&str, usize, &str)] = &[
            ("# Glyph ", 0, "markup.heading.1"),
            ("editor", 0, "markup.italic"),
            ("## Install", 0, "markup.heading.2"),
            ("Code", 0, "markup.heading.3"),
            ("Setext heading", 0, "markup.heading.2"),
            ("--------------", 0, "markup.heading.2"),
            ("fast", 0, "markup.strong"),
            ("code spans", 0, "markup.raw"),
            ("old", 0, "markup.strikethrough"),
            ("link", 0, "markup.link.text"),
            ("https://example.com", 0, "markup.link.url"),
            ("\"Home\"", 0, "string"),
            ("the guide", 0, "markup.link.text"),
            ("guide", 1, "markup.link.label"),
            ("https://example.org", 0, "markup.link.url"),
            ("\\*", 0, "escape"),
            ("&amp;", 0, "escape"),
            ("1.", 0, "markup.list"),
            ("-", 0, "markup.list"),
            ("[ ]", 0, "markup.list.unchecked"),
            ("[x]", 0, "markup.list.checked"),
            ("text", 1, "markup.italic"),
            ("spans two lines", 0, "markup.quote"),
            ("```", 0, "punctuation.delimiter"),
            ("rust", 0, "label"),
            ("fn", 0, "keyword"),
            ("main", 0, "function"),
            ("\"hi\"", 0, "string"),
            ("const", 0, "keyword"),
            ("number", 0, "type.builtin"),
            ("def", 0, "keyword"),
            ("greet", 0, "function"),
            ("let", 0, "keyword"),
            ("true", 0, "constant.builtin"),
            ("1", 1, "number"),
            ("plain fence", 0, "markup.raw.block"),
            ("indented code", 0, "markup.raw.block"),
            ("Key", 0, "markup.heading"),
            ("one", 0, "markup.italic"),
            ("kbd", 0, "tag"),
            ("<!-- A comment -->", 0, "comment"),
            ("div", 0, "tag"),
            ("logo", 0, "markup.link.text"),
            ("logo.png", 0, "markup.link.url"),
            ("***", 0, "punctuation.special"),
            ("https://example.com/guide", 0, "markup.link.url"),
            ("title", 0, "property"),
        ];
        let wrong: Vec<String> = expected
            .iter()
            .filter_map(|&(needle, nth, name)| {
                let found = on(needle, nth);
                (found != name).then(|| format!("{needle} #{nth} is {found:?}"))
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert_eq!(on("plain", 0), "markup.raw.block");
    }

    #[test]
    fn sql_captures_its_tokens_in_three_dialects() {
        use crate::fixtures::{SQL_MYSQL, SQL_POSTGRES, SQL_SQLITE};
        const GAPS: &str = include_str!("../tests/fixtures/sql/gaps.sql");
        let cases: [Tokens; 4] = [
            (
                Grammar::Sql,
                SQL_POSTGRES,
                &[
                    ("-- Shapes schema", 0, "comment"),
                    ("/* Scales an area */", 0, "comment"),
                    ("CREATE", 0, "keyword"),
                    ("PRIMARY", 0, "keyword"),
                    ("shapes", 0, "type"),
                    ("id", 0, "property"),
                    ("bigint", 0, "type.builtin"),
                    ("varchar", 0, "type.builtin"),
                    ("40", 0, "number"),
                    ("NULL", 0, "constant.builtin"),
                    ("'square'", 0, "string"),
                    ("1.5", 0, "number"),
                    ("scale", 0, "function"),
                    ("factor", 0, "variable.parameter"),
                    ("integer", 0, "type.builtin"),
                    ("$$", 0, "string.special"),
                    ("BEGIN", 0, "keyword"),
                    ("plpgsql", 0, ""),
                    ("touch", 0, "function.call"),
                    ("$tag$it's$tag$", 0, "string"),
                    ("'it''s'", 0, "string"),
                    ("true", 0, "constant.builtin"),
                    ("CASE", 0, "keyword"),
                    ("count", 0, "function.call"),
                    ("$1", 0, "variable.parameter"),
                    ("now", 0, "function.call"),
                    ("scale", 1, "function.call"),
                    ("=", 0, "operator"),
                ],
            ),
            (
                Grammar::Sql,
                SQL_MYSQL,
                &[
                    ("`orders`", 0, "type"),
                    ("`id`", 0, "property"),
                    ("unsigned", 0, "type.builtin"),
                    ("AUTO_INCREMENT", 0, "keyword"),
                    ("ENGINE", 0, "keyword"),
                    ("sum", 0, "function.call"),
                    ("?", 0, "variable.parameter"),
                    ("\"%rush%\"", 0, "string"),
                    ("OFFSET", 0, "keyword"),
                ],
            ),
            (
                Grammar::Sql,
                SQL_SQLITE,
                &[
                    ("INTEGER", 0, "type.builtin"),
                    ("TEXT", 0, "type.builtin"),
                    ("BOOLEAN", 0, "type.builtin"),
                    ("FALSE", 0, "constant.builtin"),
                    ("open_notes", 0, "type"),
                    ("BEGIN", 0, "keyword"),
                    ("'%todo%'", 0, "string"),
                ],
            ),
            (
                Grammar::Sql,
                GAPS,
                &[
                    ("CREATE", 0, "keyword"),
                    ("DELETE", 0, "keyword"),
                    ("`total`", 0, "property"),
                    ("'still'", 0, "string"),
                    ("notes", 0, "type"),
                    ("TRIGGER", 0, "keyword"),
                    ("TRUE", 0, "constant.builtin"),
                ],
            ),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .flat_map(|&(grammar, source, expected)| {
                expected.iter().filter_map(move |&(needle, nth, name)| {
                    let found = on(grammar, source, needle, nth);
                    (found != name).then(|| format!("{grammar}: {needle} #{nth} is {found:?}"))
                })
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn pascal_captures_its_tokens() {
        use crate::fixtures::{PASCAL, PASCAL_DELPHI};
        const GAPS: &str = include_str!("../tests/fixtures/pascal/gaps.pas");
        let cases: [Tokens; 4] = [
            (
                Grammar::Pascal,
                PASCAL,
                &[
                    ("{ Shapes unit }", 0, "comment"),
                    ("(* Shape methods *)", 0, "comment"),
                    ("// sum the areas", 0, "comment"),
                    ("unit", 1, "keyword"),
                    ("Shapes", 1, "module"),
                    ("{$mode objfpc}", 0, "keyword.directive"),
                    ("SysUtils", 0, "module"),
                    ("MaxSides", 0, "constant"),
                    ("12", 0, "number"),
                    ("$FF", 0, "number"),
                    ("'it''s '", 0, "string"),
                    ("#13#10", 0, "string"),
                    ("TColor", 0, "type"),
                    ("clRed", 0, "constant"),
                    ("record", 0, "keyword"),
                    ("X", 0, "property"),
                    ("Integer", 0, "type"),
                    ("Area", 0, "function"),
                    ("TInterfacedObject", 0, "type"),
                    ("private", 0, "keyword"),
                    ("string", 0, "type.builtin"),
                    ("SetName", 0, "function"),
                    ("AValue", 0, "variable.parameter"),
                    ("virtual", 0, "keyword"),
                    ("Name", 0, "property"),
                    ("FName", 1, "function.method.call"),
                    ("T", 0, "type.parameter"),
                    ("specialize", 0, "keyword"),
                    ("TShape", 3, "type"),
                    ("Create", 1, "function.method"),
                    ("inherited", 0, "keyword"),
                    ("Create", 2, "function.method.call"),
                    (":=", 0, "operator"),
                    ("<=", 0, "operator"),
                    ("''", 0, "string"),
                    ("raise", 0, "keyword"),
                    ("Exception", 1, "type"),
                    ("Create", 3, "function.method.call"),
                    ("Result", 0, "variable.builtin"),
                    ("1.5", 0, "number"),
                    ("Scaled", 1, "function.call"),
                    ("Exit", 0, "keyword"),
                    ("Inc", 0, "function.call"),
                    ("..", 0, "operator"),
                    ("until", 0, "keyword"),
                    ("on", 0, "keyword"),
                    ("E", 0, "variable.parameter"),
                    ("WriteLn", 0, "function.call"),
                ],
            ),
            (
                Grammar::Pascal,
                PASCAL_DELPHI,
                &[
                    ("program", 0, "keyword"),
                    ("{$APPTYPE CONSOLE}", 0, "keyword.directive"),
                    ("TNumbers", 0, "type"),
                    ("strict", 0, "keyword"),
                    ("TArray", 0, "type"),
                    ("Volatile", 0, "attribute"),
                    ("reference", 0, "keyword"),
                    ("First", 1, "function.method"),
                    ("procedure", 1, "keyword"),
                    ("TNumbers", 3, "type"),
                    ("Integer", 2, "type"),
                    ("Free", 0, "function.method.call"),
                ],
            ),
            (
                Grammar::Pascal,
                GAPS,
                &[
                    ("unit", 0, "keyword"),
                    ("'x'", 0, "string"),
                    ("WriteLn", 0, "function.call"),
                    ("{$IFDEF FPC}", 0, "keyword.directive"),
                ],
            ),
            (
                Grammar::Pascal,
                "procedure P;\nBEGIN\n  IF X THEN Begin End;\nasm\n  mov eax, 1\nend;\nEnd;\n",
                &[
                    ("BEGIN", 0, "keyword"),
                    ("IF", 0, "keyword"),
                    ("Begin", 0, "keyword"),
                    ("End", 1, "keyword"),
                    ("asm", 0, "keyword"),
                    ("mov", 0, ""),
                    ("eax", 0, ""),
                ],
            ),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .flat_map(|&(grammar, source, expected)| {
                expected.iter().filter_map(move |&(needle, nth, name)| {
                    let found = on(grammar, source, needle, nth);
                    (found != name).then(|| format!("{grammar}: {needle} #{nth} is {found:?}"))
                })
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn style_sheets_capture_their_tokens() {
        use crate::fixtures::{CSS, SCSS};
        let cases: [Tokens; 2] = [
            (
                Grammar::Css,
                CSS,
                &[
                    ("/* Cards */", 0, "comment"),
                    ("@import", 0, "keyword"),
                    ("--gap", 0, "variable"),
                    ("card", 0, "property"),
                    ("a", 0, "tag"),
                    ("hover", 0, "attribute"),
                    ("main", 0, "property"),
                    ("ff0000", 0, "string.special"),
                    ("!important", 0, "keyword"),
                    ("calc", 0, "function.call"),
                    ("spin", 0, "constant"),
                    ("from", 0, "keyword"),
                ],
            ),
            (
                Grammar::Scss,
                SCSS,
                &[
                    ("// Theme", 0, "comment"),
                    ("@use", 0, "keyword"),
                    ("@mixin", 0, "keyword"),
                    ("card", 0, "function"),
                    ("$pad", 0, "variable.parameter"),
                    ("double", 0, "function"),
                    ("double", 1, "function.call"),
                    ("@return", 0, "keyword"),
                    ("@include", 0, "keyword"),
                    ("card", 1, "function.call"),
                    ("list", 0, "property"),
                    ("&", 0, "tag"),
                    ("#{", 0, "punctuation.bracket"),
                ],
            ),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .flat_map(|&(grammar, source, expected)| {
                expected.iter().filter_map(move |&(needle, nth, name)| {
                    let found = on(grammar, source, needle, nth);
                    (found != name).then(|| format!("{grammar}: {needle} #{nth} is {found:?}"))
                })
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
