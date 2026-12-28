use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glyph_core::{Assoc, ChangeSet, Rope};

use crate::document::DocumentId;
use crate::editor::Editor;
use crate::line_blocks::{LineBlocks, replaced_lines};
use crate::line_spans::touched_lines;
use crate::request::{LspRequest, Request};
use crate::view::ViewId;

/// How long after the last edit the language server is asked again.
pub(crate) const SEMANTIC_DEBOUNCE: Duration = Duration::from_millis(300);

/// The modifiers whose keys come first, most telling first; others
/// follow in the order the server gave them.
const MODIFIER_ORDER: [&str; 11] = [
    "deprecated",
    "mutable",
    "static",
    "readonly",
    "async",
    "abstract",
    "defaultLibrary",
    "documentation",
    "declaration",
    "definition",
    "modification",
];

/// The `[syntax]` key a token type takes when the theme has no
/// `semantic.*` key for it: only types the grammars cannot tell apart
/// everywhere, so the server's knowledge, not its guess, recolors.
const FALLBACKS: [(&str, &str); 9] = [
    ("parameter", "variable.parameter"),
    ("typeParameter", "type.parameter"),
    ("enumMember", "constant"),
    ("macro", "function.macro"),
    ("lifetime", "label"),
    ("selfKeyword", "variable.builtin"),
    ("selfTypeKeyword", "type.builtin"),
    ("const", "constant"),
    ("namespace", "module"),
];

/// A token type with its modifiers as the theme keys it draws by, the
/// first one the theme has winning: `semantic.<type>.<modifier>` for
/// each modifier, then `semantic.<type>`, then the type's `[syntax]`
/// fallback. Without any, Tree-sitter's color stays.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TokenKind {
    keys: Box<[String]>,
}

impl TokenKind {
    #[must_use]
    pub fn new<'a>(kind: &str, modifiers: impl IntoIterator<Item = &'a str>) -> Self {
        let mut modifiers: Vec<&str> = modifiers.into_iter().collect();
        modifiers.sort_by_key(|modifier| {
            MODIFIER_ORDER
                .iter()
                .position(|known| known == modifier)
                .unwrap_or(MODIFIER_ORDER.len())
        });
        modifiers.dedup();
        let mut keys: Vec<String> = modifiers
            .iter()
            .map(|modifier| format!("semantic.{kind}.{modifier}"))
            .collect();
        keys.push(format!("semantic.{kind}"));
        if let Some((_, key)) = FALLBACKS.iter().find(|(name, _)| *name == kind) {
            keys.push((*key).to_owned());
        }
        Self { keys: keys.into() }
    }

    /// The keys in the order they are looked up, each whole.
    #[must_use]
    pub fn keys(&self) -> &[String] {
        &self.keys
    }
}

/// A token of the language server, in chars of the text asked on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticToken {
    pub start: usize,
    pub end: usize,
    pub kind: Arc<TokenKind>,
}

/// A token as drawn, in bytes of the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticSpan {
    pub bytes: Range<usize>,
    pub kind: Arc<TokenKind>,
}

/// A token in chars from its line's start.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LineToken {
    start: usize,
    end: usize,
    kind: Arc<TokenKind>,
}

/// A document's semantic tokens per line, moved through edits until the
/// server's next answer, and how far asking for them is.
#[derive(Debug, Clone, Default)]
pub(crate) struct SemanticState {
    /// Sorted, none empty, each on one line.
    lines: LineBlocks<Vec<LineToken>>,
    /// The version to ask at once its time comes.
    due: Option<(u64, Instant)>,
    /// The version asked last.
    asked: Option<u64>,
    /// The request waiting for its answer and the changes since it was
    /// made.
    asking: Option<(u64, ChangeSet)>,
}

impl SemanticState {
    /// Replaces the tokens with `tokens` on `rope`: those past its end,
    /// empty ones and ones reaching past their line's end are left out.
    fn set(&mut self, rope: &Rope, mut tokens: Vec<SemanticToken>) {
        let mut rows: Vec<(usize, Vec<LineToken>)> = Vec::new();
        tokens.sort_by_key(|token| token.start);
        let len = rope.len_chars();
        let mut line = 0;
        let mut first = 0;
        let mut content = content_end(rope, 0);
        for token in tokens {
            if token.start >= token.end || token.end > len {
                continue;
            }
            if token.start >= content {
                line = rope.char_to_line(token.start);
                first = rope.line_to_char(line);
                content = content_end(rope, line);
            }
            if token.end > content {
                continue;
            }
            let token = LineToken {
                start: token.start - first,
                end: token.end - first,
                kind: token.kind,
            };
            match rows.last_mut() {
                Some((at, row)) if *at == line => {
                    if row.last().is_none_or(|last| last.end <= token.start) {
                        row.push(token);
                    }
                }
                _ => rows.push((line, vec![token])),
            }
        }
        self.lines = LineBlocks::new(rope.len_lines(), rows);
    }

    /// After `changes` turned `before` into `after`: drops the tokens
    /// the changes delete, moves those on the lines they touch, a token
    /// growing with text typed inside it, and renumbers the lines after
    /// them. Without `before` every token is dropped.
    pub(crate) fn edited(&mut self, changes: &ChangeSet, before: Option<&Rope>, after: &Rope) {
        if let Some((_, since)) = &mut self.asking {
            match since.compose(changes) {
                Ok(composed) => *since = composed,
                Err(_) => self.asking = None,
            }
        }
        if self.lines.is_empty() || changes.is_identity() {
            return;
        }
        let Some(before) = before else {
            self.lines = LineBlocks::default();
            return;
        };
        let touched = touched_lines(changes, before, after);
        let taken = self.lines.replace(&replaced_lines(&touched));
        let mut kinds: Vec<Arc<TokenKind>> = Vec::new();
        let mut positions: Vec<(usize, Assoc)> = Vec::new();
        for (line, tokens) in taken {
            let at = before.line_to_char(line);
            for token in tokens {
                positions.push((at + token.start, Assoc::After));
                positions.push((at + token.end, Assoc::Before));
                kinds.push(token.kind);
            }
        }
        changes.map_positions(&mut positions);
        let (pairs, _) = positions.as_chunks::<2>();
        for (&[(start, _), (end, _)], kind) in pairs.iter().zip(kinds) {
            if start >= end {
                continue;
            }
            let line = after.char_to_line(start);
            if end > content_end(after, line) {
                continue;
            }
            let at = after.line_to_char(line);
            let Some(row) = self.lines.row_mut(line) else {
                continue;
            };
            row.push(LineToken {
                start: start - at,
                end: end - at,
                kind,
            });
            row.sort_by_key(|token| token.start);
        }
    }

    /// The tokens of `lines` of `rope` in bytes of it, sorted.
    fn spans(&self, rope: &Rope, lines: Range<usize>) -> Vec<SemanticSpan> {
        let mut spans = Vec::new();
        let end = lines.end.min(rope.len_lines());
        for (line, tokens) in self.lines.range(lines.start..end) {
            let slice = rope.line(line);
            let chars = slice.len_chars();
            let base = rope.line_to_byte(line);
            for token in tokens.iter().filter(|token| token.end <= chars) {
                spans.push(SemanticSpan {
                    bytes: base + slice.char_to_byte(token.start)
                        ..base + slice.char_to_byte(token.end),
                    kind: Arc::clone(&token.kind),
                });
            }
        }
        spans
    }

    /// The token covering the char `pos` of `rope`.
    fn at(&self, rope: &Rope, pos: usize) -> Option<&Arc<TokenKind>> {
        if pos >= rope.len_chars() {
            return None;
        }
        let line = rope.char_to_line(pos);
        let offset = pos - rope.line_to_char(line);
        self.lines
            .get(line)?
            .iter()
            .find(|token| token.start <= offset && offset < token.end)
            .map(|token| &token.kind)
    }

    /// Forgets the tokens and what was asked.
    fn forget(&mut self) {
        *self = Self::default();
    }

    fn holds(&self) -> bool {
        !self.lines.is_empty() || self.asked.is_some() || self.asking.is_some()
    }
}

/// The char after the last one of `line` that is not its line break.
fn content_end(rope: &Rope, line: usize) -> usize {
    if line >= rope.len_lines() {
        return rope.len_chars();
    }
    let slice = rope.line(line);
    let mut end = slice.len_chars();
    while end > 0 && slice.len_chars() - end < 2 && matches!(slice.char(end - 1), '\n' | '\r') {
        end -= 1;
    }
    rope.line_to_char(line) + end
}

impl Editor {
    /// Whether the language servers' semantic tokens color documents.
    #[must_use]
    pub const fn semantic_tokens(&self) -> bool {
        self.settings.semantic_tokens()
    }

    /// Turning them off drops every document's tokens; on, they are
    /// asked at the next requests.
    pub fn set_semantic_tokens(&mut self, on: bool) {
        self.settings.set_semantic_tokens(on);
        if !on {
            for doc in self.documents.values_mut() {
                doc.semantic.forget();
            }
        }
    }

    /// The semantic tokens of the view's document over `lines`, sorted,
    /// in bytes of the text.
    #[must_use]
    pub fn semantic_spans(&self, view: ViewId, lines: Range<usize>) -> Vec<SemanticSpan> {
        self.views
            .get(&view)
            .and_then(|view| self.documents.get(&view.document))
            .map_or_else(Vec::new, |doc| doc.semantic.spans(&doc.rope, lines))
    }

    /// The kind of the semantic token covering the char `pos`.
    #[must_use]
    pub fn semantic_kind_at(&self, document: DocumentId, pos: usize) -> Option<Arc<TokenKind>> {
        let doc = self.documents.get(&document)?;
        doc.semantic.at(&doc.rope, pos).cloned()
    }

    /// Asks the language servers for the semantic tokens of documents
    /// never asked or edited since; an edited one waits until no edit
    /// came for `SEMANTIC_DEBOUNCE`.
    pub(crate) fn queue_semantic_tokens(&mut self) {
        let now = Instant::now();
        let on = self.semantic_tokens();
        let mut asks = Vec::new();
        for (&document, doc) in &mut self.documents {
            let served = doc
                .features
                .as_ref()
                .is_some_and(|features| features.semantic_tokens);
            if !on || !served {
                if doc.semantic.holds() {
                    doc.semantic.forget();
                }
                continue;
            }
            let semantic = &mut doc.semantic;
            if semantic.asked == Some(doc.version) {
                semantic.due = None;
                continue;
            }
            if semantic.asked.is_none() {
                asks.push(document);
            } else if semantic
                .due
                .is_none_or(|(version, _)| version != doc.version)
            {
                semantic.due = Some((doc.version, now + SEMANTIC_DEBOUNCE));
            }
        }
        for document in asks {
            self.ask_semantic_tokens(document);
        }
    }

    fn ask_semantic_tokens(&mut self, document: DocumentId) {
        self.flush_changes(document);
        let seq = self.serials.next_semantic();
        let Some(doc) = self.documents.get_mut(&document) else {
            return;
        };
        let len = doc.rope.len_chars();
        doc.semantic.due = None;
        doc.semantic.asked = Some(doc.version);
        doc.semantic.asking = Some((seq, ChangeSet::identity(len)));
        self.requests.push(Request::Lsp(LspRequest::SemanticTokens {
            document,
            seq,
            text: doc.rope.clone(),
        }));
    }

    /// When an edited document's semantic tokens are due.
    pub(crate) fn semantic_deadline(&self) -> Option<Instant> {
        self.documents
            .values()
            .filter_map(|doc| doc.semantic.due.map(|(_, at)| at))
            .min()
    }

    /// Asks for the semantic tokens due at `now`.
    pub(crate) fn semantic_tick(&mut self, now: Instant) {
        let due: Vec<DocumentId> = self
            .documents
            .iter()
            .filter(|(_, doc)| doc.semantic.due.is_some_and(|(_, at)| at <= now))
            .map(|(&id, _)| id)
            .collect();
        for document in due {
            self.ask_semantic_tokens(document);
        }
    }

    /// The server asked for every document's tokens again: they are
    /// asked at the next requests, the ones shown kept until then.
    pub fn refresh_semantic_tokens(&mut self, document: DocumentId) {
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.semantic.asked = None;
            doc.semantic.due = None;
        }
    }

    /// The answer to `LspRequest::SemanticTokens` `seq`, in chars of the
    /// text asked on. Moved through the edits made since, it replaces the
    /// document's tokens; an answer to an older request is dropped.
    pub fn semantic_tokens_result(
        &mut self,
        document: DocumentId,
        seq: u64,
        tokens: Vec<SemanticToken>,
    ) {
        let Some(doc) = self.documents.get_mut(&document) else {
            return;
        };
        let Some((asked, since)) = doc.semantic.asking.take() else {
            return;
        };
        if asked != seq {
            doc.semantic.asking = Some((asked, since));
            return;
        }
        let tokens = if since.is_identity() {
            tokens
        } else {
            let mut positions: Vec<(usize, Assoc)> = Vec::with_capacity(tokens.len() * 2);
            let mut tokens = tokens;
            tokens.sort_by_key(|token| token.start);
            for token in &tokens {
                positions.push((token.start, Assoc::After));
                positions.push((token.end, Assoc::Before));
            }
            since.map_positions(&mut positions);
            let (pairs, _) = positions.as_chunks::<2>();
            tokens
                .into_iter()
                .zip(pairs)
                .map(|(token, &[(start, _), (end, _)])| SemanticToken {
                    start,
                    end,
                    ..token
                })
                .collect()
        };
        doc.semantic.set(&doc.rope, tokens);
    }
}

#[cfg(test)]
mod tests {
    use glyph_core::Edit;
    use proptest::prelude::*;

    use super::*;

    fn kind(name: &str) -> Arc<TokenKind> {
        Arc::new(TokenKind::new(name, []))
    }

    fn token(start: usize, end: usize, name: &str) -> SemanticToken {
        SemanticToken {
            start,
            end,
            kind: kind(name),
        }
    }

    fn state(rope: &Rope, tokens: Vec<SemanticToken>) -> SemanticState {
        let mut state = SemanticState::default();
        state.set(rope, tokens);
        state
    }

    fn shown(state: &SemanticState, rope: &Rope) -> Vec<(String, String)> {
        let text = rope.to_string();
        state
            .spans(rope, 0..rope.len_lines())
            .into_iter()
            .map(|span| {
                let name = span.kind.keys()[0]
                    .trim_start_matches("semantic.")
                    .to_owned();
                (text[span.bytes].to_owned(), name)
            })
            .collect()
    }

    fn edit(rope: &Rope, edits: Vec<Edit>) -> (ChangeSet, Rope) {
        let changes =
            ChangeSet::from_edits(rope.len_chars(), edits).unwrap_or_else(|err| panic!("{err}"));
        let mut after = rope.clone();
        changes
            .apply(&mut after)
            .unwrap_or_else(|err| panic!("{err}"));
        (changes, after)
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    #[test]
    fn keys_go_modifier_first_by_a_fixed_order_then_type_then_fallback() {
        let kind = TokenKind::new("parameter", ["declaration", "unsafe", "mutable"]);
        assert_eq!(
            kind.keys(),
            [
                "semantic.parameter.mutable",
                "semantic.parameter.declaration",
                "semantic.parameter.unsafe",
                "semantic.parameter",
                "variable.parameter",
            ]
        );
        assert_eq!(TokenKind::new("function", []).keys(), ["semantic.function"]);
        assert_eq!(
            TokenKind::new("macro", ["static", "static"]).keys(),
            ["semantic.macro.static", "semantic.macro", "function.macro"]
        );
    }

    #[test]
    fn tokens_sit_on_their_lines_and_bad_ones_are_left_out() {
        let rope = Rope::from_str("fn é(a: u8) {}\nlet b = a;\n");
        let state = state(
            &rope,
            vec![
                token(5, 6, "parameter"),
                token(3, 4, "function"),
                token(19, 20, "variable"),
                token(23, 24, "parameter"),
                token(12, 17, "crossing"),
                token(7, 7, "empty"),
                token(5, 7, "overlapping"),
                token(40, 41, "past"),
            ],
        );
        assert_eq!(
            shown(&state, &rope),
            pairs(&[
                ("é", "function"),
                ("a", "parameter"),
                ("b", "variable"),
                ("a", "parameter")
            ])
        );
        assert_eq!(
            state.at(&rope, 23).map(|kind| kind.keys()[0].clone()),
            Some("semantic.parameter".to_owned())
        );
        assert_eq!(state.at(&rope, 22), None);
        assert_eq!(state.spans(&rope, 1..2).len(), 2);
    }

    #[test]
    fn tokens_may_end_where_the_text_or_their_line_does() {
        let rope = Rope::from_str("a\nbc");
        let mut tokens = state(&rope, vec![token(0, 1, "macro"), token(2, 4, "variable")]);
        assert_eq!(
            shown(&tokens, &rope),
            pairs(&[("a", "macro"), ("bc", "variable")])
        );
        let (changes, after) = edit(&rope, vec![Edit::insert(0, "x"), Edit::insert(2, "y")]);
        tokens.edited(&changes, Some(&rope), &after);
        assert_eq!(
            shown(&tokens, &after),
            pairs(&[("a", "macro"), ("bc", "variable")])
        );
    }

    #[test]
    fn a_token_on_a_line_break_is_left_out() {
        for text in ["\r\n", "\n", "\r"] {
            let rope = Rope::from_str(text);
            let tokens = state(&rope, vec![token(0, 1, "macro")]);
            assert_eq!(shown(&tokens, &rope), [], "{text:?}");
        }
    }

    #[test]
    fn the_char_after_a_token_is_not_on_it() {
        let rope = Rope::from_str("ab cd");
        let tokens = state(&rope, vec![token(0, 2, "macro")]);
        assert!(tokens.at(&rope, 1).is_some());
        assert!(tokens.at(&rope, 2).is_none());
    }

    #[test]
    fn tokens_or_an_ask_alone_are_held() {
        assert!(!SemanticState::default().holds());
        let asked = SemanticState {
            asked: Some(0),
            ..SemanticState::default()
        };
        assert!(asked.holds());
        let rope = Rope::from_str("ab");
        assert!(state(&rope, vec![token(0, 2, "macro")]).holds());
    }

    #[test]
    fn edits_move_tokens_on_their_line_and_renumber_the_rest() {
        let rope = Rope::from_str("let a = b;\nfoo(a);\nbar(a);\n");
        let mut tokens = state(
            &rope,
            vec![
                token(4, 5, "variable"),
                token(8, 9, "parameter"),
                token(11, 14, "function"),
                token(15, 16, "variable"),
                token(19, 22, "macro"),
            ],
        );
        let (changes, after) = edit(&rope, vec![Edit::insert(4, "mut "), Edit::insert(11, "\n")]);
        tokens.edited(&changes, Some(&rope), &after);
        assert_eq!(after.to_string(), "let mut a = b;\n\nfoo(a);\nbar(a);\n");
        assert_eq!(
            shown(&tokens, &after),
            pairs(&[
                ("a", "variable"),
                ("b", "parameter"),
                ("foo", "function"),
                ("a", "variable"),
                ("bar", "macro")
            ])
        );
    }

    #[test]
    fn typing_inside_a_token_grows_it_and_deleting_it_drops_it() {
        let rope = Rope::from_str("foo(bar)\n");
        let mut tokens = state(
            &rope,
            vec![token(0, 3, "function"), token(4, 7, "parameter")],
        );
        let (changes, after) = edit(&rope, vec![Edit::insert(1, "x"), Edit::insert(7, "z")]);
        tokens.edited(&changes, Some(&rope), &after);
        assert_eq!(
            shown(&tokens, &after),
            pairs(&[("fxoo", "function"), ("bar", "parameter")])
        );
        let (changes, gone) = edit(&after, vec![Edit::delete(5, 8)]);
        tokens.edited(&changes, Some(&after), &gone);
        assert_eq!(shown(&tokens, &gone), pairs(&[("fxoo", "function")]));
        let (changes, split) = edit(&gone, vec![Edit::insert(2, "\n")]);
        tokens.edited(&changes, Some(&gone), &split);
        assert_eq!(shown(&tokens, &split), Vec::new());
        tokens.set(&split, vec![token(0, 2, "function")]);
        let (changes, other) = edit(&split, vec![Edit::insert(0, "x")]);
        tokens.edited(&changes, None, &other);
        assert!(tokens.lines.is_empty());
    }

    #[test]
    fn an_edit_that_changes_nothing_keeps_the_tokens_without_the_text_before() {
        let rope = Rope::from_str("ab cd");
        let mut tokens = state(&rope, vec![token(0, 2, "macro")]);
        tokens.edited(&ChangeSet::identity(5), None, &rope);
        assert_eq!(shown(&tokens, &rope), pairs(&[("ab", "macro")]));
        let (changes, after) = edit(&rope, vec![Edit::insert(0, "x")]);
        tokens.edited(&changes, None, &after);
        assert_eq!(shown(&tokens, &after), []);
    }

    type Rows = Vec<(usize, Vec<LineToken>)>;

    fn rows(state: &SemanticState) -> Rows {
        state
            .lines
            .range(0..usize::MAX)
            .map(|(line, row)| (line, row.clone()))
            .collect()
    }

    /// The chars of each line without its break, read from the text: a
    /// lookup in the rope for every token takes most of the test's time.
    fn line_table(rope: &Rope) -> Vec<Range<usize>> {
        let mut lines = Vec::new();
        let mut first = 0;
        let mut chars = rope.chars().enumerate().peekable();
        while let Some((at, c)) = chars.next() {
            let next = match c {
                '\r' if chars.next_if(|&(_, c)| c == '\n').is_some() => at + 2,
                '\r' | '\n' => at + 1,
                _ => continue,
            };
            lines.push(first..at);
            first = next;
        }
        lines.push(first..rope.len_chars());
        lines
    }

    /// A token on every char of `lines`, of two kinds in turn.
    fn every_char(lines: &[Range<usize>]) -> SemanticState {
        let kinds = [kind("x"), kind("y")];
        let rows = lines
            .iter()
            .enumerate()
            .filter(|(_, chars)| !chars.is_empty())
            .map(|(line, chars)| {
                let row = chars
                    .clone()
                    .map(|at| LineToken {
                        start: at - chars.start,
                        end: at + 1 - chars.start,
                        kind: Arc::clone(&kinds[at % 2]),
                    })
                    .collect();
                (line, row)
            })
            .collect();
        SemanticState {
            lines: LineBlocks::new(lines.len(), rows),
            ..SemanticState::default()
        }
    }

    /// The rows after `changes` with every token mapped, touched or not.
    fn moved_in_full(
        rows: Rows,
        changes: &ChangeSet,
        before: &[Range<usize>],
        after: &[Range<usize>],
    ) -> Rows {
        let mut moved = Rows::new();
        for (line, row) in rows {
            let at = before[line].start;
            for token in row {
                let mut ends = [
                    (at + token.start, Assoc::After),
                    (at + token.end, Assoc::Before),
                ];
                changes.map_positions(&mut ends);
                let [(start, _), (end, _)] = ends;
                if start >= end {
                    continue;
                }
                let line = after.partition_point(|chars| chars.start <= start) - 1;
                let chars = &after[line];
                if end > chars.end {
                    continue;
                }
                let token = LineToken {
                    start: start - chars.start,
                    end: end - chars.start,
                    kind: token.kind,
                };
                match moved.last_mut() {
                    Some((last, row)) if *last == line => row.push(token),
                    _ => moved.push((line, vec![token])),
                }
            }
        }
        moved
    }

    fn piece() -> impl Strategy<Value = String> {
        prop_oneof![
            8 => prop::sample::select(vec!["a", "bc", " ", "é", "\n", "\r", "\r\n", "a\nb c\n", ""])
                .prop_map(str::to_owned),
            1 => (1usize..700).prop_map(|lines| "b\n".repeat(lines)),
        ]
    }

    proptest! {
        #[test]
        fn moved_tokens_equal_those_moved_in_full(
            text in proptest::collection::vec(piece(), 0..40),
            steps in proptest::collection::vec(
                proptest::collection::vec((0usize..60, 0usize..6, piece()), 1..5),
                1..6,
            ),
        ) {
            let mut rope = Rope::from_str(&text.concat());
            let mut lines = line_table(&rope);
            let mut tokens = every_char(&lines);
            for step in steps {
                let len = rope.len_chars();
                let mut from = 0;
                let mut edits = Vec::new();
                for (skip, delete, insert) in step {
                    let start = from + skip;
                    if start > len {
                        break;
                    }
                    let end = (start + delete).min(len);
                    edits.push(Edit::replace(start, end, insert));
                    from = end + 1;
                }
                let (changes, after) = edit(&rope, edits);
                let lines_after = line_table(&after);
                let expected = moved_in_full(rows(&tokens), &changes, &lines, &lines_after);
                tokens.edited(&changes, Some(&rope), &after);
                prop_assert_eq!(rows(&tokens), expected, "{:?} to {:?}", rope, after);
                rope = after;
                lines = lines_after;
            }
        }

        #[test]
        fn moved_tokens_stay_on_one_line_inside_the_text(
            text in "[a-c \n]{0,40}",
            at in proptest::collection::vec((0usize..40, 1usize..4), 0..10),
            edits in proptest::collection::vec((0usize..60, 0usize..4, "[a-c\n]{0,3}"), 1..5),
        ) {
            let mut rope = Rope::from_str(&text);
            let tokens = at
                .iter()
                .map(|&(start, len)| token(start, start + len, "x"))
                .collect();
            let mut tokens = state(&rope, tokens);
            for (from, delete, insert) in edits {
                let len = rope.len_chars();
                let from = from.min(len);
                let to = (from + delete).min(len);
                let (changes, after) = edit(&rope, vec![Edit::replace(from, to, insert)]);
                tokens.edited(&changes, Some(&rope), &after);
                rope = after;
                for (line, row) in tokens.lines.range(0..rope.len_lines() + 1) {
                    prop_assert!(line < rope.len_lines());
                    let chars = rope.line(line).len_chars();
                    prop_assert!(row.is_sorted_by_key(|token| token.start));
                    prop_assert!(row.iter().all(|token| token.start < token.end && token.end <= chars));
                    let no_breaks = row.iter().all(|token| {
                        let covered = rope.line(line).slice(token.start..token.end);
                        !covered.chars().any(|c| matches!(c, '\n' | '\r'))
                    });
                    prop_assert!(no_breaks);
                }
            }
        }
    }
}
