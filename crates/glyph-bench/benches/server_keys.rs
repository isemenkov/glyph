//! One key in a Rust file that holds what a language server answered:
//! semantic tokens, inlay hints, code lenses, diagnostics and symbols,
//! each alone, all together and none; and one event with 1 to 200
//! documents open. Then the candidates of change 304 for keeping the
//! tokens, the hints and the lenses' rows through an edit.

#![allow(clippy::expect_used)]

mod server_data;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use divan::Bencher;
use glyph_config::keymap::defaults;
use glyph_config::{Key, KeyCode, KeymapFile, Languages, Modifiers};
use glyph_core::position::Encoding;
use glyph_core::{ChangeSet, Edit, Rope, Selection};
use glyph_editor::lsp::symbols::SymbolNode;
use glyph_editor::popup::CompletionSettings;
use glyph_editor::{
    Affinity, CodeLens, Diagnostic, DocumentId, Editor, InlayHint, KeyPress, Keymap, LspRequest,
    Mode, Request, SemanticToken, ServerFeatures, Severity, SyntaxRequest, TokenKind,
};
use glyph_syntax::{Changed, parse};
use server_data::anchored::{Anchored, map_all, map_near};
use server_data::lenses::{self, Lens, Lenses};
use server_data::tokens::{Candidate, Tokens};

const SOURCES: [&str; 6] = [
    include_str!("../fixtures/text.rs"),
    include_str!("../fixtures/position.rs"),
    include_str!("../fixtures/history.rs"),
    include_str!("../fixtures/commands.rs"),
    include_str!("../fixtures/editor.rs"),
    include_str!("../fixtures/render_text.rs"),
];
const LINES: [usize; 3] = [1_000, 10_000, 50_000];
const OPEN: [usize; 3] = [1, 20, 200];
const OPEN_LINES: usize = 1_000;
const ROWS: usize = 100;
const COLUMNS: usize = 200;
const TAB_WIDTH: usize = 4;
/// Lines per diagnostic.
const DIAGNOSTIC_EVERY: usize = 100;

fn main() {
    divan::main();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Nothing,
    Tokens,
    Hints,
    Lenses,
    Diagnostics,
    Symbols,
    All,
}

impl Held {
    const EACH: [Self; 7] = [
        Self::Nothing,
        Self::Tokens,
        Self::Hints,
        Self::Lenses,
        Self::Diagnostics,
        Self::Symbols,
        Self::All,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Tokens => "tokens",
            Self::Hints => "hints",
            Self::Lenses => "lenses",
            Self::Diagnostics => "diagnostics",
            Self::Symbols => "symbols",
            Self::All => "all",
        }
    }

    fn has(self, part: Self) -> bool {
        self == Self::All || self == part
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Typed {
    Char,
    Ret,
}

impl Typed {
    const fn name(self) -> &'static str {
        match self {
            Self::Char => "char",
            Self::Ret => "ret",
        }
    }
}

/// Where the cursor is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    First,
    Middle,
}

impl At {
    const fn name(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Middle => "middle",
        }
    }

    fn line(self, text: &Rope) -> usize {
        match self {
            Self::First => 0,
            Self::Middle => (text.len_lines() / 2..text.len_lines())
                .find(|&line| text.line(line).len_chars() > 30)
                .expect("a long line"),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Case {
    typed: Typed,
    at: At,
    lines: usize,
    held: Held,
}

impl fmt::Display for Case {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}_{}_{}_{}",
            self.typed.name(),
            self.at.name(),
            self.lines,
            self.held.name()
        )
    }
}

fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for typed in [Typed::Char, Typed::Ret] {
        for at in [At::First, At::Middle] {
            for lines in LINES {
                for held in Held::EACH {
                    cases.push(Case {
                        typed,
                        at,
                        lines,
                        held,
                    });
                }
            }
        }
    }
    cases
}

fn document(lines: usize) -> Rope {
    let all: Vec<&str> = SOURCES.iter().flat_map(|source| source.lines()).collect();
    let mut text: String = all
        .iter()
        .cycle()
        .take(lines)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    text.push('\n');
    Rope::from_str(&text)
}

/// Each line's text and its first char.
fn lines_of(text: &Rope) -> impl Iterator<Item = (usize, String)> {
    let mut start = 0;
    text.lines().map(move |line| {
        let at = start;
        start += line.len_chars();
        (at, line.to_string())
    })
}

/// The chars of each word of `line` that starts with a letter or `_`.
fn words(line: &str) -> Vec<(usize, usize)> {
    let mut words = Vec::new();
    let mut open: Option<(usize, bool)> = None;
    for (n, c) in line.chars().chain([' ']).enumerate() {
        if c.is_alphanumeric() || c == '_' {
            open.get_or_insert((n, !c.is_numeric()));
        } else if let Some((start, named)) = open.take()
            && named
        {
            words.push((start, n));
        }
    }
    words
}

/// A token over each word.
fn tokens_of(text: &Rope) -> Vec<SemanticToken> {
    let kinds = ["function", "variable", "parameter", "type", "property"]
        .map(|kind| Arc::new(TokenKind::new(kind, [])));
    lines_of(text)
        .flat_map(|(at, line)| {
            words(&line)
                .into_iter()
                .map(move |(start, end)| (at + start, at + end))
        })
        .enumerate()
        .map(|(n, (start, end))| SemanticToken {
            start,
            end,
            kind: Arc::clone(&kinds[n % kinds.len()]),
        })
        .collect()
}

/// A type after the name of each `let`, a parameter's name after each `(`
/// that has an argument.
fn hints_of(text: &Rope) -> Vec<InlayHint> {
    let hint = |pos: usize, affinity: Affinity, text: &str| InlayHint {
        pos,
        affinity,
        text: text.to_owned(),
        tooltips: Vec::new(),
    };
    let mut hints = Vec::new();
    for (at, line) in lines_of(text) {
        let chars: Vec<char> = line.chars().collect();
        if line.trim_start().starts_with("let ")
            && let Some(&(_, end)) = words(&line).get(1)
        {
            hints.push(hint(at + end, Affinity::After, ": usize"));
        }
        for (n, pair) in chars.windows(2).enumerate() {
            if pair[0] == '(' && pair[1].is_alphanumeric() {
                hints.push(hint(at + n + 1, Affinity::Before, "value: "));
            }
        }
    }
    hints.sort_by_key(|hint| hint.pos);
    hints
}

/// The first char of each line that declares a function.
fn functions(text: &Rope) -> Vec<(usize, String)> {
    lines_of(text)
        .filter(|(_, line)| line.contains("fn ") && line.contains('('))
        .collect()
}

fn lenses_of(text: &Rope) -> Vec<CodeLens> {
    functions(text)
        .into_iter()
        .map(|(at, line)| CodeLens {
            pos: at + line.chars().take_while(|c| c.is_whitespace()).count(),
            title: Some("3 references".to_owned()),
        })
        .collect()
}

/// A symbol per function, reaching to the next one.
fn symbols(text: &Rope) -> Vec<SymbolNode> {
    let functions = functions(text);
    let ends = functions
        .iter()
        .skip(1)
        .map(|&(at, _)| at)
        .chain([text.len_chars()]);
    functions
        .iter()
        .zip(ends)
        .map(|((at, line), end)| {
            let name = words(line).last().map_or((0, 0), |&word| word);
            SymbolNode {
                name: "function".to_owned(),
                kind: 12,
                detail: None,
                deprecated: false,
                range: (*at, end),
                selection: (at + name.0, at + name.1),
                children: Vec::new(),
            }
        })
        .collect()
}

fn diagnostics(text: &Rope) -> Vec<Diagnostic> {
    (0..text.len_lines() / DIAGNOSTIC_EVERY)
        .map(|n| {
            let start = text.line_to_char(n * DIAGNOSTIC_EVERY);
            Diagnostic {
                start,
                end: start + 1,
                severity: Severity::Warning,
                message: "unused variable".to_owned(),
                source: Some("rustc".to_owned()),
                code: Some("unused_variables".to_owned()),
                docs: None,
                server: 0,
            }
        })
        .collect()
}

fn press(code: KeyCode, text: Option<&str>) -> KeyPress {
    KeyPress {
        key: Key::new(code, Modifiers::NONE),
        fallback: None,
        text: text.map(str::to_owned),
    }
}

/// An editor in insert mode, its shown document answered by a server.
struct Session {
    editor: Editor,
    held: Held,
    texts: HashMap<DocumentId, Rope>,
    chars: usize,
    /// Of each timed key: the key alone, then the requests taken.
    split: Vec<[Duration; 2]>,
}

impl Session {
    fn new(lines: usize, held: Held, at: At, open: usize) -> Self {
        let mut editor = Editor::with_builtin_commands();
        let keymap = Keymap::resolve(&defaults(), &KeymapFile::default(), editor.registry())
            .expect("the default keymap");
        editor.set_keymap(keymap);
        editor.set_languages(Languages::builtin());
        editor.set_completion_settings(CompletionSettings {
            words: true,
            ..CompletionSettings::default()
        });
        editor.set_semantic_tokens(held.has(Held::Tokens));
        editor.set_inlay_hints(held.has(Held::Hints));
        editor.set_code_lens(held.has(Held::Lenses));
        editor.set_breadcrumbs(held.has(Held::Symbols));
        let mut session = Self {
            editor,
            held,
            texts: HashMap::new(),
            chars: 0,
            split: Vec::new(),
        };
        for n in 1..open {
            session.open(&document(lines), n);
        }
        let shown = session.open(&document(lines), 0);
        session.editor.show_document(shown).expect("shown");
        session.fill(shown);
        let text = session.editor.focused_document().text().clone();
        let line = at.line(&text);
        let view = session.editor.focused();
        session
            .editor
            .set_selection(
                view,
                Selection::point(text.line_to_char(line + 1).saturating_sub(1)),
            )
            .expect("selection");
        session.editor.set_mode(Mode::Insert);
        session.answer();
        session.chars = text.len_chars();
        session
    }

    fn open(&mut self, text: &Rope, n: usize) -> DocumentId {
        let path = PathBuf::from(format!("/w/file{n}.rs"));
        let id = self.editor.open_document(text.clone(), Some(path));
        self.editor.sync(id, Encoding::Utf8).expect("synced");
        self.editor
            .set_server_features(
                id,
                ServerFeatures {
                    semantic_tokens: self.held.has(Held::Tokens),
                    inlay_hints: self.held.has(Held::Hints),
                    code_lens: self.held.has(Held::Lenses),
                    document_symbols: self.held.has(Held::Symbols),
                    ..ServerFeatures::default()
                },
            )
            .expect("features");
        self.texts.insert(id, text.clone());
        id
    }

    /// Has the server answer for the whole text of `shown`: hints are
    /// asked for the lines near the screen, so the view is as tall as the
    /// text while they are.
    fn fill(&mut self, shown: DocumentId) {
        let view = self.editor.focused();
        let text = self.texts[&shown].clone();
        self.editor
            .set_view_size(view, text.len_lines(), COLUMNS)
            .expect("view size");
        self.answer();
        self.editor
            .set_view_size(view, ROWS, COLUMNS)
            .expect("view size");
        if self.held.has(Held::Diagnostics) {
            self.editor
                .set_diagnostics(shown, diagnostics(&text))
                .expect("diagnostics");
        }
        self.answer();
        let held = !self
            .editor
            .semantic_spans(view, 0..text.len_lines())
            .is_empty();
        assert_eq!(held, self.held.has(Held::Tokens), "tokens held");
        let hints = !self.editor.inlays(view, 0..text.len_lines()).is_empty();
        assert_eq!(hints, self.held.has(Held::Hints), "hints held");
    }

    /// Answers every request as the workers and the server would, until
    /// none is left.
    fn answer(&mut self) {
        loop {
            let requests = self.editor.take_requests();
            if requests.is_empty() {
                return;
            }
            for request in requests {
                self.answer_one(request);
            }
        }
    }

    fn answer_one(&mut self, request: Request) {
        match request {
            Request::Syntax(SyntaxRequest::Parse {
                document,
                version,
                grammar,
                text,
                old,
            }) => {
                let (tree, changed) = thread::spawn(move || {
                    let tree = parse(grammar, &text, old.as_ref()).expect("a tree");
                    let changed = old.as_ref().map(|old| Changed::between(old, &tree, &text));
                    (tree, changed)
                })
                .join()
                .expect("the parse thread");
                let freed = match self.editor.parse_result(document, version, tree, changed) {
                    Ok(replaced) => replaced,
                    Err(tree) => Some(tree),
                };
                thread::spawn(move || drop(freed));
            }
            Request::Lsp(LspRequest::SemanticTokens {
                document,
                seq,
                text,
            }) => self
                .editor
                .semantic_tokens_result(document, seq, tokens_of(&text)),
            Request::Lsp(LspRequest::InlayHints {
                document,
                seq,
                text,
                ..
            }) => self
                .editor
                .inlay_hints_result(document, seq, Some(hints_of(&text))),
            Request::Lsp(LspRequest::CodeLenses {
                document,
                seq,
                text,
            }) => {
                self.editor
                    .code_lenses_result(document, seq, Some(lenses_of(&text)));
            }
            Request::Lsp(LspRequest::DocumentSymbols { document, seq }) => {
                let nodes = symbols(&self.texts[&document]);
                self.editor.document_symbols_result(seq, Ok(nodes));
            }
            _ => {}
        }
    }

    /// Takes back what was typed since and has the tree parsed, as the
    /// worker does between two keys; the server has not answered yet.
    fn restore(&mut self) {
        while self.editor.focused_document().text().len_chars() > self.chars {
            self.editor
                .key(&press(KeyCode::Backspace, None), Instant::now())
                .expect("backspace");
        }
        assert_eq!(
            self.editor.focused_document().text().len_chars(),
            self.chars,
            "the text is back"
        );
        self.answer();
    }

    /// One key and the event's requests.
    fn key(&mut self, typed: Typed) -> Vec<Request> {
        let press = match typed {
            Typed::Char => press(KeyCode::Char('x'), Some("x")),
            Typed::Ret => press(KeyCode::Enter, None),
        };
        let start = Instant::now();
        self.editor.key(&press, start).expect("key");
        let keyed = Instant::now();
        let requests = self.editor.take_requests();
        self.split.push([keyed - start, keyed.elapsed()]);
        requests
    }

    fn report(&self, name: &str) {
        let median = |column: usize| {
            let mut times: Vec<Duration> = self.split.iter().map(|row| row[column]).collect();
            times.sort_unstable();
            times
                .get(times.len() / 2)
                .copied()
                .unwrap_or_default()
                .as_secs_f64()
                * 1e6
        };
        eprintln!(
            "{name}: key {:.1} µs, requests {:.1} µs",
            median(0),
            median(1)
        );
    }
}

/// One key typed and the requests taken after it.
#[divan::bench(args = cases(), sample_count = 50, sample_size = 1)]
fn key(bencher: Bencher, case: &Case) {
    let session = RefCell::new(Session::new(case.lines, case.held, case.at, 1));
    bencher
        .with_inputs(|| session.borrow_mut().restore())
        .bench_local_values(|()| session.borrow_mut().key(case.typed));
    session.borrow().report(&case.to_string());
}

/// One char typed with `open` served documents, one of them shown.
#[divan::bench(args = OPEN, sample_count = 100, sample_size = 1)]
fn key_documents(bencher: Bencher, open: usize) {
    let session = RefCell::new(Session::new(OPEN_LINES, Held::All, At::Middle, open));
    bencher
        .with_inputs(|| session.borrow_mut().restore())
        .bench_local_values(|()| session.borrow_mut().key(Typed::Char));
    session.borrow().report(&format!("key_documents {open}"));
}

/// The requests of an event that changed nothing, with `open` served
/// documents, one of them shown.
#[divan::bench(args = OPEN, sample_count = 100)]
fn idle_event(bencher: Bencher, open: usize) {
    let mut session = Session::new(OPEN_LINES, Held::All, At::Middle, open);
    bencher.bench_local(|| session.editor.take_requests());
}

#[derive(Debug, Clone, Copy)]
struct Kept {
    typed: Typed,
    at: At,
    lines: usize,
    candidate: Candidate,
}

impl fmt::Display for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let candidate = match self.candidate {
            Candidate::Now => "now",
            Candidate::Touched => "touched",
            Candidate::Blocks => "blocks",
        };
        write!(
            f,
            "{}_{}_{}_{candidate}",
            self.typed.name(),
            self.at.name(),
            self.lines
        )
    }
}

fn kept() -> Vec<Kept> {
    let mut cases = Vec::new();
    for typed in [Typed::Char, Typed::Ret] {
        for at in [At::First, At::Middle] {
            for lines in LINES {
                for candidate in [Candidate::Now, Candidate::Touched, Candidate::Blocks] {
                    cases.push(Kept {
                        typed,
                        at,
                        lines,
                        candidate,
                    });
                }
            }
        }
    }
    cases
}

/// One typed char or line break and the edit that takes it back.
struct Edited {
    before: Rope,
    after: Rope,
    typed: ChangeSet,
    back: ChangeSet,
}

impl Edited {
    fn new(typed: Typed, at: At, lines: usize) -> Self {
        let before = document(lines);
        let pos = before.line_to_char(at.line(&before) + 1) - 1;
        let text = match typed {
            Typed::Char => "x",
            Typed::Ret => "\n",
        };
        let len = before.len_chars();
        let typed = ChangeSet::from_edits(len, [Edit::insert(pos, text)]).expect("an edit");
        let back = ChangeSet::from_edits(len + 1, [Edit::delete(pos, pos + 1)]).expect("an edit");
        let mut after = before.clone();
        typed.apply(&mut after).expect("applied");
        Self {
            before,
            after,
            typed,
            back,
        }
    }

    /// Times `edited` on `data` for the typed change; the change back is
    /// not timed. The data after both.
    fn time<T>(
        &self,
        bencher: Bencher,
        data: T,
        edited: impl Fn(&mut T, &ChangeSet, &Rope, &Rope) + Sync,
    ) -> T {
        let data = RefCell::new((data, false));
        bencher
            .with_inputs(|| {
                let (data, typed) = &mut *data.borrow_mut();
                if std::mem::take(typed) {
                    edited(data, &self.back, &self.after, &self.before);
                }
            })
            .bench_local_values(|()| {
                let (data, typed) = &mut *data.borrow_mut();
                edited(data, &self.typed, &self.before, &self.after);
                *typed = true;
            });
        let (mut data, typed) = data.into_inner();
        if typed {
            edited(&mut data, &self.back, &self.after, &self.before);
        }
        data
    }
}

/// The tokens alone moved through one typed char or line break.
#[divan::bench(args = kept(), sample_count = 100, sample_size = 1)]
fn tokens_edit(bencher: Bencher, case: &Kept) {
    let edit = Edited::new(case.typed, case.at, case.lines);
    let tokens = Tokens::new(case.candidate, &edit.before, &tokens_of(&edit.before));
    let rows = tokens.rows();
    let tokens = edit.time(bencher, tokens, Tokens::edited);
    assert_eq!(tokens.rows(), rows, "the same tokens");
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hint(InlayHint);

impl Anchored for Hint {
    fn anchor(&self) -> (usize, Affinity) {
        (self.0.pos, self.0.affinity)
    }

    fn move_to(&mut self, pos: usize) {
        self.0.pos = pos;
    }
}

/// One list of hints alone moved through a char typed on the first line;
/// the editor moves two, the server's hints and what is drawn of them.
#[divan::bench(args = LINES, consts = [false, true], sample_count = 100, sample_size = 1)]
fn hints_edit<const NEAR: bool>(bencher: Bencher, lines: usize) {
    let edit = Edited::new(Typed::Char, At::First, lines);
    let hints: Vec<Hint> = hints_of(&edit.before).into_iter().map(Hint).collect();
    let given = hints.clone();
    let hints = edit.time(bencher, hints, |hints, changes, _, _| {
        if NEAR {
            map_near(hints, changes);
        } else {
            map_all(hints, changes);
        }
    });
    assert_eq!(hints, given, "the same hints");
}

/// The lenses and their rows alone moved through a line break on the
/// first line, which renumbers every row.
#[divan::bench(args = LINES, consts = [false, true], sample_count = 100, sample_size = 1)]
fn lenses_edit<const TOUCHED: bool>(bencher: Bencher, lines: usize) {
    let edit = Edited::new(Typed::Ret, At::First, lines);
    let given = lenses_of(&edit.before)
        .into_iter()
        .map(|lens| Lens {
            pos: lens.pos,
            title: lens.title.unwrap_or_default(),
        })
        .collect();
    let candidate = if TOUCHED {
        lenses::Candidate::Touched
    } else {
        lenses::Candidate::Now
    };
    let kept = Lenses::new(candidate, TAB_WIDTH, &edit.before, given);
    let blocks = kept.blocks().to_vec();
    let kept = edit.time(bencher, kept, Lenses::edited);
    assert_eq!(kept.blocks(), blocks, "the same rows");
}
