#[path = "../benches/server_data/mod.rs"]
mod server_data;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use glyph_core::change::keep_breaks;
use glyph_core::position::Encoding;
use glyph_core::{ChangeSet, Edit, Rope, Transaction};
use glyph_editor::{
    Affinity, CodeLens, Editor, InlayHint, LspRequest, Request, SemanticToken, ServerFeatures,
    TokenKind,
};
use server_data::anchored::{Anchored, map_all, map_near};
use server_data::lenses::{self, Lens, Lenses};
use server_data::tokens::{Candidate, Tokens};

const CANDIDATES: [Candidate; 3] = [Candidate::Now, Candidate::Touched, Candidate::Blocks];
const PASTED: [&str; 9] = ["x", "\n", " ", "ab cd", "\n\n", "a\nbc\n", "\r\n", "\r", ""];
const SEEDS: u64 = 8;
const EDITS: usize = 20;

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).unwrap_or_default()
    }
}

fn text(lines: usize) -> Rope {
    Rope::from_str(&"let one = two;\n\n  call(three)\n".repeat(lines / 3))
}

fn words(text: &Rope) -> Vec<SemanticToken> {
    let kind = Arc::new(TokenKind::new("variable", []));
    let mut tokens = Vec::new();
    let mut open = None;
    for (n, c) in text.chars().chain([' ']).enumerate() {
        if c.is_alphanumeric() {
            open.get_or_insert(n);
        } else if let Some(start) = open.take() {
            tokens.push(SemanticToken {
                start,
                end: n,
                kind: Arc::clone(&kind),
            });
        }
    }
    tokens
}

/// A hint at each word, sticking to it or to the char before in turn.
fn hints(text: &Rope) -> Vec<InlayHint> {
    words(text)
        .iter()
        .enumerate()
        .map(|(n, word)| InlayHint {
            pos: word.start,
            affinity: if n % 2 == 0 {
                Affinity::Before
            } else {
                Affinity::After
            },
            text: n.to_string(),
            tooltips: Vec::new(),
        })
        .collect()
}

/// A lens at each word but every third.
fn lens_list(text: &Rope) -> Vec<Lens> {
    words(text)
        .iter()
        .enumerate()
        .filter(|(n, _)| n % 3 != 0)
        .map(|(n, word)| Lens {
            pos: word.start,
            title: n.to_string(),
        })
        .collect()
}

/// An editor whose server gave the above for `text`, in a view as tall as
/// the text, so every hint is asked for.
fn editor(text: &Rope) -> Editor {
    let mut editor = Editor::with_builtin_commands();
    editor.set_inlay_hints(true);
    let document = editor.open_document(text.clone(), Some(PathBuf::from("/w/a.rs")));
    editor
        .show_document(document)
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .set_view_size(editor.focused(), text.len_lines(), 80)
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .sync(document, Encoding::Utf8)
        .unwrap_or_else(|err| panic!("{err}"));
    editor
        .set_server_features(
            document,
            ServerFeatures {
                semantic_tokens: true,
                inlay_hints: true,
                code_lens: true,
                ..ServerFeatures::default()
            },
        )
        .unwrap_or_else(|err| panic!("{err}"));
    for request in editor.take_requests() {
        match request {
            Request::Lsp(LspRequest::SemanticTokens { seq, .. }) => {
                editor.semantic_tokens_result(document, seq, words(text));
            }
            Request::Lsp(LspRequest::InlayHints { seq, .. }) => {
                editor.inlay_hints_result(document, seq, Some(hints(text)));
            }
            Request::Lsp(LspRequest::CodeLenses { seq, .. }) => {
                let lenses = lens_list(text)
                    .into_iter()
                    .map(|lens| CodeLens {
                        pos: lens.pos,
                        title: Some(lens.title),
                    })
                    .collect();
                editor.code_lenses_result(document, seq, Some(lenses));
            }
            _ => {}
        }
    }
    editor
}

#[derive(Debug, Clone)]
struct Hint(InlayHint);

impl Anchored for Hint {
    fn anchor(&self) -> (usize, Affinity) {
        (self.0.pos, self.0.affinity)
    }

    fn move_to(&mut self, pos: usize) {
        self.0.pos = pos;
    }
}

/// The hints as the editor shows them: `Before` ones first at one place.
fn shown(hints: &[Hint]) -> Vec<(usize, Affinity, String)> {
    let mut shown: Vec<_> = hints
        .iter()
        .map(|Hint(hint)| (hint.pos, hint.affinity, hint.text.clone()))
        .collect();
    shown.sort_by_key(|&(pos, affinity, _)| (pos, affinity));
    shown
}

fn editor_hints(editor: &Editor) -> Vec<(usize, Affinity, String)> {
    let lines = editor.focused_document().text().len_lines();
    editor
        .inlays(editor.focused(), 0..lines)
        .iter()
        .map(|inlay| (inlay.pos, inlay.affinity, inlay.content.text().to_owned()))
        .collect()
}

fn held(editor: &Editor) -> Vec<(usize, usize)> {
    let text = editor.focused_document().text();
    editor
        .semantic_spans(editor.focused(), 0..text.len_lines())
        .into_iter()
        .map(|span| {
            (
                text.byte_to_char(span.bytes.start),
                text.byte_to_char(span.bytes.end),
            )
        })
        .collect()
}

fn given(tokens: &Tokens, text: &Rope) -> Vec<(usize, usize)> {
    tokens
        .rows()
        .into_iter()
        .flat_map(|(line, row)| {
            let at = text.line_to_char(line);
            row.into_iter()
                .map(move |token| (at + token.start, at + token.end))
        })
        .collect()
}

/// Up to three edits, sorted and apart from each other.
fn edits(rng: &mut Rng, len: usize) -> Vec<Edit> {
    let mut edits = Vec::new();
    let mut from = 0;
    for _ in 0..=rng.below(3) {
        if from >= len {
            break;
        }
        let start = from + rng.below(len - from);
        let deleted = if rng.below(8) == 0 { 400 } else { 4 };
        let end = (start + rng.below(deleted)).min(len);
        let text = PASTED[rng.below(PASTED.len())];
        let text = if rng.below(20) == 0 {
            text.repeat(700)
        } else {
            text.to_owned()
        };
        edits.push(Edit::replace(start, end, text));
        from = end + 1 + rng.below(40);
    }
    edits
}

#[test]
fn candidates_keep_what_the_editor_keeps() {
    for seed in 1..=SEEDS {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let text = text([30, 600, 1_200][rng.below(3)]);
        let mut editor = editor(&text);
        let view = editor.focused();
        let given_words = words(&text);
        let mut tokens = CANDIDATES.map(|candidate| Tokens::new(candidate, &text, &given_words));
        let mut all: Vec<Hint> = hints(&text).into_iter().map(Hint).collect();
        let mut near = all.clone();
        let mut rows = [lenses::Candidate::Now, lenses::Candidate::Touched]
            .map(|candidate| Lenses::new(candidate, 4, &text, lens_list(&text)));
        assert!(!held(&editor).is_empty(), "the editor has tokens");
        assert!(!editor_hints(&editor).is_empty(), "the editor has hints");
        for step in 0..EDITS {
            let at = format!("seed {seed}, edit {step}");
            let before = editor.focused_document().text().clone();
            let edits = edits(&mut rng, before.len_chars());
            let changes = ChangeSet::from_edits(before.len_chars(), edits)
                .unwrap_or_else(|err| panic!("{err}"));
            let breaks = keep_breaks(&before, &changes, "\n").unwrap_or_else(|err| panic!("{err}"));
            let changes = changes
                .compose(&breaks)
                .unwrap_or_else(|err| panic!("{err}"));
            editor
                .apply(view, &Transaction::new(changes.clone()), Instant::now())
                .unwrap_or_else(|err| panic!("{err}"));
            editor.take_requests();
            let after = editor.focused_document().text().clone();

            let expected = held(&editor);
            for (candidate, tokens) in CANDIDATES.iter().zip(&mut tokens) {
                tokens.edited(&changes, &before, &after);
                assert_eq!(given(tokens, &after), expected, "{candidate:?}, {at}");
            }

            map_all(&mut all, &changes);
            map_near(&mut near, &changes);
            let expected = editor_hints(&editor);
            assert_eq!(shown(&all), expected, "every hint mapped, {at}");
            assert_eq!(shown(&near), expected, "hints near the edit mapped, {at}");

            let expected = editor.blocks(view).unwrap_or_else(|err| panic!("{err}"));
            for rows in &mut rows {
                rows.edited(&changes, &before, &after);
                assert_eq!(rows.blocks(), expected, "{at}");
            }
        }
    }
}
