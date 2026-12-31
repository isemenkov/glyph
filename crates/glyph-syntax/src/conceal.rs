use std::collections::HashSet;
use std::ops::Range;

use glyph_core::Rope;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, QueryCursor};

use crate::grammar::QueryKind;
use crate::parse::Syntax;

/// Bytes of one line that a rendered view draws otherwise than as
/// written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conceal {
    pub bytes: Range<usize>,
    pub kind: ConcealKind,
    /// The definition the bytes count for; without it they are text.
    pub reference: Option<Reference>,
}

/// What `Conceal::bytes` hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConcealKind {
    /// A delimiter, which shows nothing.
    Mark,
    /// The `-`, `*` or `+` of a list item.
    Bullet,
    /// The `[ ]` of a task, with the bullet before it.
    Unchecked,
    /// The `[x]` of a task, with the bullet before it.
    Checked,
    /// One `>` of a quote.
    Quote,
    /// A thematic break.
    Rule,
    /// The line under a heading.
    Underline,
    /// From the bracket that closes a link's text to its end, or to its
    /// title when `titled`.
    Target { titled: bool },
    /// What closes a link after its title.
    TargetEnd,
}

/// A link that names its target by a label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// As [`normalized_label`] gives it.
    pub label: Box<str>,
    /// Whether the label is written after the text rather than being it.
    pub named: bool,
}

/// The conceals of a byte range.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conceals {
    /// Sorted, not overlapping, each on one line.
    pub items: Vec<Conceal>,
    /// The bytes of each table reaching into the range, whole.
    pub tables: Vec<Range<usize>>,
}

/// How a column of a table is aligned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CellAlign {
    #[default]
    Left,
    Right,
    Center,
}

/// A table's rows in order, the delimiter row under the head included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub rows: Vec<TableRow>,
    /// Of each column of the delimiter row.
    pub columns: Vec<CellAlign>,
}

/// One row of a table, on one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRow {
    /// Its bytes without the blanks around it.
    pub bytes: Range<usize>,
    /// The bytes of each cell without the blanks around it.
    pub cells: Vec<Range<usize>>,
    /// Whether it is the one under the head.
    pub delimiter: bool,
}

/// What of `bytes` a rendered view of the syntax's text draws otherwise,
/// from its tree and its layers. Bytes that do not hold the marks they
/// were parsed as, as after an edit the tree does not know of, are left
/// out, and so are elements with nothing left to show. The conceals of a
/// line do not depend on `bytes` when they cover it. Empty without a
/// tree or for a grammar that has none.
#[must_use]
pub fn conceals(syntax: &Syntax, text: &Rope, bytes: Range<usize>) -> Conceals {
    let mut found = Conceals::default();
    let Some(tree) = syntax.tree() else {
        return found;
    };
    let bytes = bytes.start.min(text.len_bytes())..bytes.end.min(text.len_bytes());
    if bytes.is_empty() {
        return found;
    }
    let mut kept: Vec<Range<usize>> = Vec::new();
    let mut cursor = QueryCursor::new();
    for layer in tree.over(&bytes) {
        let Ok(query) = layer.grammar.query(QueryKind::Conceal) else {
            continue;
        };
        if query.pattern_count() == 0 {
            continue;
        }
        let clips = layer.clips(&bytes);
        let (Some(first), Some(last)) = (clips.first(), clips.last()) else {
            continue;
        };
        cursor.set_byte_range(first.start..last.end.max(first.start));
        let source = |node: Node<'_>| {
            text.get_byte_slice(node.byte_range())
                .into_iter()
                .flat_map(|slice| slice.chunks())
                .map(str::as_bytes)
        };
        let names = query.capture_names();
        let mut matches = cursor.matches(query, layer.root, source);
        while let Some(found_match) = matches.next() {
            for capture in found_match.captures() {
                match names[capture.index as usize] {
                    "keep" => kept.push(capture.node.byte_range()),
                    "table" => found.tables.push(capture.node.byte_range()),
                    name => read(name, capture.node, text, &mut found.items),
                }
            }
        }
    }
    found.items.retain(|item| {
        bytes.start <= item.bytes.start
            && item.bytes.end <= bytes.end
            && !kept
                .iter()
                .any(|kept| kept.start <= item.bytes.start && item.bytes.end <= kept.end)
    });
    (found.items).sort_by_key(|item| (item.bytes.start, std::cmp::Reverse(item.bytes.end)));
    let mut end = 0;
    found.items.retain(|item| {
        let apart = item.bytes.start >= end;
        if apart {
            end = item.bytes.end;
        }
        apart
    });
    join_tasks(&mut found.items, text);
    found
}

/// Reads the marks of a captured node into `out`.
fn read(name: &str, node: Node<'_>, text: &Rope, out: &mut Vec<Conceal>) {
    let bytes = node.byte_range();
    let Some(source) = source(text, &bytes) else {
        return;
    };
    let mut put = |range: Range<usize>, kind: ConcealKind| {
        out.push(Conceal {
            bytes: bytes.start + range.start..bytes.start + range.end,
            kind,
            reference: None,
        });
    };
    let all = |chars: &[char]| {
        let trimmed = source.trim();
        !trimmed.is_empty() && trimmed.chars().all(|c| chars.contains(&c))
    };
    let start = source.len() - source.trim_start().len();
    let trimmed = start..start + source.trim().len();
    match name {
        "heading" => {
            if let Some((open, close)) = heading_marks(&source) {
                put(open, ConcealKind::Mark);
                if !close.is_empty() {
                    put(close, ConcealKind::Mark);
                }
            }
        }
        "underline" if all(&['=']) || all(&['-']) => put(trimmed, ConcealKind::Underline),
        "bullet" if all(&['-', '*', '+']) && trimmed.len() == 1 => {
            put(trimmed, ConcealKind::Bullet);
        }
        "unchecked" if source.starts_with('[') && source.ends_with(']') && source.len() == 3 => {
            put(0..3, ConcealKind::Unchecked);
        }
        "checked" if matches!(&*source, "[x]" | "[X]") => put(0..3, ConcealKind::Checked),
        "quote" => {
            for (at, _) in source.match_indices('>') {
                put(at..at + 1, ConcealKind::Quote);
            }
        }
        "rule" if all(&['-', '*', '_', ' ', '\t']) && !source.trim().contains('\n') => {
            put(trimmed, ConcealKind::Rule);
        }
        "fence" if (all(&['`']) || all(&['~'])) && trimmed.len() >= 3 => {
            let blanks = blanks_after(text, bytes.end);
            put(trimmed.start..source.len() + blanks, ConcealKind::Mark);
        }
        "mark" if all(&['*', '_', '~', '`']) => put(trimmed, ConcealKind::Mark),
        "autolink" if source.len() > 2 && source.starts_with('<') && source.ends_with('>') => {
            put(0..1, ConcealKind::Mark);
            put(source.len() - 1..source.len(), ConcealKind::Mark);
        }
        "escape" => {
            let mut chars = source.chars();
            if chars.next() == Some('\\')
                && chars.next().is_some_and(|c| c.is_ascii_punctuation())
                && chars.next().is_none()
            {
                put(0..1, ConcealKind::Mark);
            }
        }
        "link" => link_marks(node, &source, text, out),
        _ => {}
    }
}

/// The `#`s that open a heading with the blanks after them, and those
/// that may close it with the blanks around them; `None` when it has no
/// text.
fn heading_marks(source: &str) -> Option<(Range<usize>, Range<usize>)> {
    let line = source.trim_end();
    let level = line.bytes().take_while(|&b| b == b'#').count();
    let rest = line.get(level..)?;
    let text = rest.trim_start_matches([' ', '\t']);
    if !(1..=6).contains(&level) || text.len() == rest.len() || line.contains('\n') {
        return None;
    }
    let open = line.len() - text.len();
    let body = text.trim_end_matches('#');
    if body.is_empty() {
        return None;
    }
    let end = if body.len() < text.len() && body.ends_with([' ', '\t']) {
        open + body.trim_end().len()
    } else {
        line.len()
    };
    Some((0..open, end..line.len()))
}

/// The brackets and the target of a link or an image. One without text
/// shows as written, as its target is all it says, and so does one whose
/// target goes over a line end.
fn link_marks(node: Node<'_>, source: &str, text: &Rope, out: &mut Vec<Conceal>) {
    let children = |kinds: &[&str]| {
        (0..node.child_count())
            .filter_map(|at| node.child(at))
            .find(|child| kinds.contains(&child.kind()))
            .map(|child| child.byte_range())
    };
    let bytes = node.byte_range();
    let Some(shown) = children(&["link_text", "image_description"]) else {
        return;
    };
    let (Some(open), Some(close)) = (
        shown.start.checked_sub(bytes.start),
        shown.end.checked_sub(bytes.start),
    ) else {
        return;
    };
    let (Some(before), Some(label), Some(after)) = (
        source.get(..open),
        source.get(open..close),
        source.get(close..),
    ) else {
        return;
    };
    if !matches!(before, "[" | "![") || label.trim().is_empty() || after.contains(['\n', '\r']) {
        return;
    }
    let reference = if after == "]" || after == "][]" {
        Some(Reference {
            label: normalized_label(label),
            named: false,
        })
    } else if let Some(label) = after.strip_prefix("][").and_then(|a| a.strip_suffix(']')) {
        Some(Reference {
            label: normalized_label(label),
            named: true,
        })
    } else if after.starts_with("](") && after.ends_with(')') {
        None
    } else {
        return;
    };
    let title = children(&["link_title"]).filter(|title| {
        reference.is_none()
            && title.start > shown.end
            && title.end < bytes.end
            && text.get_byte_slice(title.clone()).is_some()
    });
    let mut put = |bytes: Range<usize>, kind: ConcealKind| {
        out.push(Conceal {
            bytes,
            kind,
            reference: reference.clone(),
        });
    };
    put(bytes.start..shown.start, ConcealKind::Mark);
    match title {
        Some(title) => {
            put(shown.end..title.start, ConcealKind::Target { titled: true });
            put(title.end..bytes.end, ConcealKind::TargetEnd);
        }
        None => put(shown.end..bytes.end, ConcealKind::Target { titled: false }),
    }
}

/// Puts each bullet right before a task's box into it, blanks included.
fn join_tasks(items: &mut Vec<Conceal>, text: &Rope) {
    let mut at = 1;
    while at < items.len() {
        let (bullet, task) = (&items[at - 1], &items[at]);
        let joined = matches!(task.kind, ConcealKind::Unchecked | ConcealKind::Checked)
            && bullet.kind == ConcealKind::Bullet
            && bullet.bytes.end + blanks_after(text, bullet.bytes.end) == task.bytes.start;
        if joined {
            items[at].bytes.start = items[at - 1].bytes.start;
            items.remove(at - 1);
        } else {
            at += 1;
        }
    }
}

fn source(text: &Rope, bytes: &Range<usize>) -> Option<String> {
    text.get_byte_slice(bytes.clone()).map(String::from)
}

/// The spaces and tabs from the byte `at` on.
fn blanks_after(text: &Rope, at: usize) -> usize {
    text.get_byte_slice(at..text.len_bytes()).map_or(0, |rest| {
        rest.bytes()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count()
    })
}

/// A link label as labels are compared: in lower case, its blanks as one
/// space each.
#[must_use]
pub fn normalized_label(label: &str) -> Box<str> {
    let mut out = String::with_capacity(label.len());
    for word in label.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&word.to_lowercase());
    }
    out.into()
}

/// The labels of the text's link definitions, footnotes left out. Walks
/// the blocks of the whole tree.
#[must_use]
pub fn link_definitions(syntax: &Syntax, text: &Rope) -> HashSet<Box<str>> {
    let mut labels = HashSet::new();
    let Some(tree) = syntax.tree() else {
        return labels;
    };
    let mut cursor = tree.root.walk();
    let mut inside = true;
    loop {
        if inside {
            let node = cursor.node();
            match node.kind() {
                "document" | "section" | "block_quote" | "list" | "list_item" => {
                    if cursor.goto_first_child() {
                        continue;
                    }
                }
                "link_reference_definition" => {
                    let label = (0..node.child_count())
                        .filter_map(|at| node.child(at))
                        .find(|child| child.kind() == "link_label")
                        .and_then(|child| source(text, &child.byte_range()));
                    if let Some(label) = label
                        .as_deref()
                        .and_then(|label| label.strip_prefix('[')?.strip_suffix(']'))
                        .filter(|label| !label.starts_with('^'))
                    {
                        labels.insert(normalized_label(label));
                    }
                }
                _ => {}
            }
        }
        if cursor.goto_next_sibling() {
            inside = true;
        } else if cursor.goto_parent() {
            inside = false;
        } else {
            return labels;
        }
    }
}

/// The table holding the byte `at`; `None` when there is none, its
/// text is no table's any more or the grammar does not know all of it.
#[must_use]
pub fn table_at(syntax: &Syntax, text: &Rope, at: usize) -> Option<Table> {
    let root = syntax.tree()?.root.root_node();
    let mut node = root.descendant_for_byte_range(at, at)?;
    while node.kind() != "pipe_table" {
        node = node.parent()?;
    }
    if node.has_error() {
        return None;
    }
    let mut rows = Vec::new();
    let mut columns = Vec::new();
    for row in (0..node.child_count()).filter_map(|at| node.child(at)) {
        let delimiter = match row.kind() {
            "pipe_table_header" | "pipe_table_row" => false,
            "pipe_table_delimiter_row" => true,
            _ => continue,
        };
        let bytes = trimmed(text, row.byte_range())?;
        let mut cells = Vec::new();
        let mut from = bytes.start;
        for pipe in (0..row.child_count())
            .filter_map(|at| row.child(at))
            .filter(|child| child.kind() == "|")
            .map(|pipe| pipe.byte_range())
        {
            if pipe.start < from || pipe.end > bytes.end {
                return None;
            }
            if pipe.start > bytes.start {
                cells.push(trimmed(text, from..pipe.start)?);
            }
            from = pipe.end;
        }
        if from < bytes.end {
            cells.push(trimmed(text, from..bytes.end)?);
        }
        if delimiter {
            for cell in &cells {
                columns.push(alignment(&source(text, cell)?)?);
            }
        }
        rows.push(TableRow {
            bytes,
            cells,
            delimiter,
        });
    }
    let shaped = rows.len() >= 2 && rows[1].delimiter && !rows[0].delimiter;
    shaped.then_some(Table { rows, columns })
}

fn alignment(cell: &str) -> Option<CellAlign> {
    let dashes = cell.trim_start_matches(':').trim_end_matches(':');
    if dashes.is_empty() || dashes.bytes().any(|b| b != b'-') {
        return None;
    }
    Some(match (cell.starts_with(':'), cell.ends_with(':')) {
        (true, true) => CellAlign::Center,
        (false, true) => CellAlign::Right,
        _ => CellAlign::Left,
    })
}

/// `bytes` without the blanks and line breaks around their text; `None`
/// when a line break is left inside.
fn trimmed(text: &Rope, bytes: Range<usize>) -> Option<Range<usize>> {
    let source = source(text, &bytes)?;
    let start = bytes.start + source.len() - source.trim_start().len();
    let inner = source.trim();
    (!inner.contains(['\n', '\r']))
        .then(|| start.min(bytes.end)..(start + inner.len()).min(bytes.end))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::grammar::Grammar;
    use crate::parse::parse;
    use crate::{fixtures, input_edits};

    fn parsed(text: &str) -> (Syntax, Rope) {
        let rope = Rope::from_str(text);
        let mut syntax = Syntax::new(Grammar::Markdown);
        if let Some(tree) = parse(Grammar::Markdown, &rope, None) {
            syntax.set_tree(tree);
        }
        (syntax, rope)
    }

    fn all(text: &str) -> Conceals {
        let (syntax, rope) = parsed(text);
        conceals(&syntax, &rope, 0..rope.len_bytes())
    }

    /// `text` as rendered with every definition known.
    fn drawn(text: &str) -> String {
        let mut out = String::new();
        let mut at = 0;
        for item in all(text).items {
            out.push_str(&text[at..item.bytes.start]);
            let shown: String = match item.kind {
                ConcealKind::Mark | ConcealKind::TargetEnd => String::new(),
                ConcealKind::Target { titled } => " ".repeat(usize::from(titled)),
                ConcealKind::Bullet => "•".to_owned(),
                ConcealKind::Unchecked => "O".to_owned(),
                ConcealKind::Checked => "X".to_owned(),
                ConcealKind::Quote => "│".to_owned(),
                ConcealKind::Rule => "───".to_owned(),
                ConcealKind::Underline => "─".repeat(item.bytes.len()),
            };
            out.push_str(&shown);
            at = item.bytes.end;
        }
        out + &text[at..]
    }

    #[test]
    fn headings_lose_their_marks() {
        assert_eq!(drawn("## Why it fails\n"), "Why it fails\n");
        assert_eq!(drawn("### Why ##\ntext\n"), "Why\ntext\n");
        assert_eq!(drawn("# C#\n"), "C#\n");
        assert_eq!(drawn("#\ttab\n"), "tab\n");
        assert_eq!(drawn("#\n"), "#\n");
        assert_eq!(drawn("## ##\n"), "## ##\n");
        assert_eq!(drawn("Head\n====\n"), "Head\n────\n");
        assert_eq!(drawn("Head\n--\n"), "Head\n──\n");
        assert_eq!(drawn("#tag and # 1\n"), "#tag and # 1\n");
    }

    #[test]
    fn spans_lose_their_delimiters() {
        assert_eq!(
            drawn("a **b** *c* _d_ __e__ ~~f~~ `g`\n"),
            "a b c d e f g\n"
        );
        assert_eq!(drawn("**a `b` c**\n"), "a b c\n");
        assert_eq!(drawn("***a***\n"), "a\n");
        assert_eq!(drawn("``a ` b``\n"), "a ` b\n");
        assert_eq!(drawn("`**a** [b](c) \\*`\n"), "**a** [b](c) \\*\n");
        assert_eq!(drawn("**open and `open\n"), "**open and `open\n");
        assert_eq!(drawn("2 * 3 * 4, a_b_c\n"), "2 * 3 * 4, a_b_c\n");
        assert_eq!(drawn("**日本** 👩‍👩‍👧 *é*\n"), "日本 👩‍👩‍👧 é\n");
        assert_eq!(drawn("**over\ntwo** lines\n"), "over\ntwo lines\n");
    }

    #[test]
    fn links_show_their_text() {
        assert_eq!(drawn("see [the docs](https://a.b).\n"), "see the docs.\n");
        assert_eq!(drawn("![alt](a.png) [`x`](y)\n"), "alt x\n");
        assert_eq!(drawn("[a](b \"The title\")\n"), "a \"The title\"\n");
        assert_eq!(drawn("[a][b] [c][] [d]\n"), "a c d\n");
        assert_eq!(
            drawn("<https://a.b> and <me@a.b>\n"),
            "https://a.b and me@a.b\n"
        );
        assert_eq!(
            drawn("[](https://a.b) ![](c.png)\n"),
            "[](https://a.b) ![](c.png)\n"
        );
        assert_eq!(drawn("[two\nlines](b)\n"), "two\nlines\n");
        assert_eq!(drawn("[a](b\n\"title\")\n"), "[a](b\n\"title\")\n");
        assert_eq!(drawn("https://a.b/c_d_e\n"), "https://a.b/c_d_e\n");
        let labels: Vec<(String, bool)> = all("[a][B  c] [D][]\n")
            .items
            .iter()
            .filter(|item| item.kind == ConcealKind::Mark)
            .filter_map(|item| item.reference.as_ref())
            .map(|reference| (reference.label.to_string(), reference.named))
            .collect();
        assert_eq!(labels, [("b c".to_owned(), true), ("d".to_owned(), false)]);
    }

    #[test]
    fn lists_quotes_and_rules() {
        assert_eq!(drawn("- a\n* b\n+ c\n1. d\n"), "• a\n• b\n• c\n1. d\n");
        assert_eq!(drawn("- [ ] a\n- [x] b\n  - [X] c\n"), "O a\nX b\n  X c\n");
        assert_eq!(drawn("1. [x] a\n"), "1. X a\n");
        assert_eq!(drawn("> a\n> b\n>> c\n"), "│ a\n│ b\n││ c\n");
        assert_eq!(drawn("> - a\n>   b\n"), "│ • a\n│   b\n");
        assert_eq!(drawn("a\n\n---\n\n* * *\n"), "a\n\n───\n\n───\n");
        assert_eq!(drawn("a > b\n"), "a > b\n");
    }

    #[test]
    fn fences_show_their_language_and_code_as_written() {
        assert_eq!(
            drawn("```rust\nlet **a** = `b`;\n```\nend\n"),
            "rust\nlet **a** = `b`;\n\nend\n"
        );
        assert_eq!(drawn("~~~ sh -x\n# a\n~~~\n"), "sh -x\n# a\n\n");
        assert_eq!(drawn("```\n- a\n> b\n"), "\n- a\n> b\n");
        assert_eq!(drawn("> ```\n> *a*\n> ```\n"), "│ \n│ *a*\n│ \n");
        assert_eq!(drawn("    **a**\n"), "    **a**\n");
    }

    #[test]
    fn escapes_lose_the_backslash_and_the_rest_stays() {
        assert_eq!(drawn("\\*a\\* \\\\ \\q\n"), "*a* \\ \\q\n");
        for text in [
            "<!-- **a** `b` -->\n",
            "<div>\n**a**\n</div>\n",
            "a <!-- **b** --> &amp; <b title=\"*\">c</b>\n",
            "$a\\_b$\n",
            "---\na: \"**b**\"\n---\n",
            "+++\na = \"[b](c)\"\n+++\n",
            "[a]: https://b.c \"T\"\n",
        ] {
            assert_eq!(drawn(text), text);
        }
        assert_eq!(drawn("<b>*c*</b>\n"), "<b>c</b>\n");
    }

    #[test]
    fn line_breaks_of_windows_stay() {
        assert_eq!(
            drawn("# A\r\n- [x] **b**\r\n> c\r\n\r\n---\r\n```sh\r\nd\r\n```\r\n"),
            "A\r\nX b\r\n│ c\r\n\r\n───\r\nsh\r\nd\r\n\r\n"
        );
        assert_eq!(drawn("A\r\n===\r\n"), "A\r\n───\r\n");
    }

    #[test]
    fn a_range_gives_what_the_whole_text_gives_there() {
        let (syntax, text) = parsed(fixtures::MARKDOWN);
        let whole = conceals(&syntax, &text, 0..text.len_bytes());
        assert!(whole.items.len() > 20);
        let mut lines = Vec::new();
        for line in 0..text.len_lines() {
            let bytes = text.line_to_byte(line)..text.line_to_byte(line + 1);
            lines.extend(conceals(&syntax, &text, bytes).items);
        }
        assert_eq!(lines, whole.items);
    }

    #[test]
    fn definitions_are_found_in_blocks() {
        let (syntax, text) = parsed(
            "# A\n\n[One  Two]: b\n\n> [three]: c\n\n- a\n\n  [four]: d\n\n[^n]: e\n\n`[no]: x`\n",
        );
        let mut labels: Vec<Box<str>> = link_definitions(&syntax, &text).into_iter().collect();
        labels.sort();
        let labels: Vec<&str> = labels.iter().map(|label| &**label).collect();
        assert_eq!(labels, ["four", "one two", "three"]);
        assert!(link_definitions(&Syntax::new(Grammar::Markdown), &text).is_empty());
    }

    #[test]
    fn a_table_gives_its_rows_and_columns() {
        let source = "a\n\n| K | `W` |\n|:-:|--:|\n| one |\n x | y\n\nb\n";
        let (syntax, text) = parsed(source);
        let tables = conceals(&syntax, &text, 0..source.len()).tables;
        assert_eq!(tables.len(), 1);
        let table = table_at(&syntax, &text, tables[0].start).unwrap_or_else(|| panic!("a table"));
        let cells: Vec<Vec<&str>> = table
            .rows
            .iter()
            .map(|row| row.cells.iter().map(|cell| &source[cell.clone()]).collect())
            .collect();
        assert_eq!(
            cells,
            [
                vec!["K", "`W`"],
                vec![":-:", "--:"],
                vec!["one"],
                vec!["x", "y"]
            ]
        );
        assert_eq!(&source[table.rows[3].bytes.clone()], "x | y");
        assert_eq!(table.columns, [CellAlign::Center, CellAlign::Right]);
        assert_eq!(
            table
                .rows
                .iter()
                .map(|row| row.delimiter)
                .collect::<Vec<_>>(),
            [false, true, false, false]
        );
        assert_eq!(table_at(&syntax, &text, 0), None);
    }

    #[test]
    fn empty_cells_keep_their_column() {
        let source = "|a|b|c|\n|-|-|-|\n| |x| |\n| 1 |\n| y \\| z | `p` | |\n";
        let (syntax, text) = parsed(source);
        let table = table_at(&syntax, &text, 0).unwrap_or_else(|| panic!("a table"));
        let cells = |row: usize| -> Vec<&str> {
            let cells = table.rows[row].cells.iter();
            cells.map(|cell| &source[cell.clone()]).collect()
        };
        assert_eq!(cells(0), ["a", "b", "c"]);
        assert_eq!(cells(2), ["", "x", ""]);
        assert_eq!(cells(3), ["1"]);
        assert_eq!(cells(4), ["y \\| z", "`p`", ""]);
    }

    #[test]
    fn a_table_with_a_part_the_grammar_does_not_know_is_none() {
        let (syntax, text) = parsed("|a|b|\n|-|-|\n||x|\n");
        assert_eq!(table_at(&syntax, &text, 0), None);
    }

    #[test]
    fn marks_an_edit_wrote_over_are_dropped() {
        let (mut syntax, before) = parsed("a **b** c `d`\n");
        let changes = glyph_core::ChangeSet::from_edits(
            before.len_chars(),
            vec![glyph_core::Edit::replace(2, 4, "xy")],
        )
        .unwrap_or_else(|err| panic!("{err}"));
        let mut after = before.clone();
        changes
            .apply(&mut after)
            .unwrap_or_else(|err| panic!("{err}"));
        syntax.edit(&input_edits(&changes, &before, syntax.tree()));
        for item in conceals(&syntax, &after, 0..after.len_bytes()).items {
            let source = source(&after, &item.bytes).unwrap_or_default();
            assert!(source.chars().all(|c| matches!(c, '*' | '`')), "{source}");
        }
    }

    proptest! {
        #[test]
        fn hidden_bytes_are_marks_and_targets(
            text in "([a-c日]|[ \\n]|[-*_`~#>|\\\\\\[\\]()!<:.=]|\\]\\(|- \\[x\\] |```|\\|---\\|){0,40}"
        ) {
            let found = all(&text);
            let mut end = 0;
            for item in &found.items {
                prop_assert!(end <= item.bytes.start && item.bytes.start < item.bytes.end);
                end = item.bytes.end;
                let source = text.get(item.bytes.clone());
                prop_assert!(source.is_some());
                let source = source.unwrap_or_default();
                prop_assert!(!source.contains('\n'));
                let target = matches!(
                    item.kind,
                    ConcealKind::Target { .. } | ConcealKind::Unchecked | ConcealKind::Checked
                );
                prop_assert!(
                    target || !source.chars().any(char::is_alphanumeric),
                    "{:?} {source}", item.kind
                );
            }
        }
    }
}
