use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use glyph_config::Color;
use glyph_core::position::Encoding;
use glyph_core::{ChangeSet, Rope};
use glyph_editor::lsp::signature::SignatureHelp;
use glyph_editor::lsp::symbols::{SymbolNode, WorkspaceSymbolRow};
use glyph_editor::{
    ActionRow, CompletionItem, Doc as PopupDoc, DocumentId, Editor, FileEdit, InlayHint,
    Location as NavLocation, LspEdit, Prepared, SemanticToken, ServerFailure, WHOLE_FILE_LIMIT,
    WorkspaceEdit as EditorEdit,
};
use glyph_lsp::protocol::{self, CodeActionItem, CodeLensItem, DocumentChange, RawJson};
use glyph_lsp::{Client, Event, Position, RequestId};
use log::{debug, warn};

use super::convert::{
    char_at, completion_item, doc_of, document_colors, documentation, formatted, inlay_hint,
    line_col, nav_location, semantic_tokens, signature_help, symbol_node,
};
use super::documents::Follow;
use super::fault::{Fault, Why};
use super::gather::{Kind, Parts, Route, SLOTS, Waiting, route_of};
use super::hierarchy::{self, HierarchyPlace};
use super::lenses;
use super::requests::{Command, FILE_RENAME};
use super::servers::{ServerKey, State};
use super::{Lsp, LspDone, component};
use crate::activity::Part;
use crate::workers::Workers;

/// A server's answer to a popup request, its ranges in chars of the text
/// the request was made on.
#[derive(Debug)]
pub(crate) enum Answer {
    Hover {
        document: DocumentId,
        seq: u64,
        result: Result<Option<PopupDoc>, Fault>,
    },
    /// Whether the list is incomplete, and its items.
    Completion {
        document: DocumentId,
        seq: u64,
        result: Result<(bool, Vec<CompletionItem>), Fault>,
    },
    /// The item's detail and documentation.
    Resolved {
        document: DocumentId,
        seq: u64,
        result: Result<(Option<String>, Option<PopupDoc>), Fault>,
    },
    Signature {
        document: DocumentId,
        seq: u64,
        result: Result<Option<SignatureHelp>, Fault>,
    },
    Locations {
        seq: u64,
        result: Result<Vec<protocol::Location>, Fault>,
    },
    /// The outline's symbols in chars of the text asked on.
    DocumentSymbols {
        seq: u64,
        result: Result<Vec<SymbolNode>, Fault>,
    },
    WorkspaceSymbols {
        seq: u64,
        result: Result<Vec<protocol::WorkspaceSymbol>, Fault>,
    },
    /// The symbols a hierarchy starts from, or one level of it.
    Hierarchy {
        seq: u64,
        result: Result<Vec<HierarchyPlace>, Fault>,
    },
    /// Each color's start in chars of the text asked on.
    DocumentColors {
        document: DocumentId,
        seq: u64,
        result: Result<Vec<(usize, Color)>, Fault>,
    },
    /// The tokens in chars of the text asked on.
    SemanticTokens {
        document: DocumentId,
        seq: u64,
        result: Result<Vec<SemanticToken>, Fault>,
    },
    /// The hints in chars of the text asked on.
    InlayHints {
        document: DocumentId,
        seq: u64,
        result: Result<Vec<InlayHint>, Fault>,
    },
    /// The lenses, each with its start in chars of the text asked on.
    CodeLenses {
        document: DocumentId,
        seq: u64,
        result: Result<Vec<(usize, CodeLensItem)>, Fault>,
    },
    /// The command of a lens; `None` when it got none.
    LensResolved {
        document: DocumentId,
        seq: u64,
        result: Result<Option<protocol::Command>, Fault>,
    },
    Prepared {
        seq: u64,
        result: Result<Option<Prepared>, Fault>,
    },
    Renamed {
        seq: u64,
        result: Result<Option<protocol::WorkspaceEdit>, Fault>,
    },
    Actions {
        seq: u64,
        result: Result<Vec<ActionRow>, Fault>,
    },
    /// The chosen code action's edit and command, resolved.
    Chosen {
        seq: u64,
        result: Result<(Option<protocol::WorkspaceEdit>, Option<protocol::Command>), Fault>,
    },
    Executed {
        result: Result<(), Fault>,
    },
    Formatted {
        document: DocumentId,
        seq: u64,
        result: Result<ChangeSet, Fault>,
    },
    /// `None` when the server has no edit or no file was for it.
    WillRenamed {
        op: u64,
        result: Result<Option<protocol::WorkspaceEdit>, Fault>,
    },
    /// The TypeScript server's answer to Volar's request `id`, or why it
    /// has none.
    Tsserver {
        volar: ServerKey,
        id: RawJson,
        result: Result<Option<RawJson>, Why>,
    },
    /// The answer to a request of the server's own, as it wrote it.
    Raw {
        seq: u64,
        result: Result<RawJson, Fault>,
    },
}

impl Answer {
    /// The answer to a request of `kind` that has none.
    pub(super) fn failed(kind: Kind, document: DocumentId, seq: u64, fault: Fault) -> Self {
        match kind {
            Kind::Hover => Self::Hover {
                document,
                seq,
                result: Err(fault),
            },
            Kind::Completion => Self::Completion {
                document,
                seq,
                result: Err(fault),
            },
            Kind::Resolve => Self::Resolved {
                document,
                seq,
                result: Err(fault),
            },
            Kind::Signature => Self::Signature {
                document,
                seq,
                result: Err(fault),
            },
            Kind::Navigate => Self::Locations {
                seq,
                result: Err(fault),
            },
            Kind::PrepareRename => Self::Prepared {
                seq,
                result: Err(fault),
            },
            Kind::Rename => Self::Renamed {
                seq,
                result: Err(fault),
            },
            Kind::Actions => Self::Actions {
                seq,
                result: Err(fault),
            },
            Kind::ResolveAction => Self::Chosen {
                seq,
                result: Err(fault),
            },
            Kind::Execute | Kind::ExecuteLens => Self::Executed { result: Err(fault) },
            Kind::Format => Self::Formatted {
                document,
                seq,
                result: Err(fault),
            },
            Kind::DocumentSymbols => Self::DocumentSymbols {
                seq,
                result: Err(fault),
            },
            Kind::WorkspaceSymbols => Self::WorkspaceSymbols {
                seq,
                result: Err(fault),
            },
            Kind::Hierarchy | Kind::HierarchyLevel => Self::Hierarchy {
                seq,
                result: Err(fault),
            },
            Kind::DocumentColors => Self::DocumentColors {
                document,
                seq,
                result: Err(fault),
            },
            Kind::SemanticTokens => Self::SemanticTokens {
                document,
                seq,
                result: Err(fault),
            },
            Kind::InlayHints => Self::InlayHints {
                document,
                seq,
                result: Err(fault),
            },
            Kind::CodeLenses => Self::CodeLenses {
                document,
                seq,
                result: Err(fault),
            },
            Kind::ResolveLens => Self::LensResolved {
                document,
                seq,
                result: Err(fault),
            },
            Kind::Raw => Self::Raw {
                seq,
                result: Err(fault),
            },
        }
    }

    /// The answer to a command a server ended before taking; `None` for
    /// one without an answer.
    pub(super) fn ended(command: Command) -> Option<Self> {
        let (kind, document, seq) = match command {
            Command::Hover { document, seq, .. } => (Kind::Hover, document, seq),
            Command::Completion { document, seq, .. } => (Kind::Completion, document, seq),
            Command::Resolve { document, seq, .. } => (Kind::Resolve, document, seq),
            Command::Signature { document, seq, .. } => (Kind::Signature, document, seq),
            Command::Goto { document, seq, .. } => (Kind::Navigate, document, seq),
            Command::DocumentSymbols { document, seq, .. } => {
                (Kind::DocumentSymbols, document, seq)
            }
            Command::WorkspaceSymbols { document, seq, .. } => {
                (Kind::WorkspaceSymbols, document, seq)
            }
            Command::PrepareHierarchy { document, seq, .. } => (Kind::Hierarchy, document, seq),
            Command::HierarchyLevel { document, seq, .. } => (Kind::HierarchyLevel, document, seq),
            Command::DocumentColors { document, seq, .. } => (Kind::DocumentColors, document, seq),
            Command::SemanticTokens { document, seq, .. } => (Kind::SemanticTokens, document, seq),
            Command::InlayHints { document, seq, .. } => (Kind::InlayHints, document, seq),
            Command::CodeLenses { document, seq, .. } => (Kind::CodeLenses, document, seq),
            Command::ResolveLens { document, seq, .. } => (Kind::ResolveLens, document, seq),
            Command::PrepareRename { document, seq, .. } => (Kind::PrepareRename, document, seq),
            Command::Rename { document, seq, .. } => (Kind::Rename, document, seq),
            Command::CodeActions { document, seq, .. } => (Kind::Actions, document, seq),
            Command::ChooseAction { document, seq, .. } => (Kind::ResolveAction, document, seq),
            Command::Execute { document, kind, .. } => (kind, document, 0),
            Command::Format { document, seq, .. } => (Kind::Format, document, seq),
            Command::Raw { document, seq, .. } => (Kind::Raw, document, seq),
            Command::WillRename { op, .. } => {
                return Some(Self::WillRenamed {
                    op,
                    result: Err(Fault::new(FILE_RENAME, Why::Ended)),
                });
            }
            Command::Tsserver { volar, id, .. } => {
                return Some(Self::Tsserver {
                    volar,
                    id,
                    result: Err(Why::Ended),
                });
            }
            Command::Open { .. }
            | Command::Change { .. }
            | Command::ChangeFull { .. }
            | Command::Save { .. }
            | Command::Close { .. }
            | Command::AnswerApplyEdit { .. }
            | Command::FileOps { .. }
            | Command::TsserverResponse { .. }
            | Command::Shutdown => return None,
        };
        let fault = Fault::new(kind.what(), Why::Ended);
        Some(Self::failed(kind, document, seq, fault))
    }

    pub(super) fn fault_mut(&mut self) -> Option<&mut Fault> {
        match self {
            Self::Hover { result, .. } => result.as_mut().err(),
            Self::Completion { result, .. } => result.as_mut().err(),
            Self::Resolved { result, .. } => result.as_mut().err(),
            Self::Signature { result, .. } => result.as_mut().err(),
            Self::Locations { result, .. } => result.as_mut().err(),
            Self::DocumentSymbols { result, .. } => result.as_mut().err(),
            Self::WorkspaceSymbols { result, .. } => result.as_mut().err(),
            Self::Hierarchy { result, .. } => result.as_mut().err(),
            Self::DocumentColors { result, .. } => result.as_mut().err(),
            Self::SemanticTokens { result, .. } => result.as_mut().err(),
            Self::InlayHints { result, .. } => result.as_mut().err(),
            Self::CodeLenses { result, .. } => result.as_mut().err(),
            Self::LensResolved { result, .. } => result.as_mut().err(),
            Self::Prepared { result, .. } => result.as_mut().err(),
            Self::Renamed { result, .. } | Self::WillRenamed { result, .. } => {
                result.as_mut().err()
            }
            Self::Actions { result, .. } => result.as_mut().err(),
            Self::Chosen { result, .. } => result.as_mut().err(),
            Self::Executed { result } => result.as_mut().err(),
            Self::Formatted { result, .. } => result.as_mut().err(),
            Self::Raw { result, .. } => result.as_mut().err(),
            Self::Tsserver { .. } => None,
        }
    }

    pub(super) const fn is_failed(&self) -> bool {
        match self {
            Self::Hover { result, .. } => result.is_err(),
            Self::Completion { result, .. } => result.is_err(),
            Self::Signature { result, .. } => result.is_err(),
            Self::Locations { result, .. } => result.is_err(),
            Self::DocumentSymbols { result, .. } => result.is_err(),
            Self::WorkspaceSymbols { result, .. } => result.is_err(),
            Self::Hierarchy { result, .. } => result.is_err(),
            Self::DocumentColors { result, .. } => result.is_err(),
            Self::SemanticTokens { result, .. } => result.is_err(),
            Self::InlayHints { result, .. } => result.is_err(),
            Self::CodeLenses { result, .. } => result.is_err(),
            Self::Prepared { result, .. } => result.is_err(),
            Self::Renamed { result, .. } => result.is_err(),
            Self::Actions { result, .. } => result.is_err(),
            _ => false,
        }
    }
}

/// The answer to a request for a document's colors, semantic tokens,
/// inlay hints or code lenses, made on `text`.
fn document_answer(
    kind: Kind,
    event: Event,
    document: DocumentId,
    seq: u64,
    text: &Rope,
    encoding: Encoding,
) -> Answer {
    if let (Kind::CodeLenses, Event::CodeLenses { lenses, .. }) = (kind, &event) {
        return Answer::CodeLenses {
            document,
            seq,
            result: Ok(lenses::placed(text, lenses, encoding)),
        };
    }
    let text = text.slice(..);
    match (kind, event) {
        (Kind::DocumentColors, Event::DocumentColors { colors, .. }) => Answer::DocumentColors {
            document,
            seq,
            result: Ok(document_colors(text, &colors, encoding)),
        },
        (Kind::SemanticTokens, Event::SemanticTokens { legend, tokens, .. }) => {
            Answer::SemanticTokens {
                document,
                seq,
                result: Ok(semantic_tokens(text, &legend, &tokens, encoding)),
            }
        }
        (Kind::InlayHints, Event::InlayHints { hints, .. }) => Answer::InlayHints {
            document,
            seq,
            result: Ok(hints
                .iter()
                .map(|hint| inlay_hint(text, hint, encoding))
                .collect()),
        },
        _ => Answer::failed(kind, document, seq, unexpected(kind.what())),
    }
}

/// A document's colors, semantic tokens or inlay hints handed to the
/// editor; a failed request keeps the ones shown.
fn document_result(editor: &mut Editor, answer: Answer) {
    match answer {
        Answer::DocumentColors {
            document,
            seq,
            result: Ok(colors),
        } => editor.document_colors_result(document, seq, colors),
        Answer::SemanticTokens {
            document,
            seq,
            result: Ok(tokens),
        } => editor.semantic_tokens_result(document, seq, tokens),
        Answer::InlayHints {
            document,
            seq,
            result,
        } => editor.inlay_hints_result(document, seq, result.ok()),
        _ => {}
    }
}

/// The path as messages show it: under the project root relative to it.
fn shown(editor: &Editor, path: &Path) -> String {
    path.strip_prefix(editor.project_root())
        .unwrap_or(path)
        .display()
        .to_string()
}

/// `found` with the `closed` places filled from their files, each read
/// once; a file that does not exist drops its places, one that cannot
/// be read or is too large for whole-file features gives them by line
/// alone.
fn read_locations(
    found: Vec<Option<NavLocation>>,
    closed: Vec<(usize, PathBuf, glyph_lsp::Range)>,
    encoding: Encoding,
) -> Vec<NavLocation> {
    read_places(found, closed, encoding)
        .into_iter()
        .flatten()
        .collect()
}

/// As `read_locations`, each place kept at its index.
pub(super) fn read_places(
    mut found: Vec<Option<NavLocation>>,
    closed: Vec<(usize, PathBuf, glyph_lsp::Range)>,
    encoding: Encoding,
) -> Vec<Option<NavLocation>> {
    let mut read: BTreeMap<PathBuf, Option<Option<Rope>>> = BTreeMap::new();
    for (at, path, range) in closed {
        let text = read.entry(path.clone()).or_insert_with(|| {
            match crate::files::file::read(&path, crate::files::file::ReadAs::Text) {
                Ok(loaded) => {
                    Some(Some(loaded.file.text).filter(|text| text.len_bytes() <= WHOLE_FILE_LIMIT))
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => None,
                Err(_) => Some(None),
            }
        });
        let Some(text) = text.as_ref() else {
            continue;
        };
        if let Some(slot) = found.get_mut(at) {
            *slot = Some(match text {
                Some(text) => nav_location(path, None, text, range, encoding),
                None => NavLocation::line_only(path, range.start.line as usize),
            });
        }
    }
    found
}

/// A popup answer of the server `name` handed to the editor.
fn answered(editor: &mut Editor, name: &str, answer: Answer) {
    match answer {
        Answer::Hover {
            document,
            seq,
            result,
        } => {
            match result {
                Ok(contents) => editor.hover_result(document, seq, contents),
                Err(fault) => editor.hover_failed(document, seq, fault.shown(name)),
            };
        }
        Answer::Completion {
            document,
            seq,
            result,
        } => {
            let now = Instant::now();
            match result {
                Ok((incomplete, items)) => {
                    editor.completion_result(document, seq, incomplete, items, now)
                }
                Err(fault) => editor.completion_failed(document, seq, fault.shown(name), now),
            };
        }
        Answer::Resolved {
            document,
            seq,
            result,
        } => {
            let (detail, documentation) = result.unwrap_or_default();
            editor.resolve_result(document, seq, detail, documentation);
        }
        Answer::Signature {
            document,
            seq,
            result,
        } => {
            match result {
                Ok(help) => editor.signature_result(document, seq, help),
                Err(fault) => editor.signature_failed(document, seq, fault.shown(name)),
            };
        }
        _ => {}
    }
}

/// A format asked as one request per range, its edits gathered until
/// every range is answered.
#[derive(Debug)]
pub(super) struct FormatGroup {
    pub(super) document: DocumentId,
    pub(super) text: Rope,
    pub(super) left: usize,
    pub(super) edits: Vec<protocol::TextEdit>,
    pub(super) failed: Option<Fault>,
}

/// A server task's requests: the newest of each kind that replaces
/// older ones, the last completion list for resolving its items, the
/// help shown last, the code actions listed last and each document's
/// diagnostics as the server published them.
#[derive(Debug, Default)]
pub(super) struct Asked {
    waiting: BTreeMap<RequestId, Waiting>,
    latest: [Option<RequestId>; SLOTS],
    pub(super) list: Option<(u64, Vec<protocol::CompletionItem>)>,
    pub(super) help: Option<protocol::SignatureHelp>,
    pub(super) actions: Option<(u64, Vec<CodeActionItem>)>,
    pub(super) diagnostics: BTreeMap<String, Vec<(glyph_lsp::Range, RawJson)>>,
    pub(super) formats: BTreeMap<u64, FormatGroup>,
    /// `willRenameFiles` requests and the batch each is for.
    pub(super) renames: BTreeMap<RequestId, u64>,
    /// The color request waiting for each document; a newer one replaces
    /// it.
    colors: BTreeMap<DocumentId, RequestId>,
    /// The semantic tokens request waiting for each document, likewise.
    semantic: BTreeMap<DocumentId, RequestId>,
    /// The inlay hints request waiting for each document, likewise.
    hints: BTreeMap<DocumentId, RequestId>,
    /// The code lenses request waiting for each document, likewise.
    lenses: BTreeMap<DocumentId, RequestId>,
    /// Volar's requests run here: the Volar server and its request id.
    pub(super) tsserver: BTreeMap<RequestId, (ServerKey, RawJson)>,
    /// What shows for the command being carried out.
    pub(super) shown: Option<Arc<Part>>,
}

impl Asked {
    /// Remembers a new request of its kind, cancelling the one it
    /// replaces if still unanswered.
    pub(super) fn sent(
        &mut self,
        client: &mut Client,
        id: Option<RequestId>,
        mut waiting: Waiting,
    ) {
        waiting.shown.clone_from(&self.shown);
        if let Some(slot) = waiting.kind.slot()
            && let Some(old) = self.latest[slot].take()
            && self.waiting.remove(&old).is_some()
        {
            client.cancel(old);
        }
        if let Some(id) = id {
            if let Some(slot) = waiting.kind.slot() {
                self.latest[slot] = Some(id);
            }
            self.waiting.insert(id, waiting);
        }
    }

    /// The published diagnostics of `uri` overlapping `range`.
    pub(super) fn diagnostics_at(&self, uri: &str, range: glyph_lsp::Range) -> Vec<RawJson> {
        self.diagnostics
            .get(uri)
            .into_iter()
            .flatten()
            .filter(|(at, _)| at.start <= range.end && range.start <= at.end)
            .map(|(_, raw)| raw.clone())
            .collect()
    }

    /// The editor's answer to a request answered in `event`; the event
    /// back when it is not an answer.
    #[allow(clippy::result_large_err)]
    pub(super) fn answer(
        &mut self,
        event: Event,
        encoding: Encoding,
        name: &str,
    ) -> Result<Option<Answer>, Event> {
        if let Event::TsserverAnswer { id, result } = event {
            return Ok(self
                .tsserver
                .remove(&id)
                .map(|(volar, id)| Answer::Tsserver {
                    volar,
                    id,
                    result: result.map_err(Why::Failed),
                }));
        }
        match &event {
            Event::WillRename { id, .. } | Event::RequestFailed { id, .. }
                if self.renames.contains_key(id) =>
            {
                let op = self.renames.remove(id).unwrap_or_default();
                let result = match event {
                    Event::WillRename { edit, .. } => Ok(edit),
                    Event::RequestFailed {
                        failure, message, ..
                    } => Err(Fault::answered(FILE_RENAME, failure, message)),
                    _ => Ok(None),
                };
                return Ok(Some(Answer::WillRenamed { op, result }));
            }
            _ => {}
        }
        let id = match &event {
            Event::Hover { id, .. }
            | Event::Completion { id, .. }
            | Event::Resolved { id, .. }
            | Event::SignatureHelp { id, .. }
            | Event::Locations { id, .. }
            | Event::PrepareRename { id, .. }
            | Event::Rename { id, .. }
            | Event::CodeActions { id, .. }
            | Event::ResolvedAction { id, .. }
            | Event::Executed { id }
            | Event::Formatting { id, .. }
            | Event::DocumentSymbols { id, .. }
            | Event::WorkspaceSymbols { id, .. }
            | Event::Hierarchy { id, .. }
            | Event::DocumentColors { id, .. }
            | Event::SemanticTokens { id, .. }
            | Event::InlayHints { id, .. }
            | Event::CodeLenses { id, .. }
            | Event::ResolvedLens { id, .. }
            | Event::Answered { id, .. }
            | Event::RequestFailed { id, .. } => *id,
            _ => return Err(event),
        };
        let Some(waiting) = self.waiting.remove(&id) else {
            return Ok(None);
        };
        if let Some(slot) = waiting.kind.slot()
            && self.latest[slot] == Some(id)
        {
            self.latest[slot] = None;
        }
        if let Some(latest) = self.per_document(waiting.kind)
            && latest.get(&waiting.document) == Some(&id)
        {
            latest.remove(&waiting.document);
        }
        if let Event::RequestFailed {
            failure, message, ..
        } = event
        {
            let fault = Fault::answered(waiting.what, failure, message);
            match &fault.why {
                Why::Failed(message) => {
                    warn!(target: "glyph::lsp", "{name}: {} failed: {message}", fault.what);
                }
                _ => debug!(target: "glyph::lsp", "{}", fault.line(name)),
            }
            return Ok(self.failed(&waiting, fault));
        }
        if waiting.kind.popup() {
            return Ok(Some(self.popup_answer(waiting, event, encoding)));
        }
        Ok(self.edit_answer(waiting, event, encoding))
    }

    /// The answer to a request that has none; `None` while a format waits
    /// for more ranges.
    fn failed(&mut self, waiting: &Waiting, fault: Fault) -> Option<Answer> {
        let &Waiting {
            kind,
            seq,
            document,
            ..
        } = waiting;
        if kind == Kind::Format {
            return self.format_answer(seq, Err(fault), Encoding::Utf16);
        }
        Some(Answer::failed(kind, document, seq, fault))
    }

    /// The answers to everything still waiting as the server ends.
    pub(super) fn end(&mut self) -> Vec<Answer> {
        self.latest = [None; SLOTS];
        self.colors.clear();
        self.semantic.clear();
        self.hints.clear();
        self.lenses.clear();
        let waiting = std::mem::take(&mut self.waiting);
        let mut answers: Vec<Answer> = waiting
            .into_values()
            .filter_map(|waiting| {
                let fault = Fault::new(waiting.what, Why::Ended);
                self.failed(&waiting, fault)
            })
            .collect();
        let renames = std::mem::take(&mut self.renames);
        answers.extend(renames.into_values().map(|op| Answer::WillRenamed {
            op,
            result: Err(Fault::new(FILE_RENAME, Why::Ended)),
        }));
        let tsserver = std::mem::take(&mut self.tsserver);
        answers.extend(tsserver.into_values().map(|(volar, id)| Answer::Tsserver {
            volar,
            id,
            result: Err(Why::Ended),
        }));
        answers
    }

    /// The request of each document waiting for `kind`, when a newer
    /// one replaces it.
    fn per_document(&mut self, kind: Kind) -> Option<&mut BTreeMap<DocumentId, RequestId>> {
        match kind {
            Kind::DocumentColors => Some(&mut self.colors),
            Kind::SemanticTokens => Some(&mut self.semantic),
            Kind::InlayHints => Some(&mut self.hints),
            Kind::CodeLenses => Some(&mut self.lenses),
            _ => None,
        }
    }

    /// `textDocument/documentColor`, `semanticTokens`, `codeLens` or, in
    /// `range`, `inlayHint` for `waiting`'s document, cancelling the
    /// request of its kind still waiting for it; the answer at once when
    /// the server has none.
    pub(super) fn ask_per_document(
        &mut self,
        client: &mut Client,
        waiting: Waiting,
        uri: &str,
        range: Option<glyph_lsp::Range>,
    ) -> Option<Answer> {
        let old = self
            .per_document(waiting.kind)
            .and_then(|latest| latest.remove(&waiting.document));
        if let Some(old) = old
            && self.waiting.remove(&old).is_some()
        {
            client.cancel(old);
        }
        let id = match waiting.kind {
            Kind::SemanticTokens => client.semantic_tokens(uri),
            Kind::InlayHints => range.and_then(|range| client.inlay_hints(uri, range)),
            Kind::CodeLenses => client.code_lenses(uri),
            _ => client.document_colors(uri),
        };
        let Some(id) = id else {
            let fault = Fault::own(
                waiting.what,
                format!("the language server has no {}", waiting.what),
            );
            return self.failed(&waiting, fault);
        };
        if let Some(latest) = self.per_document(waiting.kind) {
            latest.insert(waiting.document, id);
        }
        self.waiting.insert(id, waiting);
        None
    }

    /// The answer to a hover, completion, resolve or signature request.
    fn popup_answer(&mut self, waiting: Waiting, event: Event, encoding: Encoding) -> Answer {
        let Waiting {
            kind,
            what,
            seq,
            document,
            text,
            ..
        } = waiting;
        match (kind, event) {
            (Kind::Hover, Event::Hover { contents, .. }) => Answer::Hover {
                document,
                seq,
                result: Ok(contents.map(doc_of)),
            },
            (
                Kind::Completion,
                Event::Completion {
                    incomplete, items, ..
                },
            ) => {
                let converted = text.map_or_else(Vec::new, |text| {
                    items
                        .iter()
                        .map(|item| completion_item(text.slice(..), item, encoding))
                        .collect()
                });
                self.list = Some((seq, items));
                Answer::Completion {
                    document,
                    seq,
                    result: Ok((incomplete, converted)),
                }
            }
            (Kind::Resolve, Event::Resolved { item, .. }) => Answer::Resolved {
                document,
                seq,
                result: Ok((
                    item.detail.clone(),
                    item.documentation.as_ref().map(documentation),
                )),
            },
            (Kind::Signature, Event::SignatureHelp { help, .. }) => {
                let converted = help.as_ref().map(signature_help);
                self.help = help;
                Answer::Signature {
                    document,
                    seq,
                    result: Ok(converted),
                }
            }
            (kind, _) => Answer::failed(kind, document, seq, unexpected(what)),
        }
    }
}

/// An answer of another kind than was asked for.
fn unexpected(what: &'static str) -> Fault {
    Fault::new(what, Why::Failed("unexpected answer".to_owned()))
}

impl Asked {
    /// The answer to a navigation, rename, code action, symbols, colors
    /// or format request; `None` while a format waits for more ranges.
    fn edit_answer(
        &mut self,
        waiting: Waiting,
        event: Event,
        encoding: Encoding,
    ) -> Option<Answer> {
        let Waiting {
            kind,
            what,
            seq,
            document,
            text,
            command,
            caller,
            shown: _,
        } = waiting;
        Some(match (kind, event) {
            (Kind::Format, Event::Formatting { edits, .. }) => {
                return self.format_answer(seq, Ok(edits), encoding);
            }
            (Kind::Format, _) => {
                return self.format_answer(seq, Err(unexpected(what)), encoding);
            }
            (Kind::Navigate, Event::Locations { locations, .. }) => Answer::Locations {
                seq,
                result: Ok(locations),
            },
            (Kind::DocumentSymbols, Event::DocumentSymbols { symbols, .. }) => {
                let text = text.unwrap_or_default();
                Answer::DocumentSymbols {
                    seq,
                    result: Ok(symbols
                        .into_iter()
                        .map(|symbol| symbol_node(text.slice(..), symbol, encoding))
                        .collect()),
                }
            }
            (Kind::WorkspaceSymbols, Event::WorkspaceSymbols { symbols, .. }) => {
                Answer::WorkspaceSymbols {
                    seq,
                    result: Ok(symbols),
                }
            }
            (Kind::Hierarchy | Kind::HierarchyLevel, Event::Hierarchy { items, .. }) => {
                hierarchy::answer(seq, items, caller.as_deref())
            }
            (
                Kind::DocumentColors | Kind::SemanticTokens | Kind::InlayHints | Kind::CodeLenses,
                event,
            ) => {
                let text = text.unwrap_or_default();
                return Some(document_answer(kind, event, document, seq, &text, encoding));
            }
            (Kind::PrepareRename, Event::PrepareRename { prepared, .. }) => Answer::Prepared {
                seq,
                result: Ok(prepared.map(|prepared| match prepared {
                    glyph_lsp::Prepared::Default => Prepared::Default,
                    glyph_lsp::Prepared::Range { range, placeholder } => {
                        let text = text.unwrap_or_default();
                        let text = text.slice(..);
                        Prepared::Range {
                            start: char_at(text, range.start, encoding),
                            end: char_at(text, range.end, encoding),
                            placeholder,
                        }
                    }
                })),
            },
            (Kind::Rename, Event::Rename { edit, .. }) => Answer::Renamed {
                seq,
                result: Ok(edit),
            },
            (Kind::Actions, Event::CodeActions { actions, .. }) => {
                let rows = actions
                    .iter()
                    .map(|item| ActionRow {
                        title: item.action.title.clone(),
                        preferred: item.action.is_preferred == Some(true),
                        disabled: item.action.disabled.as_ref().map(|d| d.reason.clone()),
                    })
                    .collect();
                self.actions = Some((seq, actions));
                Answer::Actions {
                    seq,
                    result: Ok(rows),
                }
            }
            (Kind::ResolveAction, Event::ResolvedAction { action, .. }) => Answer::Chosen {
                seq,
                result: Ok((action.edit, action.command.or(command))),
            },
            (Kind::ResolveLens, Event::ResolvedLens { lens, .. }) => Answer::LensResolved {
                document,
                seq,
                result: Ok(lens.command),
            },
            (Kind::Execute | Kind::ExecuteLens, Event::Executed { .. }) => {
                Answer::Executed { result: Ok(()) }
            }
            (Kind::Raw, Event::Answered { result, .. }) => Answer::Raw {
                seq,
                result: Ok(result),
            },
            (kind, _) => Answer::failed(kind, document, seq, unexpected(what)),
        })
    }

    /// One range's formatting answer; the change once every range of
    /// the group is answered.
    fn format_answer(
        &mut self,
        seq: u64,
        answer: Result<Vec<protocol::TextEdit>, Fault>,
        encoding: Encoding,
    ) -> Option<Answer> {
        let group = self.formats.get_mut(&seq)?;
        match answer {
            Ok(edits) => group.edits.extend(edits),
            Err(fault) => {
                group.failed.get_or_insert(fault);
            }
        }
        group.left = group.left.saturating_sub(1);
        if group.left > 0 {
            return None;
        }
        let group = self.formats.remove(&seq)?;
        Some(Answer::Formatted {
            document: group.document,
            seq,
            result: match group.failed {
                Some(fault) => Err(fault),
                None => formatted(&group.text, group.edits, encoding)
                    .map_err(|message| Fault::own(Kind::Format.what(), message)),
            },
        })
    }
}

/// The answer to a popup request the server has no feature for.
pub(super) fn empty_answer(kind: Kind, document: DocumentId, seq: u64) -> Answer {
    match kind {
        Kind::Hover => Answer::Hover {
            document,
            seq,
            result: Ok(None),
        },
        Kind::Completion => Answer::Completion {
            document,
            seq,
            result: Ok((false, Vec::new())),
        },
        _ => Answer::Signature {
            document,
            seq,
            result: Ok(None),
        },
    }
}

impl Lsp {
    /// The server's edit for the editor: every document's edits, checked
    /// against the version the server named and the changes not sent to
    /// it yet.
    pub(super) fn editor_edit(
        &self,
        editor: &Editor,
        key: &ServerKey,
        edit: protocol::WorkspaceEdit,
    ) -> Result<EditorEdit, String> {
        let Some(State::Running {
            ready: Some((encoding, _)),
            ..
        }) = self.servers.get(key).map(|server| &server.state)
        else {
            return Err("the language server is not running".to_owned());
        };
        let entries: Vec<(String, Option<i32>, Vec<protocol::TextEdit>)> =
            match (edit.document_changes, edit.changes) {
                (Some(changes), _) => changes
                    .into_iter()
                    .map(|change| match change {
                        DocumentChange::Edit(edit) => Ok((
                            edit.text_document.uri,
                            edit.text_document.version,
                            edit.edits,
                        )),
                        DocumentChange::Operation(_) => {
                            Err("file operations are not supported".to_owned())
                        }
                    })
                    .collect::<Result<_, _>>()?,
                (None, Some(changes)) => changes
                    .into_iter()
                    .map(|(uri, edits)| (uri, None, edits))
                    .collect(),
                (None, None) => Vec::new(),
            };
        let mut files: Vec<FileEdit> = Vec::new();
        for (uri, version, edits) in entries {
            let path = glyph_lsp::path_from_uri(&uri)
                .ok_or_else(|| format!("cannot edit {uri}: not a file"))?;
            let open = self.documents.iter().find_map(|(&id, doc)| {
                doc.attached(key)
                    .filter(|(_, attached)| attached.open && doc.path == path)
                    .map(|(_, attached)| (id, attached))
            });
            let current = match (version, open) {
                (Some(version), Some((id, attached))) => {
                    attached.version == version && editor.is_current(id, attached.editor_version)
                }
                (Some(_), None) => false,
                (None, Some((id, attached))) => editor.is_current(id, attached.editor_version),
                (None, None) => true,
            };
            if !current {
                return Err(format!(
                    "{} changed since the server made this edit",
                    shown(editor, &path)
                ));
            }
            let edits = edits.into_iter().map(|edit| LspEdit {
                start: line_col(edit.range.start),
                end: line_col(edit.range.end),
                text: edit.new_text,
            });
            match files.iter_mut().find(|file| file.path == path) {
                Some(file) => file.edits.extend(edits),
                None => files.push(FileEdit {
                    path,
                    edits: edits.collect(),
                }),
            }
        }
        Ok(EditorEdit {
            token: None,
            encoding: *encoding,
            files,
        })
    }

    /// A server's answer handed to the editor.
    pub(super) fn answered<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        key: &ServerKey,
        generation: u64,
        answer: Answer,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        let name = key.name();
        match answer {
            Answer::Locations { seq, result } => self.locate(editor, workers, key, seq, result),
            Answer::DocumentSymbols { seq, result } => {
                editor.document_symbols_result(seq, result.map_err(|fault| fault.shown(&name)));
            }
            answer @ (Answer::DocumentColors { .. }
            | Answer::SemanticTokens { .. }
            | Answer::InlayHints { .. }) => {
                document_result(editor, answer);
            }
            answer @ (Answer::CodeLenses { .. } | Answer::LensResolved { .. }) => {
                self.lens_answer(editor, key, answer);
            }
            Answer::WorkspaceSymbols { seq, result } => match result {
                Ok(symbols) => self.locate_symbols(editor, workers, key, seq, symbols),
                Err(fault) => {
                    editor.workspace_symbols_result(seq, Err(fault.shown(&name)));
                }
            },
            Answer::Hierarchy { seq, result } => {
                self.locate_hierarchy(editor, workers, key, seq, result);
            }
            Answer::Prepared { seq, result } => {
                editor.prepare_rename_result(seq, result.map_err(|fault| fault.shown(&name)));
            }
            Answer::Renamed { seq, result } => {
                let result = match result {
                    Ok(Some(edit)) => self
                        .editor_edit(editor, key, edit)
                        .map(Some)
                        .map_err(ServerFailure::from),
                    Ok(None) => Ok(None),
                    Err(fault) => Err(fault.shown(&name)),
                };
                editor.rename_result(seq, result);
            }
            Answer::Actions { seq, result } => {
                editor.code_actions_result(seq, result.map_err(|fault| fault.shown(&name)));
            }
            Answer::Chosen { seq, result } => {
                let document = editor.focused_view().document();
                match result {
                    Err(fault) => {
                        editor.action_edit(seq, Err(fault.shown(&name)));
                    }
                    Ok((Some(edit), command)) => {
                        let result = self.editor_edit(editor, key, edit).map(|mut edit| {
                            edit.token = Some(self.follow(Follow {
                                key: key.clone(),
                                generation,
                                apply: None,
                                command: command.map(|command| (document, command)),
                            }));
                            edit
                        });
                        editor.action_edit(seq, result.map_err(ServerFailure::from));
                    }
                    Ok((None, Some(command))) => {
                        self.run_command(editor, key, document, command, Kind::Execute);
                    }
                    Ok((None, None)) => {}
                }
            }
            Answer::Executed { result } => {
                if let Err(fault) = result {
                    editor.show_failure(fault.shown(&name));
                }
            }
            Answer::Formatted {
                document,
                seq,
                result,
            } => {
                let result = result.map_err(|fault| fault.shown(&name));
                editor.format_result(document, seq, result, Instant::now());
            }
            Answer::WillRenamed { op, result } => self.renamed(editor, key, op, result),
            Answer::Tsserver { volar, id, result } => {
                let at = self.forwards.iter().position(|forward| {
                    forward.volar == volar && forward.id == id && forward.ts.as_ref() == Some(key)
                });
                if let Some(at) = at {
                    self.forwards.remove(at);
                    let body = match result {
                        Ok(body) => body,
                        Err(Why::Failed(why)) => {
                            self.bridge_failed(editor, key, &volar, &why);
                            None
                        }
                        Err(_) => {
                            self.bridge_ended(key, &volar);
                            None
                        }
                    };
                    self.send(&volar, Command::TsserverResponse { id, body });
                }
            }
            popup => answered(editor, &name, popup),
        }
    }

    /// An answer of one of the servers a request went to: kept until
    /// the answers it is combined with are in, handed on otherwise.
    pub(super) fn take_answer<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        key: &ServerKey,
        generation: u64,
        answer: Answer,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        if let Answer::Raw { seq, result } = answer {
            if let Some(then) = self.raw.0.remove(&seq) {
                then(
                    editor,
                    &key.root,
                    result.map_err(|fault| fault.line(&key.name())),
                );
            }
            return;
        }
        if let Some((route, seq)) = route_of(&answer)
            && let Some(gather) = self.gathers.get_mut(&route)
            && gather.seq == seq
            && let Some(at) = gather.servers.iter().position(|server| server == key)
        {
            gather.answers[at] = Some((generation, answer));
            self.settle(editor, workers, route);
            return;
        }
        let newest = |parts: &Option<(u64, Parts)>, seq: u64, route: Route| {
            parts.as_ref().is_none_or(|(listed, _)| *listed <= seq)
                && !self.gathers.contains_key(&route)
        };
        match &answer {
            Answer::Completion {
                seq,
                result: Ok((_, items)),
                ..
            } if newest(&self.completion_parts, *seq, Route::Completion) => {
                self.completion_parts = Some((*seq, vec![(key.clone(), items.len())]));
            }
            Answer::Actions {
                seq,
                result: Ok(rows),
            } if newest(&self.action_parts, *seq, Route::Actions) => {
                self.action_parts = Some((*seq, vec![(key.clone(), rows.len())]));
            }
            _ => {}
        }
        self.answered(editor, workers, key, generation, answer);
    }

    /// Go-to locations in chars: open documents converted against their
    /// text now, closed files read on the workers, each once, places in
    /// files that do not exist dropped. A definition asked in a Vue
    /// document that the server could not answer is looked up by
    /// `component::definition` on the workers.
    fn locate<T>(
        &self,
        editor: &mut Editor,
        workers: &Workers<T>,
        key: &ServerKey,
        seq: u64,
        result: Result<Vec<protocol::Location>, Fault>,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        let known = self.servers.get(key).and_then(|server| server.encoding);
        let encoding = known.unwrap_or(Encoding::Utf16);
        let vue = self.vue_ask(editor, seq, encoding);
        let (locations, failed) = match result {
            Ok(locations) if known.is_some() => (locations, None),
            Ok(_) => (
                Vec::new(),
                Some(Fault::new(Kind::Navigate.what(), Why::Ended).shown(&key.name())),
            ),
            Err(fault) => (Vec::new(), Some(fault.shown(&key.name()))),
        };
        let mut found: Vec<Option<NavLocation>> = Vec::new();
        let mut closed: Vec<(usize, PathBuf, glyph_lsp::Range)> = Vec::new();
        for location in locations {
            let Some(path) = glyph_lsp::path_from_uri(&location.uri) else {
                continue;
            };
            if let Some(id) = editor.document_at(&path)
                && let Ok(text) = editor.document(id).map(|doc| doc.text().clone())
            {
                found.push(Some(nav_location(
                    path,
                    Some(id),
                    &text,
                    location.range,
                    encoding,
                )));
            } else {
                closed.push((found.len(), path, location.range));
                found.push(None);
            }
        }
        let answer = move |found, closed| {
            let places = read_locations(found, closed, encoding);
            failed.map_or(Ok(places), Err)
        };
        if closed.is_empty() && vue.is_none() {
            editor.goto_result(seq, answer(found, closed), Instant::now());
            return;
        }
        let started = workers.blocking(
            move || {
                let result = answer(found, closed);
                let result = match vue.and_then(|ask| component::definition(&ask, &result)) {
                    Some(location) => Ok(vec![location]),
                    None => result,
                };
                T::from(LspDone::Located { seq, result })
            },
            move |message| {
                T::from(LspDone::Located {
                    seq,
                    result: Err(format!("cannot read the locations: {message}").into()),
                })
            },
        );
        if let Err(message) = started {
            editor.goto_result(seq, Err(message.into()), Instant::now());
        }
    }

    /// Workspace symbols at their places in chars: open documents
    /// converted against their text now, closed files read on the
    /// workers, each once. A symbol known by its file alone is at the
    /// file's start.
    fn locate_symbols<T>(
        &self,
        editor: &mut Editor,
        workers: &Workers<T>,
        key: &ServerKey,
        seq: u64,
        symbols: Vec<protocol::WorkspaceSymbol>,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        let Some(encoding) = self.servers.get(key).and_then(|server| server.encoding) else {
            let fault = Fault::new(Kind::WorkspaceSymbols.what(), Why::Ended);
            editor.workspace_symbols_result(seq, Err(fault.shown(&key.name())));
            return;
        };
        let mut found: Vec<Option<NavLocation>> = Vec::new();
        let mut closed: Vec<(usize, PathBuf, glyph_lsp::Range)> = Vec::new();
        let mut kept = Vec::new();
        for symbol in symbols {
            let Some(path) = glyph_lsp::path_from_uri(&symbol.uri) else {
                continue;
            };
            let range = symbol.range.unwrap_or(glyph_lsp::Range {
                start: Position::new(0, 0),
                end: Position::new(0, 0),
            });
            if let Some(id) = editor.document_at(&path)
                && let Ok(text) = editor.document(id).map(|doc| doc.text().clone())
            {
                found.push(Some(nav_location(path, Some(id), &text, range, encoding)));
            } else {
                closed.push((found.len(), path, range));
                found.push(None);
            }
            kept.push(symbol);
        }
        let rows = move |found: Vec<Option<NavLocation>>| -> Vec<WorkspaceSymbolRow> {
            kept.into_iter()
                .zip(found)
                .filter_map(|(symbol, location)| {
                    Some(WorkspaceSymbolRow {
                        name: symbol.name,
                        kind: symbol.kind,
                        deprecated: symbol.deprecated,
                        container: symbol.container_name,
                        location: location?,
                    })
                })
                .collect()
        };
        if closed.is_empty() {
            editor.workspace_symbols_result(seq, Ok(rows(found)));
            return;
        }
        let started = workers.blocking(
            move || {
                T::from(LspDone::SymbolsLocated {
                    seq,
                    result: Ok(rows(read_places(found, closed, encoding))),
                })
            },
            move |message| {
                T::from(LspDone::SymbolsLocated {
                    seq,
                    result: Err(format!("cannot read the symbols' places: {message}").into()),
                })
            },
        );
        if let Err(message) = started {
            editor.workspace_symbols_result(seq, Err(message.into()));
        }
    }
}
