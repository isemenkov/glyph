use std::path::PathBuf;
use std::time::Instant;

use glyph_config::ServerFeature;
use glyph_core::Rope;
use glyph_core::position::LineCol;
use glyph_editor::{
    DocumentId, Editor, FileOp, FormatSource, GotoKind, HierarchyKind, HierarchyView, LspRequest,
    Origin, ServerFailure, ServerFeatures,
};
use glyph_lsp::Position;
use glyph_lsp::protocol::{self, FormattingOptions, Id, RawJson};
use log::warn;

use super::answer::Answer;
use super::convert::{completion_trigger, lsp_position, lsp_range, signature_trigger};
use super::fault::{Fault, Why};
use super::gather::{Kind, Route, part_of};
use super::roots::{Roots, find_servers};
use super::servers::ServerKey;
use super::{Lsp, LspDone, NOT_STARTED};
use crate::activity::{self, Part, Shown};
use crate::workers::Workers;

/// What the UI thread sends a server's task.
#[derive(Debug)]
pub(super) enum Command {
    Open {
        uri: String,
        language: String,
        version: i32,
        text: Rope,
    },
    Change {
        uri: String,
        version: i32,
        changes: Vec<glyph_lsp::TextChange>,
    },
    ChangeFull {
        uri: String,
        version: i32,
        text: Rope,
    },
    Save {
        uri: String,
    },
    Close {
        uri: String,
    },
    Hover {
        document: DocumentId,
        uri: String,
        seq: u64,
        position: Position,
        text: Rope,
    },
    Completion {
        document: DocumentId,
        uri: String,
        seq: u64,
        position: Position,
        text: Rope,
        trigger: glyph_lsp::CompletionTrigger,
    },
    Resolve {
        document: DocumentId,
        seq: u64,
        list: u64,
        item: usize,
    },
    Signature {
        document: DocumentId,
        uri: String,
        seq: u64,
        position: Position,
        text: Rope,
        trigger: glyph_lsp::SignatureTrigger,
        retrigger: bool,
    },
    Goto {
        document: DocumentId,
        uri: String,
        seq: u64,
        kind: GotoKind,
        position: Position,
    },
    DocumentSymbols {
        document: DocumentId,
        uri: String,
        seq: u64,
        text: Rope,
    },
    WorkspaceSymbols {
        document: DocumentId,
        seq: u64,
        query: String,
    },
    DocumentColors {
        document: DocumentId,
        uri: String,
        seq: u64,
        text: Rope,
    },
    SemanticTokens {
        document: DocumentId,
        uri: String,
        seq: u64,
        text: Rope,
    },
    InlayHints {
        document: DocumentId,
        uri: String,
        seq: u64,
        lines: std::ops::Range<usize>,
        text: Rope,
    },
    CodeLenses {
        document: DocumentId,
        uri: String,
        seq: u64,
        text: Rope,
    },
    /// Resolve the lens `raw`, answered as `Answer::LensResolved` with
    /// `seq`.
    ResolveLens {
        document: DocumentId,
        seq: u64,
        raw: RawJson,
    },
    /// The symbols at `position` to start a hierarchy from, answered as
    /// `Answer::Hierarchy`.
    PrepareHierarchy {
        document: DocumentId,
        uri: String,
        seq: u64,
        kind: HierarchyKind,
        position: Position,
    },
    /// What `view` lists under the symbol `raw`, answered as
    /// `Answer::Hierarchy`.
    HierarchyLevel {
        document: DocumentId,
        seq: u64,
        view: HierarchyView,
        raw: RawJson,
    },
    PrepareRename {
        document: DocumentId,
        uri: String,
        seq: u64,
        position: Position,
        text: Rope,
    },
    Rename {
        document: DocumentId,
        uri: String,
        seq: u64,
        position: Position,
        new_name: String,
    },
    CodeActions {
        document: DocumentId,
        uri: String,
        seq: u64,
        range: glyph_lsp::Range,
    },
    ChooseAction {
        document: DocumentId,
        seq: u64,
        index: usize,
    },
    Execute {
        document: DocumentId,
        command: protocol::Command,
        /// `Kind::Execute` or `Kind::ExecuteLens`, by where it is from.
        kind: Kind,
    },
    Format {
        document: DocumentId,
        uri: String,
        seq: u64,
        text: Rope,
        ranges: Option<Vec<glyph_lsp::Range>>,
        options: FormattingOptions,
    },
    AnswerApplyEdit {
        id: Id,
        result: Result<(), String>,
    },
    /// `workspace/willRenameFiles` for those of `files` the server's
    /// filters take, answered as `Answer::WillRenamed` with `op`.
    WillRename {
        op: u64,
        files: Vec<(PathBuf, PathBuf)>,
    },
    /// The `did*` notifications for what a batch did, filtered as above.
    FileOps {
        done: Vec<FileOp>,
    },
    /// A TypeScript server request of Volar's to run here, answered as
    /// `Answer::Tsserver`.
    Tsserver {
        volar: ServerKey,
        id: RawJson,
        command: String,
        args: RawJson,
    },
    /// The answer to Volar's request `id`.
    TsserverResponse {
        id: RawJson,
        body: Option<RawJson>,
    },
    /// A request of the server's own, answered as `Answer::Raw`.
    Raw {
        document: DocumentId,
        seq: u64,
        method: String,
        params: serde_json::Value,
    },
    Shutdown,
}

/// A command and what shows while its answer is out.
#[derive(Debug)]
pub(super) struct Sent {
    pub(super) command: Command,
    pub(super) shown: Option<Part>,
}

impl From<Command> for Sent {
    fn from(command: Command) -> Self {
        Self {
            command,
            shown: None,
        }
    }
}

pub(super) const FILE_RENAME: &str = "file rename";
pub(super) const ACTION_GONE: &str = "the language server no longer has this code action";

impl Lsp {
    pub(super) fn carry_out<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        request: LspRequest,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        self.what = match crate::app::lsp::shown(&request) {
            Shown::Asked(what) => Some(what),
            _ => None,
        };
        match request {
            LspRequest::LanguageServer {
                document,
                path,
                language,
            } => find_servers(
                workers,
                document,
                path,
                *language,
                self.root_options.clone(),
            ),
            LspRequest::DidChange {
                document,
                version,
                changes,
                text,
            } => self.change(document, version, &changes, &text),
            LspRequest::DidSave { document } => {
                if let Some(doc) = self.documents.get(&document) {
                    for attached in doc.servers.iter().filter(|attached| attached.open) {
                        let uri = doc.uri.clone();
                        self.send(&attached.key, Command::Save { uri });
                    }
                }
            }
            LspRequest::DidClose { document } => {
                self.lenses.remove(&document);
                if let Some(doc) = self.documents.remove(&document) {
                    for attached in doc.servers.iter().filter(|attached| attached.open) {
                        let uri = doc.uri.clone();
                        self.send(&attached.key, Command::Close { uri });
                    }
                }
            }
            request @ (LspRequest::Hover { .. }
            | LspRequest::Completion { .. }
            | LspRequest::Resolve { .. }
            | LspRequest::SignatureHelp { .. }) => self.popup_request(request),
            LspRequest::RestartLanguageServer { document } => {
                self.restart_document(editor, workers, document);
            }
            request
            @ (LspRequest::DocumentSymbols { .. } | LspRequest::WorkspaceSymbols { .. }) => {
                self.symbols_request(editor, request);
            }
            request @ (LspRequest::Goto { .. }
            | LspRequest::PrepareRename { .. }
            | LspRequest::Rename { .. }
            | LspRequest::CodeActions { .. }
            | LspRequest::ChooseAction { .. }) => self.edit_request(editor, request),
            LspRequest::PrepareHierarchy {
                document,
                seq,
                kind,
                position,
                ..
            } => self.prepare_hierarchy(document, seq, kind, position),
            LspRequest::HierarchyLevel {
                document,
                seq,
                view,
                item,
            } => self.hierarchy_level(document, seq, view, &item),
            LspRequest::Format {
                document,
                seq,
                text,
                source,
                ..
            } => {
                let name = editor
                    .document(document)
                    .map_or_else(|_| String::new(), glyph_editor::Document::name);
                let label = format!("formatting {name}");
                self.format(workers, document, seq, text, source, label);
            }
            LspRequest::EditDone { token, result } => self.edit_done(editor, token, &result),
            request @ (LspRequest::DocumentColors { .. }
            | LspRequest::SemanticTokens { .. }
            | LspRequest::InlayHints { .. }
            | LspRequest::CodeLenses { .. }) => {
                self.document_request(request);
            }
            LspRequest::ResolveCodeLenses {
                document,
                seq,
                lenses,
            } => self.resolve_lenses(editor, document, seq, &lenses),
            LspRequest::RunCodeLens {
                document,
                seq,
                index,
            } => self.run_lens(editor, document, seq, index),
            LspRequest::Run { .. } | LspRequest::WillRenameFiles { .. } => {}
        }
    }

    /// A document's colors, semantic tokens, inlay hints or code lenses,
    /// sent to its servers.
    fn document_request(&mut self, request: LspRequest) {
        match request {
            LspRequest::DocumentColors {
                document,
                seq,
                text,
            } => {
                self.route(
                    Route::Colors(document),
                    document,
                    seq,
                    ServerFeature::DocumentColors,
                    |features| features.document_colors,
                    |uri| Command::DocumentColors {
                        document,
                        uri,
                        seq,
                        text: text.clone(),
                    },
                );
            }
            LspRequest::SemanticTokens {
                document,
                seq,
                text,
            } => {
                self.route(
                    Route::Semantic(document),
                    document,
                    seq,
                    ServerFeature::SemanticTokens,
                    |features| features.semantic_tokens,
                    |uri| Command::SemanticTokens {
                        document,
                        uri,
                        seq,
                        text: text.clone(),
                    },
                );
            }
            LspRequest::InlayHints {
                document,
                seq,
                lines,
                text,
            } => {
                self.route(
                    Route::Hints(document),
                    document,
                    seq,
                    ServerFeature::InlayHints,
                    |features| features.inlay_hints,
                    |uri| Command::InlayHints {
                        document,
                        uri,
                        seq,
                        lines: lines.clone(),
                        text: text.clone(),
                    },
                );
            }
            LspRequest::CodeLenses {
                document,
                seq,
                text,
            } => {
                self.route(
                    Route::Lenses(document),
                    document,
                    seq,
                    ServerFeature::CodeLens,
                    |features| features.code_lens,
                    |uri| Command::CodeLenses {
                        document,
                        uri,
                        seq,
                        text: text.clone(),
                    },
                );
            }
            _ => {}
        }
    }

    /// A document or workspace symbols request, sent to the document's
    /// servers.
    fn symbols_request(&mut self, editor: &mut Editor, request: LspRequest) {
        match request {
            LspRequest::DocumentSymbols { document, seq } => {
                let Ok(text) = editor.document(document).map(|doc| doc.text().clone()) else {
                    editor.document_symbols_result(seq, Err(NOT_STARTED.into()));
                    return;
                };
                self.route(
                    Route::DocumentSymbols,
                    document,
                    seq,
                    ServerFeature::DocumentSymbols,
                    |features| features.document_symbols,
                    |uri| Command::DocumentSymbols {
                        document,
                        uri,
                        seq,
                        text: text.clone(),
                    },
                );
            }
            LspRequest::WorkspaceSymbols {
                document,
                seq,
                query,
            } => {
                self.route(
                    Route::WorkspaceSymbols,
                    document,
                    seq,
                    ServerFeature::WorkspaceSymbols,
                    |features| features.workspace_symbols,
                    |_| Command::WorkspaceSymbols {
                        document,
                        seq,
                        query: query.clone(),
                    },
                );
            }
            _ => {}
        }
    }

    /// A navigation, rename or code action request, sent to the
    /// document's servers.
    fn edit_request(&mut self, editor: &Editor, request: LspRequest) {
        match request {
            LspRequest::Goto {
                document,
                seq,
                kind,
                position,
                ..
            } => self.goto(document, seq, kind, position),
            LspRequest::PrepareRename {
                document,
                seq,
                position,
                ..
            } => {
                let Ok(text) = editor.document(document).map(|doc| doc.text().clone()) else {
                    return;
                };
                self.route(
                    Route::PrepareRename,
                    document,
                    seq,
                    ServerFeature::Rename,
                    |features| features.rename.is_some(),
                    |uri| Command::PrepareRename {
                        document,
                        uri,
                        seq,
                        position: lsp_position(position.line, position.col),
                        text: text.clone(),
                    },
                );
            }
            LspRequest::Rename {
                document,
                seq,
                position,
                new_name,
                ..
            } => {
                self.route(
                    Route::Rename,
                    document,
                    seq,
                    ServerFeature::Rename,
                    |features| features.rename.is_some(),
                    |uri| Command::Rename {
                        document,
                        uri,
                        seq,
                        position: lsp_position(position.line, position.col),
                        new_name: new_name.clone(),
                    },
                );
            }
            LspRequest::CodeActions {
                document,
                seq,
                start,
                end,
                ..
            } => {
                self.route(
                    Route::Actions,
                    document,
                    seq,
                    ServerFeature::CodeAction,
                    |features| features.code_action,
                    |uri| Command::CodeActions {
                        document,
                        uri,
                        seq,
                        range: lsp_range(start, end),
                    },
                );
            }
            LspRequest::ChooseAction {
                document,
                seq,
                index,
            } => self.choose(document, seq, index),
            _ => {}
        }
    }

    /// Asks the server that listed it for the chosen code action.
    fn choose(&mut self, document: DocumentId, seq: u64, index: usize) {
        let Some((key, index)) = part_of(self.action_parts.as_ref(), seq, index) else {
            let fault = Fault::own(Kind::ResolveAction.what(), ACTION_GONE.to_owned());
            let answer = Answer::failed(Kind::ResolveAction, document, seq, fault);
            self.unsent.push((ServerKey::unknown(), answer));
            return;
        };
        let shown = self
            .what
            .take()
            .map(|what| self.shown(format!("{}: {what}", key.name()), what, document));
        self.ask(
            &key,
            Command::ChooseAction {
                document,
                seq,
                index,
            },
            shown,
        );
    }

    /// A go-to or references request, sent to the document's servers.
    fn goto(&mut self, document: DocumentId, seq: u64, kind: GotoKind, position: LineCol) {
        let (feature, has): (ServerFeature, fn(&ServerFeatures) -> bool) = match kind {
            GotoKind::Definition => (ServerFeature::GotoDefinition, |f| f.definition),
            GotoKind::Declaration => (ServerFeature::GotoDeclaration, |f| f.declaration),
            GotoKind::TypeDefinition => (ServerFeature::GotoTypeDefinition, |f| f.type_definition),
            GotoKind::Implementation => (ServerFeature::GotoImplementation, |f| f.implementation),
            GotoKind::References => (ServerFeature::References, |f| f.references),
        };
        self.goto_ask = Some((seq, document, kind, position));
        self.route(Route::Navigate, document, seq, feature, has, |uri| {
            Command::Goto {
                document,
                uri,
                seq,
                kind,
                position: lsp_position(position.line, position.col),
            }
        });
    }

    /// Formats through the document's server, or runs its external
    /// formatter on the workers.
    fn format<T>(
        &mut self,
        workers: &Workers<T>,
        document: DocumentId,
        seq: u64,
        text: Rope,
        source: FormatSource,
        label: String,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        match source {
            FormatSource::Server {
                ranges,
                tab_size,
                insert_spaces,
            } => {
                let whole = ranges.is_none();
                let sent = self.ask_first(
                    &label,
                    document,
                    ServerFeature::Format,
                    |features| {
                        if whole {
                            features.formatting
                        } else {
                            features.range_formatting
                        }
                    },
                    |uri| Command::Format {
                        document,
                        uri,
                        seq,
                        text,
                        ranges: ranges.map(|ranges| {
                            ranges
                                .into_iter()
                                .map(|(start, end)| lsp_range(start, end))
                                .collect()
                        }),
                        options: FormattingOptions {
                            tab_size,
                            insert_spaces,
                        },
                    },
                );
                if !sent {
                    self.not_sent(Kind::Format, document, seq);
                }
            }
            FormatSource::External { command, args, dir } => {
                let groups = self.groups.clone();
                let started = workers.blocking_held(
                    self.loader.start(label),
                    move || {
                        let result = crate::format::external(
                            &command,
                            &args,
                            &dir,
                            &text,
                            &groups,
                            crate::format::FORMAT_TIMEOUT,
                        );
                        T::from(LspDone::Formatted {
                            document,
                            seq,
                            result: result.map_err(ServerFailure::from),
                        })
                    },
                    move |message| {
                        T::from(LspDone::Formatted {
                            document,
                            seq,
                            result: Err(message.into()),
                        })
                    },
                );
                if let Err(message) = started {
                    warn!("{message}");
                }
            }
        }
    }

    /// The editor applied or refused the edit given `token`: the server
    /// that asked for it is answered, or the code action's command runs.
    fn edit_done(&mut self, editor: &mut Editor, token: u64, result: &Result<(), String>) {
        let Some(follow) = self.follows.remove(&token) else {
            return;
        };
        if !self.current(&follow.key, follow.generation) {
            return;
        }
        if let Some(id) = follow.apply {
            self.send(
                &follow.key,
                Command::AnswerApplyEdit {
                    id,
                    result: result.clone(),
                },
            );
        }
        if result.is_ok()
            && let Some((document, command)) = follow.command
        {
            self.run_command(editor, &follow.key, document, command, Kind::Execute);
        }
    }

    /// `workspace/executeCommand` for the command of a code action or,
    /// as `kind` says, a code lens, when the server lists it; any other
    /// is said to be unsupported.
    pub(super) fn run_command(
        &self,
        editor: &mut Editor,
        key: &ServerKey,
        document: DocumentId,
        command: protocol::Command,
        kind: Kind,
    ) {
        let listed = self
            .servers
            .get(key)
            .is_some_and(|server| server.commands.contains(&command.command));
        if listed {
            let shown = self.shown(
                format!("{}: {}", key.name(), kind.what()),
                kind.what(),
                document,
            );
            let execute = Command::Execute {
                document,
                command,
                kind,
            };
            if !self.send_shown(key, execute, Some(shown)) {
                let fault = Fault::new(kind.what(), Why::Ended);
                editor.set_message(fault.line(&key.name()));
            }
        } else if kind == Kind::ExecuteLens {
            editor.set_message(format!("Glyph cannot run {}", command.command));
        } else {
            editor.set_message(format!("{} is not supported", command.command));
        }
    }

    pub(super) fn take<T>(&mut self, editor: &mut Editor, workers: &Workers<T>, done: LspDone)
    where
        T: From<LspDone> + Send + 'static,
    {
        match done {
            LspDone::Root {
                document,
                path,
                language,
                root,
                packages,
                server_roots,
                options,
            } => self.attach(
                editor,
                workers,
                document,
                &path,
                &language,
                Roots {
                    root,
                    packages,
                    servers: server_roots,
                    options,
                },
            ),
            LspDone::Event {
                key,
                generation,
                event,
            } => {
                if self.current(&key, generation) {
                    self.event(editor, &key, event);
                }
            }
            LspDone::Answer {
                key,
                generation,
                mut answer,
                ended,
            } => {
                let gone = !self.servers.contains_key(&key);
                if !self.current(&key, generation) && (!ended || self.quitting)
                    || gone && matches!(answer, Answer::Executed { .. })
                {
                    return;
                }
                if let Some(fault) = answer.fault_mut()
                    && let Some((level, text)) = fault.message()
                {
                    let id = editor.note_server_message(&key.name(), &key.root, level, &text);
                    fault.set_kept(id);
                }
                self.take_answer(editor, workers, &key, generation, answer);
            }
            LspDone::Refused {
                key,
                generation,
                reason,
                stderr,
            } => {
                if self.current(&key, generation) {
                    self.refused(editor, &key, reason, &stderr);
                }
            }
            LspDone::Ended {
                key,
                generation,
                ended,
            } => {
                if self.current(&key, generation) {
                    self.ended(editor, &key, &ended);
                    self.drop_server(editor, workers, &key);
                }
            }
            LspDone::Located { seq, result } => {
                editor.goto_result(seq, result, Instant::now());
            }
            LspDone::SymbolsLocated { seq, result } => {
                editor.workspace_symbols_result(seq, result);
            }
            LspDone::HierarchyLocated { seq, result } => {
                editor.hierarchy_result(seq, result, Instant::now());
            }
            LspDone::Formatted {
                document,
                seq,
                result,
            } => {
                editor.format_result(document, seq, result, Instant::now());
            }
        }
    }

    /// A hover, completion, resolve or signature help request, sent to
    /// the document's servers.
    fn popup_request(&mut self, request: LspRequest) {
        match request {
            LspRequest::Hover {
                document,
                seq,
                position,
                text,
                ..
            } => {
                self.route(
                    Route::Hover,
                    document,
                    seq,
                    ServerFeature::Hover,
                    |features| features.hover,
                    |uri| Command::Hover {
                        document,
                        uri,
                        seq,
                        position: lsp_position(position.line, position.col),
                        text: text.clone(),
                    },
                );
            }
            LspRequest::Completion {
                document,
                seq,
                position,
                text,
                trigger,
                ..
            } => {
                let trigger = completion_trigger(trigger);
                self.route(
                    Route::Completion,
                    document,
                    seq,
                    ServerFeature::Completion,
                    |features| features.completion.is_some(),
                    |uri| Command::Completion {
                        document,
                        uri,
                        seq,
                        position: lsp_position(position.line, position.col),
                        text: text.clone(),
                        trigger: trigger.clone(),
                    },
                );
            }
            LspRequest::Resolve {
                document,
                seq,
                list,
                item,
            } => {
                if let Some((key, item)) = part_of(self.completion_parts.as_ref(), list, item) {
                    self.send(
                        &key,
                        Command::Resolve {
                            document,
                            seq,
                            list,
                            item,
                        },
                    );
                }
            }
            LspRequest::SignatureHelp {
                document,
                seq,
                position,
                text,
                trigger,
                retrigger,
                ..
            } => {
                let trigger = signature_trigger(trigger);
                self.route(
                    Route::Signature,
                    document,
                    seq,
                    ServerFeature::SignatureHelp,
                    |features| features.signature.is_some(),
                    |uri| Command::Signature {
                        document,
                        uri,
                        seq,
                        position: lsp_position(position.line, position.col),
                        text: text.clone(),
                        trigger: trigger.clone(),
                        retrigger,
                    },
                );
            }
            _ => {}
        }
    }

    /// A request about the document, shown with the progress of its
    /// servers after `what`.
    pub(super) fn origin(&self, document: DocumentId, what: &str) -> Origin {
        let servers = self.documents.get(&document).map_or_default(|doc| {
            doc.servers
                .iter()
                .filter_map(|attached| Some(self.servers.get(&attached.key)?.id))
                .collect()
        });
        Origin::Request {
            what: what.to_owned(),
            servers,
        }
    }

    /// An activity of one part, for a request about the document.
    pub(super) fn shown(&self, label: String, what: &str, document: DocumentId) -> Part {
        let origin = self.origin(document, what);
        self.loader.group_from(activity::first, origin).part(label)
    }
}
