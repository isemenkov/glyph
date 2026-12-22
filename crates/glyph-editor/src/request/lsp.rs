use std::ops::Range;
use std::path::PathBuf;

use glyph_config::Language;
use glyph_core::Rope;
use glyph_core::position::LineCol;

use crate::document::DocumentId;
use crate::lsp::format::FormatSource;
use crate::lsp::hierarchy::{HierarchyItem, HierarchyKind, HierarchyView};
use crate::navigate::GotoKind;
use crate::popup::{CompletionTrigger, SignatureTrigger};
use crate::sync::TextChange;

/// What a document's language servers are told and asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LspRequest {
    /// The document at `path` wants `language`'s server; once it runs,
    /// `Editor::sync` starts the changes.
    LanguageServer {
        document: DocumentId,
        path: PathBuf,
        language: Box<Language>,
    },
    /// The edits since the last `DidChange`, in order; `text` is the
    /// document's text at `version`, after them.
    DidChange {
        document: DocumentId,
        version: u64,
        changes: Vec<TextChange>,
        text: Rope,
    },
    DidSave {
        document: DocumentId,
    },
    /// The document closed, or its path or language changed.
    DidClose {
        document: DocumentId,
    },
    /// Start the document's server again, crashed or not.
    RestartLanguageServer {
        document: DocumentId,
    },
    /// The command `command`, which the binary registered, ran with
    /// `document` in the focused view; the binary carries it out.
    Run {
        command: &'static str,
        document: DocumentId,
    },
    /// Hover at `position`, in code units of the synced encoding, in
    /// `text`, the document's text at `version`; the answer goes to
    /// `Editor::hover_result` with `seq`. A newer request of the same
    /// kind replaces this one.
    Hover {
        document: DocumentId,
        version: u64,
        seq: u64,
        position: LineCol,
        text: Rope,
    },
    /// Completion as `Hover`; ranges in the answer are chars of `text`.
    /// The answer goes to `Editor::completion_result`.
    Completion {
        document: DocumentId,
        version: u64,
        seq: u64,
        position: LineCol,
        text: Rope,
        trigger: CompletionTrigger,
    },
    /// The detail and documentation of item `item` of the completion
    /// answer `list`; the answer goes to `Editor::resolve_result`.
    Resolve {
        document: DocumentId,
        seq: u64,
        list: u64,
        item: usize,
    },
    /// Signature help as `Hover`; `retrigger` while help is shown, which
    /// the server gets back. The answer goes to `Editor::signature_result`.
    SignatureHelp {
        document: DocumentId,
        version: u64,
        seq: u64,
        position: LineCol,
        text: Rope,
        trigger: SignatureTrigger,
        retrigger: bool,
    },
    /// `textDocument/documentSymbol` for `document`, its changes sent
    /// first; the answer goes to `Editor::document_symbols_result` with
    /// `seq`, its ranges in chars of the text the request was made on.
    DocumentSymbols {
        document: DocumentId,
        seq: u64,
    },
    /// `textDocument/documentColor` for `document`, its changes sent
    /// first; the answer goes to `Editor::document_colors_result` with
    /// `seq`, its colors' starts in chars of `text`.
    DocumentColors {
        document: DocumentId,
        seq: u64,
        text: Rope,
    },
    /// The semantic tokens of `document`, its changes sent first; the
    /// answer goes to `Editor::semantic_tokens_result` with `seq`, in
    /// chars of `text`.
    SemanticTokens {
        document: DocumentId,
        seq: u64,
        text: Rope,
    },
    /// The inlay hints on `lines` of `document`, its changes sent first;
    /// the answer goes to `Editor::inlay_hints_result` with `seq`, in
    /// chars of `text`.
    InlayHints {
        document: DocumentId,
        seq: u64,
        lines: Range<usize>,
        text: Rope,
    },
    /// The code lenses of `document`, its changes sent first; the answer
    /// goes to `Editor::code_lenses_result` with `seq`, in chars of
    /// `text`.
    CodeLenses {
        document: DocumentId,
        seq: u64,
        text: Rope,
    },
    /// Resolve `lenses` of the answer `seq`, each by its place in it; the
    /// answers go to `Editor::code_lens_resolved`.
    ResolveCodeLenses {
        document: DocumentId,
        seq: u64,
        lenses: Vec<usize>,
    },
    /// Run the command of lens `index` of the answer `seq`.
    RunCodeLens {
        document: DocumentId,
        seq: u64,
        index: usize,
    },
    /// `workspace/symbol` for `query` through `document`'s server; the
    /// answer goes to `Editor::workspace_symbols_result` with `seq`, its
    /// places read as go-to locations are.
    WorkspaceSymbols {
        document: DocumentId,
        seq: u64,
        query: String,
    },
    /// Go to or list `kind` at `position` as `Hover` asks; the answer
    /// goes to `Editor::goto_result` with `seq`.
    Goto {
        document: DocumentId,
        version: u64,
        seq: u64,
        kind: GotoKind,
        position: LineCol,
    },
    /// The symbols at `position`, as `Hover` asks, to start `kind`'s
    /// tree from; the answer goes to `Editor::hierarchy_result` with
    /// `seq`.
    PrepareHierarchy {
        document: DocumentId,
        version: u64,
        seq: u64,
        kind: HierarchyKind,
        position: LineCol,
    },
    /// What `view` lists under `item`, asked of the server that wrote
    /// it; the answer goes to `Editor::hierarchy_result` with `seq`.
    HierarchyLevel {
        document: DocumentId,
        seq: u64,
        view: HierarchyView,
        item: HierarchyItem,
    },
    /// `textDocument/prepareRename` as `Hover` asks; the answer goes to
    /// `Editor::prepare_rename_result`, its range in chars of the
    /// document's text at `version`.
    PrepareRename {
        document: DocumentId,
        version: u64,
        seq: u64,
        position: LineCol,
    },
    /// The answer goes to `Editor::rename_result`.
    Rename {
        document: DocumentId,
        version: u64,
        seq: u64,
        position: LineCol,
        new_name: String,
    },
    /// The code actions for `start..end`; the answer goes to
    /// `Editor::code_actions_result`.
    CodeActions {
        document: DocumentId,
        version: u64,
        seq: u64,
        start: LineCol,
        end: LineCol,
    },
    /// Run action `index` of the list `seq`: its edit goes to
    /// `Editor::action_edit`, then its command runs.
    ChooseAction {
        document: DocumentId,
        seq: u64,
        index: usize,
    },
    /// `text`, the document's text at `version`, formatted by `source`;
    /// the answer, a change from `text`, goes to `Editor::format_result`.
    Format {
        document: DocumentId,
        version: u64,
        seq: u64,
        text: Rope,
        source: FormatSource,
    },
    /// The workspace edit given `token` was applied, or refused for the
    /// reason given.
    EditDone {
        token: u64,
        result: Result<(), String>,
    },
    /// Ask the language servers whose filters match about the renames of
    /// batch `op`, as `(from, to)`; their edits go to
    /// `Editor::will_rename_result`, without the servers that did not
    /// answer in time.
    WillRenameFiles {
        op: u64,
        files: Vec<(PathBuf, PathBuf)>,
    },
}
