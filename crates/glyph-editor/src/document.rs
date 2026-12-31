use std::cell::RefCell;
use std::fmt;
use std::path::{Path, PathBuf};

use glyph_core::{ChangeSet, History, Revision, Rope, RopeSlice, Selection};
use glyph_syntax::{Grammar, Syntax, Tree, input_edits};

use crate::agent::AgentPart;
use crate::breadcrumbs::SymbolCache;
use crate::code_block::Edges;
use crate::lsp::code_lens::LensState;
use crate::lsp::colors::ColorState;
use crate::lsp::inlay_hints::HintState;
use crate::lsp::semantic::SemanticState;

use crate::edit::indent::IndentUnit;
use crate::edit::words::WordState;
use crate::git::GitState;
use crate::line_spans::LineSpans;
use crate::lsp::diagnostic::{self, Diagnostic};
use crate::lsp::inlays::Inlays;
use crate::lsp::server_messages::ServerStatus;
use crate::markdown_view::ConcealCache;
use crate::popup::ServerFeatures;
use crate::sync::{self, Synced};
use crate::undo_file::UndoSnapshot;

/// Documents larger than this many bytes get no whole-file features
/// (highlighting, LSP).
pub const WHOLE_FILE_LIMIT: usize = 256 * 1024 * 1024;

const SCRATCH: &str = "[scratch]";

/// The state of a document its undo history was kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UndoKept {
    version: u64,
    saved: Option<Revision>,
    path: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DocumentId(pub(crate) u32);

impl fmt::Display for DocumentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LineEnding {
    #[default]
    Lf,
    Crlf,
}

impl LineEnding {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::Crlf => "CRLF",
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::Crlf => "\r\n",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Encoding {
    #[default]
    Utf8,
    /// UTF-8 with a byte order mark, which is not part of the text.
    Utf8Bom,
}

impl Encoding {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
        }
    }
}

/// Why a document cannot be edited or saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReadOnly {
    /// The file is not valid UTF-8; the text shows U+FFFD for the bad bytes.
    InvalidUtf8,
    /// The file has a NUL byte near its start.
    Binary,
    /// Glyph made the text, such as the git log; it has no file.
    Generated,
    /// The text is the file's hex dump.
    Hex,
}

impl ReadOnly {
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::InvalidUtf8 => "invalid UTF-8",
            Self::Binary => "binary",
            Self::Generated => "generated",
            Self::Hex => "hex view",
        }
    }
}

/// A file's text as read, without its byte order mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileText {
    pub text: Rope,
    pub encoding: Encoding,
    pub read_only: Option<ReadOnly>,
    /// The undo history of an earlier run, at this text.
    pub history: Option<History>,
}

impl FileText {
    #[must_use]
    pub const fn new(text: Rope) -> Self {
        Self {
            text,
            encoding: Encoding::Utf8,
            read_only: None,
            history: None,
        }
    }
}

/// Text and its undo history. The text changes only through `Editor`, which
/// keeps history, version and views in step.
#[derive(Debug, Clone)]
pub struct Document {
    pub(crate) rope: Rope,
    pub(crate) history: History,
    /// What the kept undo history was taken at; `None` before the first.
    undo_kept: Option<UndoKept>,
    pub(crate) path: Option<PathBuf>,
    pub(crate) version: u64,
    whole_file: bool,
    pub(crate) line_ending: LineEnding,
    pub(crate) indent_unit: IndentUnit,
    pub(crate) encoding: Encoding,
    pub(crate) read_only: Option<ReadOnly>,
    pub(crate) saved: Option<Revision>,
    /// When the document was last shown in a view, as a count; 0 never.
    pub(crate) shown: u64,
    pub(crate) syntax: Option<Syntax>,
    /// The highlights per line, for the text and the tree.
    pub(crate) line_spans: RefCell<LineSpans>,
    /// What a rendered view draws otherwise, for the text and the tree.
    pub(crate) conceals: RefCell<ConcealCache>,
    /// Where the code blocks start and end, for the text and the tree.
    pub(crate) block_edges: RefCell<Edges>,
    /// The version the last parse was asked for at.
    pub(crate) parse_asked: Option<u64>,
    /// The language whose server was asked for, and the path it was
    /// asked for with.
    pub(crate) server: Option<(String, PathBuf)>,
    pub(crate) synced: Option<Synced>,
    /// What the server answers, once it runs.
    pub(crate) features: Option<ServerFeatures>,
    /// Its language servers, in priority order, once they are known.
    pub(crate) server_states: Vec<ServerStatus>,
    /// Sorted by start.
    pub(crate) diagnostics: Vec<Diagnostic>,
    /// The editor's diagnostics counter when they were set last.
    pub(crate) diagnostics_stamp: u64,
    /// The `name` of the language picked for the path.
    pub(crate) language: Option<String>,
    /// The selection and top line of the view that showed the document
    /// last, kept through edits since, for the next view to show it.
    pub(crate) left: Option<(Selection, usize)>,
    pub(crate) git: GitState,
    /// The words the completion menu offers from the document.
    pub(crate) words: WordState,
    /// The name of a document Glyph made, such as `git log`; it is kept
    /// out of sessions, recovery and saves.
    pub(crate) generated: Option<String>,
    /// The file of a commit a generated document shows; its git base is
    /// the parent's version, which no refresh replaces.
    pub(crate) commit_file: Option<crate::git::commit_files::CommitAt>,
    /// Whether it is a conversation with an agent or the prompt to it.
    pub(crate) agent: Option<AgentPart>,
    /// The document whose git base a generated document shows beside it.
    pub(crate) base_of: Option<DocumentId>,
    pub(crate) inlays: Inlays,
    pub(crate) colors: ColorState,
    /// The language server's semantic tokens, moved with every edit.
    pub(crate) semantic: SemanticState,
    /// The language server's inlay hints, moved with every edit.
    pub(crate) hints: HintState,
    /// The language server's code lenses, moved with every edit.
    pub(crate) lenses: LensState,
    /// The symbols the breadcrumbs show, moved with every edit.
    pub(crate) symbols: SymbolCache,
}

impl Document {
    pub(crate) fn new(rope: Rope, path: Option<PathBuf>) -> Self {
        Self::from_file(FileText::new(rope), path)
    }

    pub(crate) fn from_file(file: FileText, path: Option<PathBuf>) -> Self {
        let rope = file.text;
        let kept = file.history.is_some();
        let history = file
            .history
            .unwrap_or_else(|| History::new(rope.len_chars()));
        let mut doc = Self {
            whole_file: fits_whole_file(rope.len_bytes()),
            line_ending: detect_line_ending(rope.slice(..)),
            indent_unit: IndentUnit::detect(rope.slice(..)),
            encoding: file.encoding,
            read_only: file.read_only,
            saved: Some(history.current()),
            history,
            undo_kept: None,
            shown: 0,
            syntax: None,
            line_spans: RefCell::default(),
            conceals: RefCell::default(),
            block_edges: RefCell::default(),
            parse_asked: None,
            server: None,
            synced: None,
            features: None,
            server_states: Vec::new(),
            diagnostics: Vec::new(),
            diagnostics_stamp: 0,
            language: None,
            left: None,
            git: GitState::default(),
            words: WordState::default(),
            generated: None,
            commit_file: None,
            agent: None,
            base_of: None,
            inlays: Inlays::default(),
            colors: ColorState::default(),
            semantic: SemanticState::default(),
            hints: HintState::default(),
            lenses: LensState::default(),
            symbols: SymbolCache::default(),
            rope,
            path,
            version: 0,
        };
        if kept {
            doc.note_undo_kept();
        }
        doc
    }

    #[must_use]
    pub const fn text(&self) -> &Rope {
        &self.rope
    }

    #[must_use]
    pub const fn history(&self) -> &History {
        &self.history
    }

    /// When `revision` was last edited, in the local time zone; `None`
    /// for the root.
    pub(crate) fn edit_time(&self, revision: Revision) -> Option<jiff::ZonedDateTime> {
        let at = self.history.edited_at(revision)?;
        let at = jiff::Timestamp::try_from(at).ok()?;
        Some(at.to_zoned_datetime(jiff::tz::TimeZone::system()))
    }

    fn undo_state(&self) -> UndoKept {
        UndoKept {
            version: self.version,
            saved: self.saved,
            path: self.path.clone(),
        }
    }

    /// The undo history as it is now is the kept one.
    pub(crate) fn note_undo_kept(&mut self) {
        self.undo_kept = Some(self.undo_state());
    }

    /// The undo history to keep: `None` without edits, without a file
    /// that holds one of its revisions, and when it is kept already.
    pub(crate) fn undo_to_keep(&self) -> Option<UndoSnapshot> {
        if self.history.revision_count() == 1
            || self.read_only.is_some()
            || self.undo_kept.as_ref() == Some(&self.undo_state())
        {
            return None;
        }
        Some(UndoSnapshot {
            path: self.path.clone()?,
            text: self.rope.clone(),
            history: self.history.clone(),
            saved: self.saved?,
        })
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The file name; a generated document's name; `[scratch]` without
    /// a path.
    #[must_use]
    pub fn name(&self) -> String {
        if let Some(name) = &self.generated {
            return name.clone();
        }
        self.path.as_deref().map_or_else(
            || SCRATCH.to_owned(),
            |path| {
                path.file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned()
            },
        )
    }

    /// Raised by every change to the text, starting at 0.
    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// Whether Glyph made the text: read-only, no path, never saved.
    #[must_use]
    pub const fn is_generated(&self) -> bool {
        self.generated.is_some()
    }

    /// Adds `text` to the end of a generated document.
    pub(crate) fn append_generated(&mut self, text: &str) {
        self.rope.insert(self.rope.len_chars(), text);
        self.line_spans.get_mut().clear();
        self.conceals.get_mut().clear();
        self.history = History::new(self.rope.len_chars());
        self.saved = Some(self.history.current());
        self.version += 1;
    }

    /// Changes a generated document's text, its tree and highlights with
    /// it.
    pub(crate) fn change_generated(&mut self, changes: &ChangeSet) {
        let before = self.before_edit();
        let applied = changes.apply(&mut self.rope);
        debug_assert!(applied.is_ok(), "{applied:?}");
        if applied.is_err() {
            return;
        }
        self.edited(before, changes);
        self.history = History::new(self.rope.len_chars());
        self.saved = Some(self.history.current());
        self.version += 1;
    }

    /// Set on open from the size then; editing does not change it.
    #[must_use]
    pub const fn whole_file_features(&self) -> bool {
        self.whole_file
    }

    /// From the first line break on open or reload, `Lf` without one;
    /// editing does not change it. Newline commands insert it.
    #[must_use]
    pub const fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    /// From the leading whitespace of the first lines on open or reload;
    /// editing does not change it. A new line inside a block gets one
    /// more of it.
    #[must_use]
    pub const fn indent_unit(&self) -> IndentUnit {
        self.indent_unit
    }

    #[must_use]
    pub const fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// `Some` when edits and saves are refused.
    #[must_use]
    pub const fn read_only(&self) -> Option<ReadOnly> {
        self.read_only
    }

    /// The grammar and tree; `None` for documents of no known language
    /// and without whole-file features.
    #[must_use]
    pub const fn syntax(&self) -> Option<&Syntax> {
        self.syntax.as_ref()
    }

    /// Starts over with `grammar`'s syntax unless the document has it
    /// already; nothing without whole-file features.
    pub(crate) fn set_grammar(&mut self, grammar: Option<Grammar>) {
        let grammar = grammar.filter(|_| self.whole_file);
        if self.syntax.as_ref().map(Syntax::grammar) != grammar {
            self.syntax = grammar.map(Syntax::new);
            self.line_spans.get_mut().clear();
            self.conceals.get_mut().clear();
            self.parse_asked = None;
        }
    }

    /// The diagnostics a language server gave last, moved with every
    /// edit since, sorted by start.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// The name of the document's language in `languages.toml`; `None`
    /// for a path of no language or no path.
    #[must_use]
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }

    /// Whether the document's language names a server, which was asked
    /// for; true before it runs and after it stopped.
    #[must_use]
    pub const fn has_language_server(&self) -> bool {
        self.server.is_some()
    }

    /// The text before an edit, for `edited`; `None` without syntax,
    /// git changes and kept block edges and not synced.
    pub(crate) fn before_edit(&self) -> Option<Rope> {
        (self.syntax.is_some()
            || self.synced.is_some()
            || self.git.compared.changes.is_some()
            || self.git.review.changes.is_some()
            || self.block_edges.borrow().holds())
        .then(|| self.rope.clone())
    }

    /// After `changes` turned `before` into the text, before the version
    /// is raised: moves the tree, the highlights, the block edges, the
    /// diagnostics, the inlays, the inlay hints, the code lenses, the
    /// semantic tokens, the symbols and the git changes, and queues the changes for the server.
    pub(crate) fn edited(&mut self, before: Option<Rope>, changes: &ChangeSet) {
        diagnostic::map_diagnostics(&mut self.diagnostics, changes);
        self.symbols.edited(changes);
        self.inlays.edited(changes);
        self.hints.edited(changes);
        self.lenses.edited(changes, before.as_ref(), &self.rope);
        self.colors
            .edited(changes, before.as_ref(), &self.rope, self.version);
        self.semantic.edited(changes, before.as_ref(), &self.rope);
        let Some(before) = before else {
            return;
        };
        for compared in [&mut self.git.compared, &mut self.git.review] {
            if let Some(git) = &mut compared.changes {
                git.map(changes, &before, &self.rope);
            }
        }
        let tree = self
            .syntax
            .as_ref()
            .and_then(|syntax| syntax.tree().map(Tree::id));
        if let Some(syntax) = &mut self.syntax {
            syntax.edit(&input_edits(changes, &before, syntax.tree()));
            self.line_spans
                .get_mut()
                .edited(changes, &before, &self.rope);
            self.conceals.get_mut().edited(changes, &before, &self.rope);
        }
        self.block_edges.get_mut().edited(
            &before,
            &self.rope,
            changes,
            self.syntax.as_ref(),
            self.version,
            tree,
        );
        if let Some(synced) = &mut self.synced {
            synced
                .pending
                .extend(sync::text_changes(changes, &before, synced.encoding));
        }
    }

    /// Whether the text differs from the revision last opened, saved or
    /// reloaded; always true once the file was deleted on disk. Never for
    /// the prompt to an agent, which is sent, not saved.
    #[must_use]
    pub fn is_modified(&self) -> bool {
        !self.is_agent_prompt() && self.saved != Some(self.history.current())
    }

    /// Whether it is the prompt to an agent, which goes with its
    /// conversation and has no tab.
    #[must_use]
    pub(crate) const fn is_agent_prompt(&self) -> bool {
        matches!(self.agent, Some(AgentPart::Prompt(_)))
    }
}

pub(crate) fn detect_line_ending(text: RopeSlice<'_>) -> LineEnding {
    if text.len_lines() < 2 {
        return LineEnding::Lf;
    }
    let end = text.line_to_char(1);
    if end >= 2 && text.char(end - 2) == '\r' && text.char(end - 1) == '\n' {
        LineEnding::Crlf
    } else {
        LineEnding::Lf
    }
}

pub(crate) const fn fits_whole_file(len_bytes: usize) -> bool {
    len_bytes <= WHOLE_FILE_LIMIT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_file_limit_is_inclusive() {
        assert!(fits_whole_file(0));
        assert!(fits_whole_file(268_435_456));
        assert!(!fits_whole_file(268_435_457));
    }

    #[test]
    fn new_document_starts_at_version_zero() {
        let doc = Document::new(Rope::from_str("abc"), Some(PathBuf::from("a.txt")));
        assert_eq!(doc.text(), "abc");
        assert_eq!(doc.version(), 0);
        assert_eq!(doc.path(), Some(Path::new("a.txt")));
        assert_eq!(doc.name(), "a.txt");
        assert_eq!(Document::new(Rope::new(), None).name(), "[scratch]");
        let dir = Document::new(Rope::new(), Some(PathBuf::from("/")));
        assert_eq!(dir.name(), "/");
        assert!(doc.whole_file_features());
        assert!(doc.history().at_root());
        assert_eq!(doc.line_ending(), LineEnding::Lf);
        assert_eq!(doc.encoding(), Encoding::Utf8);
        assert_eq!(doc.read_only(), None);
        assert!(!doc.is_modified());
    }

    #[test]
    fn file_text_sets_encoding_and_read_only() {
        let file = FileText {
            text: Rope::from_str("a\r\n"),
            encoding: Encoding::Utf8Bom,
            read_only: Some(ReadOnly::Binary),
            history: None,
        };
        let doc = Document::from_file(file, None);
        assert_eq!(doc.encoding(), Encoding::Utf8Bom);
        assert_eq!(doc.read_only(), Some(ReadOnly::Binary));
        assert_eq!(doc.line_ending(), LineEnding::Crlf);
        assert_eq!(doc.text(), "a\r\n");
        assert!(!doc.is_modified());
    }

    #[test]
    fn syntax_needs_whole_file_features() {
        let mut doc = Document::new(Rope::new(), None);
        doc.set_grammar(Some(Grammar::Rust));
        assert_eq!(doc.syntax().map(Syntax::grammar), Some(Grammar::Rust));
        doc.parse_asked = Some(0);
        doc.set_grammar(Some(Grammar::Rust));
        assert_eq!(doc.parse_asked, Some(0));
        doc.set_grammar(Some(Grammar::Json));
        assert_eq!(doc.parse_asked, None);
        doc.whole_file = false;
        doc.set_grammar(Some(Grammar::Rust));
        assert!(doc.syntax().is_none());
        assert!(doc.before_edit().is_none());
    }

    #[test]
    fn names_and_strings() {
        assert_eq!(LineEnding::Lf.as_str(), "\n");
        assert_eq!(LineEnding::Crlf.as_str(), "\r\n");
        assert_eq!(Encoding::Utf8.name(), "UTF-8");
        assert_eq!(Encoding::Utf8Bom.name(), "UTF-8 BOM");
        assert_eq!(ReadOnly::InvalidUtf8.reason(), "invalid UTF-8");
        assert_eq!(ReadOnly::Binary.reason(), "binary");
        assert_eq!(ReadOnly::Hex.reason(), "hex view");
    }

    #[test]
    fn line_ending_comes_from_the_first_break() {
        for (text, expected) in [
            ("", LineEnding::Lf),
            ("abc", LineEnding::Lf),
            ("a\nb\n", LineEnding::Lf),
            ("a\r\nb\r\n", LineEnding::Crlf),
            ("\r\n", LineEnding::Crlf),
            ("a\r\nb\nc\n", LineEnding::Crlf),
            ("a\nb\r\n", LineEnding::Lf),
            ("a\rb\r\n", LineEnding::Lf),
        ] {
            let doc = Document::new(Rope::from_str(text), None);
            assert_eq!(doc.line_ending(), expected, "{text:?}");
        }
        assert_eq!(LineEnding::Lf.name(), "LF");
        assert_eq!(LineEnding::Crlf.name(), "CRLF");
    }

    #[test]
    fn text_added_to_a_generated_document_raises_its_version() {
        let mut doc = Document::new(Rope::from_str("a\n"), None);
        doc.append_generated("b\n");
        assert_eq!(doc.text(), "a\nb\n");
        assert_eq!(doc.version(), 1);
        doc.append_generated("c\n");
        assert_eq!(doc.version(), 2);
    }

    #[test]
    fn the_text_before_an_edit_is_kept_for_each_that_needs_it() {
        let doc = || Document::new(Rope::from_str("a"), None);
        assert_eq!(doc().before_edit(), None);
        let mut parsed = doc();
        parsed.set_grammar(Some(Grammar::Rust));
        assert!(parsed.before_edit().is_some());
        let mut synced = doc();
        synced.synced = Some(Synced {
            encoding: glyph_core::position::Encoding::Utf16,
            pending: Vec::new(),
        });
        assert!(synced.before_edit().is_some());
        let mut changed = doc();
        changed.git.compared.changes = Some(crate::git::diff::Changes {
            hunks: Vec::new(),
            unstaged: Vec::new(),
            staged: Vec::new(),
            version: 0,
        });
        assert!(changed.before_edit().is_some());
        let mut reviewed = doc();
        reviewed.git.review.changes = changed.git.compared.changes;
        assert!(reviewed.before_edit().is_some());
    }
}
