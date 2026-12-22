use std::sync::Arc;
use std::time::Instant;

use glyph_config::ServerFeature;
use glyph_core::Rope;
use glyph_core::position::{Encoding, clamped_char};
use glyph_editor::{DocumentId, Editor, GotoKind, ServerFailure, ServerFeatures};
use glyph_lsp::protocol::{self, RawJson};

use super::answer::Answer;
use super::component::VueAsk;
use super::fault::Fault;
use super::requests::Command;
use super::servers::{ServerKey, State};
use super::{Lsp, LspDone, NOT_STARTED};
use crate::activity::{self, Part};
use crate::workers::Workers;

/// Requests sent to several servers whose answers are combined: the
/// first that has one, or all merged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Route {
    Hover,
    Signature,
    Navigate,
    PrepareRename,
    Rename,
    DocumentSymbols,
    WorkspaceSymbols,
    Hierarchy,
    Colors(DocumentId),
    Semantic(DocumentId),
    Hints(DocumentId),
    Lenses(DocumentId),
    Completion,
    Actions,
}

impl Route {
    const fn merged(self) -> bool {
        matches!(self, Self::Completion | Self::Actions | Self::Lenses(_))
    }

    pub(super) const fn kind(self) -> Kind {
        match self {
            Self::Hover => Kind::Hover,
            Self::Signature => Kind::Signature,
            Self::Navigate => Kind::Navigate,
            Self::PrepareRename => Kind::PrepareRename,
            Self::Rename => Kind::Rename,
            Self::DocumentSymbols => Kind::DocumentSymbols,
            Self::WorkspaceSymbols => Kind::WorkspaceSymbols,
            Self::Hierarchy => Kind::Hierarchy,
            Self::Colors(_) => Kind::DocumentColors,
            Self::Semantic(_) => Kind::SemanticTokens,
            Self::Hints(_) => Kind::InlayHints,
            Self::Lenses(_) => Kind::CodeLenses,
            Self::Completion => Kind::Completion,
            Self::Actions => Kind::Actions,
        }
    }
}

/// A request waiting for the answers of its servers, in priority order.
#[derive(Debug)]
pub(super) struct Gather {
    pub(super) seq: u64,
    pub(super) document: DocumentId,
    pub(super) servers: Vec<ServerKey>,
    pub(super) answers: Vec<Option<(u64, Answer)>>,
    /// What kept a TypeScript server from helping one of them, which says
    /// why nothing is found.
    pub(super) unhelped: Option<String>,
}

/// The server each part of a merged list came from and its length, for
/// passing an item back to it.
pub(super) type Parts = Vec<(ServerKey, usize)>;

/// A Volar request waiting for, or sent to, a TypeScript server.
#[derive(Debug)]
pub(super) struct Forward {
    pub(super) volar: ServerKey,
    pub(super) id: RawJson,
    /// The command and arguments, until sent.
    pub(super) request: Option<(String, RawJson)>,
    /// The TypeScript server it was sent to.
    pub(super) ts: Option<ServerKey>,
}

/// Where a Volar request can go.
enum Pick {
    Ready(ServerKey),
    Later,
    Nowhere,
}

/// The server of item `index` of the merged list `seq`, and its index
/// in that server's own list.
pub(super) fn part_of(
    parts: Option<&(u64, Parts)>,
    seq: u64,
    index: usize,
) -> Option<(ServerKey, usize)> {
    let (_, parts) = parts.filter(|(listed, _)| *listed == seq)?;
    let mut start = 0;
    for (key, len) in parts {
        if index < start + len {
            return Some((key.clone(), index - start));
        }
        start += len;
    }
    None
}

/// The route an answer is gathered under and its request's `seq`.
pub(super) const fn route_of(answer: &Answer) -> Option<(Route, u64)> {
    Some(match answer {
        Answer::Hover { seq, .. } => (Route::Hover, *seq),
        Answer::Signature { seq, .. } => (Route::Signature, *seq),
        Answer::Locations { seq, .. } => (Route::Navigate, *seq),
        Answer::Prepared { seq, .. } => (Route::PrepareRename, *seq),
        Answer::Renamed { seq, .. } => (Route::Rename, *seq),
        Answer::DocumentSymbols { seq, .. } => (Route::DocumentSymbols, *seq),
        Answer::WorkspaceSymbols { seq, .. } => (Route::WorkspaceSymbols, *seq),
        Answer::Hierarchy { seq, .. } => (Route::Hierarchy, *seq),
        Answer::DocumentColors { document, seq, .. } => (Route::Colors(*document), *seq),
        Answer::SemanticTokens { document, seq, .. } => (Route::Semantic(*document), *seq),
        Answer::InlayHints { document, seq, .. } => (Route::Hints(*document), *seq),
        Answer::CodeLenses { document, seq, .. } => (Route::Lenses(*document), *seq),
        Answer::Completion { seq, .. } => (Route::Completion, *seq),
        Answer::Actions { seq, .. } => (Route::Actions, *seq),
        _ => return None,
    })
}

/// Whether an answer has nothing to show, so the next server's is
/// taken.
fn is_empty(answer: &Answer) -> bool {
    match answer {
        Answer::Hover { result, .. } => !matches!(
            result,
            Ok(Some(contents)) if !contents.text.trim().is_empty()
        ),
        Answer::Signature { result, .. } => !matches!(
            result,
            Ok(Some(help)) if !help.signatures.is_empty()
        ),
        Answer::Locations { result, .. } => !result.as_ref().is_ok_and(|found| !found.is_empty()),
        Answer::Prepared { result, .. } => !result.as_ref().is_ok_and(Option::is_some),
        Answer::Renamed { result, .. } => !result.as_ref().is_ok_and(Option::is_some),
        Answer::DocumentSymbols { result, .. } => {
            !result.as_ref().is_ok_and(|found| !found.is_empty())
        }
        Answer::WorkspaceSymbols { result, .. } => {
            !result.as_ref().is_ok_and(|found| !found.is_empty())
        }
        Answer::Hierarchy { result, .. } => !result.as_ref().is_ok_and(|found| !found.is_empty()),
        Answer::DocumentColors { result, .. } => {
            !result.as_ref().is_ok_and(|found| !found.is_empty())
        }
        Answer::SemanticTokens { result, .. } => {
            !result.as_ref().is_ok_and(|found| !found.is_empty())
        }
        Answer::InlayHints { result, .. } => !result.as_ref().is_ok_and(|found| !found.is_empty()),
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Hover,
    Completion,
    Resolve,
    Signature,
    Navigate,
    PrepareRename,
    Rename,
    Actions,
    ResolveAction,
    Execute,
    Format,
    DocumentSymbols,
    WorkspaceSymbols,
    /// The symbols a hierarchy starts from.
    Hierarchy,
    /// One level of a hierarchy; several may be out at once.
    HierarchyLevel,
    DocumentColors,
    SemanticTokens,
    InlayHints,
    CodeLenses,
    ResolveLens,
    /// The command of a code lens.
    ExecuteLens,
    Raw,
}

impl Kind {
    /// The kinds a newer request replaces share a slot; `None` for the
    /// ones that all run.
    pub(super) const fn slot(self) -> Option<usize> {
        match self {
            Self::Hover => Some(0),
            Self::Completion => Some(1),
            Self::Resolve => Some(2),
            Self::Signature => Some(3),
            Self::Navigate => Some(4),
            Self::PrepareRename | Self::Rename => Some(5),
            Self::Actions => Some(6),
            Self::DocumentSymbols => Some(7),
            Self::WorkspaceSymbols => Some(8),
            Self::Hierarchy => Some(9),
            Self::ResolveAction
            | Self::Execute
            | Self::Format
            | Self::DocumentColors
            | Self::SemanticTokens
            | Self::InlayHints
            | Self::CodeLenses
            | Self::ResolveLens
            | Self::ExecuteLens
            | Self::HierarchyLevel
            | Self::Raw => None,
        }
    }

    pub(super) const fn popup(self) -> bool {
        matches!(
            self,
            Self::Hover | Self::Completion | Self::Resolve | Self::Signature
        )
    }

    /// What was asked, as messages name it.
    pub(super) const fn what(self) -> &'static str {
        match self {
            Self::Hover => "hover",
            Self::Completion => "completion",
            Self::Resolve => "completion documentation",
            Self::Signature => "signature help",
            Self::Navigate => "go to",
            Self::PrepareRename | Self::Rename => "rename",
            Self::Actions => "code actions",
            Self::ResolveAction | Self::Execute => "code action",
            Self::Format => "format",
            Self::DocumentSymbols => "document symbols",
            Self::WorkspaceSymbols => "workspace symbols",
            Self::Hierarchy | Self::HierarchyLevel => "hierarchy",
            Self::DocumentColors => "document colors",
            Self::SemanticTokens => "semantic tokens",
            Self::InlayHints => "inlay hints",
            Self::CodeLenses => "code lenses",
            Self::ResolveLens | Self::ExecuteLens => "code lens",
            Self::Raw => "request",
        }
    }
}

pub(super) const SLOTS: usize = 10;

/// A request waiting for its answer.
#[derive(Debug)]
pub(super) struct Waiting {
    pub(super) kind: Kind,
    /// What was asked, as messages name it.
    pub(super) what: &'static str,
    pub(super) seq: u64,
    pub(super) document: DocumentId,
    /// The text it was made on, for the answer's ranges.
    pub(super) text: Option<Rope>,
    /// A code action's command, for one being resolved.
    pub(super) command: Option<protocol::Command>,
    /// The document the calls out of a symbol are in, for its outgoing
    /// calls.
    pub(super) caller: Option<String>,
    /// What shows until it is answered or replaced.
    pub(super) shown: Option<Arc<Part>>,
}

impl Waiting {
    pub(super) const fn new(
        kind: Kind,
        seq: u64,
        document: DocumentId,
        text: Option<Rope>,
    ) -> Self {
        Self {
            kind,
            what: kind.what(),
            seq,
            document,
            text,
            command: None,
            caller: None,
            shown: None,
        }
    }
}

impl Lsp {
    /// The document's open servers that are used for `feature` and have
    /// it, in priority order; the first open server when none does.
    fn targets(
        &self,
        document: DocumentId,
        feature: ServerFeature,
        has: impl Fn(&ServerFeatures) -> bool,
    ) -> Vec<ServerKey> {
        let Some(doc) = self.documents.get(&document) else {
            return Vec::new();
        };
        let open = || doc.servers.iter().filter(|attached| attached.open);
        let found: Vec<ServerKey> = open()
            .filter(|attached| {
                attached.config.uses(feature)
                    && self
                        .servers
                        .get(&attached.key)
                        .is_some_and(|server| has(&server.features))
            })
            .map(|attached| attached.key.clone())
            .collect();
        if found.is_empty() {
            open()
                .map(|attached| attached.key.clone())
                .take(1)
                .collect()
        } else {
            found
        }
    }

    /// Sends the command `make` builds from the document's URI to each
    /// of its servers for `feature`, their answers combined as `route`
    /// says; a server it cannot be sent to counts as ended.
    pub(super) fn route(
        &mut self,
        route: Route,
        document: DocumentId,
        seq: u64,
        feature: ServerFeature,
        has: impl Fn(&ServerFeatures) -> bool,
        make: impl Fn(String) -> Command,
    ) {
        let targets = self.targets(document, feature, has);
        self.gathers.remove(&route);
        let uri = self.documents.get(&document).map(|doc| doc.uri.clone());
        let Some(uri) = uri.filter(|_| !targets.is_empty()) else {
            self.not_sent(route.kind(), document, seq);
            return;
        };
        if targets.len() > 1 {
            self.gathers.insert(
                route,
                Gather {
                    seq,
                    document,
                    servers: targets.clone(),
                    answers: targets.iter().map(|_| None).collect(),
                    unhelped: None,
                },
            );
        }
        let group = self.what.take().map(|what| {
            let origin = self.origin(document, what);
            (what, self.loader.group_from(activity::first, origin))
        });
        self.answered_route(route);
        let parts: Vec<Option<Part>> = targets
            .iter()
            .map(|key| {
                let (what, group) = group.as_ref()?;
                Some(group.part(format!("{}: {what}", key.name())))
            })
            .collect();
        if let Some((_, group)) = group {
            self.asking.insert(route, group);
        }
        for (key, part) in targets.iter().zip(parts) {
            self.ask(key, make(uri.clone()), part);
        }
    }

    /// Sends the command, its answer that the server ended when it cannot
    /// be sent.
    pub(super) fn ask(&mut self, key: &ServerKey, command: Command, shown: Option<Part>) {
        if let Some(command) = self.try_send(key, command, shown)
            && let Some(answer) = Answer::ended(command)
        {
            self.unsent.push((key.clone(), answer));
        }
    }

    /// The answer to a request that has no server to go to: what the
    /// document's first server does instead.
    pub(super) fn not_sent(&mut self, kind: Kind, document: DocumentId, seq: u64) {
        let now = Instant::now();
        let why = self.documents.get(&document).and_then(|doc| {
            doc.servers
                .iter()
                .filter_map(|attached| self.status(&attached.key))
                .find_map(|status| status.why_not(now))
        });
        let text = why.unwrap_or_else(|| NOT_STARTED.to_owned());
        let answer = Answer::failed(kind, document, seq, Fault::own(kind.what(), text));
        self.unsent.push((ServerKey::unknown(), answer));
    }

    /// The newest request of `route` is answered or replaced: it shows no
    /// more, whatever its servers still do.
    fn answered_route(&mut self, route: Route) {
        if let Some(group) = self.asking.remove(&route) {
            group.end();
        }
    }

    /// Sends the command `make` builds from the document's URI to the
    /// first of its servers for `feature`, `label` shown until it answers;
    /// false when it has none.
    pub(super) fn ask_first(
        &mut self,
        label: &str,
        document: DocumentId,
        feature: ServerFeature,
        has: impl Fn(&ServerFeatures) -> bool,
        make: impl FnOnce(String) -> Command,
    ) -> bool {
        let Some(key) = self.targets(document, feature, has).into_iter().next() else {
            return false;
        };
        let Some(uri) = self.documents.get(&document).map(|doc| doc.uri.clone()) else {
            return false;
        };
        let shown = self.shown(label.to_owned(), label, document);
        self.ask(&key, make(uri), Some(shown));
        true
    }

    /// Hands on the gathered answer once it is decided: the first server's
    /// with an answer that is not empty, else the first failure, which
    /// says why there is nothing, else the first one's, or what kept a
    /// TypeScript server from helping; a list merged from all of them.
    pub(super) fn settle<T>(&mut self, editor: &mut Editor, workers: &Workers<T>, route: Route)
    where
        T: From<LspDone> + Send + 'static,
    {
        let Some(gather) = self.gathers.get(&route) else {
            return;
        };
        if route.merged() {
            if gather.answers.iter().any(Option::is_none) {
                return;
            }
            if let Some(gather) = self.gathers.remove(&route) {
                self.answered_route(route);
                self.merge(editor, route, gather);
            }
            return;
        }
        let mut found = None;
        let mut failed = None;
        for (at, answer) in gather.answers.iter().enumerate() {
            match answer {
                None => return,
                Some((_, answer)) if !is_empty(answer) => {
                    found = Some(at);
                    break;
                }
                Some((_, answer)) if failed.is_none() && answer.is_failed() => failed = Some(at),
                Some(_) => {}
            }
        }
        let nothing = found.or(failed).is_none();
        let chosen = found.or(failed).unwrap_or(0);
        let Some(mut gather) = self.gathers.remove(&route) else {
            return;
        };
        self.answered_route(route);
        if let Some((generation, mut answer)) = gather.answers[chosen].take() {
            let key = gather.servers.swap_remove(chosen);
            if nothing && let Some(why) = gather.unhelped {
                let kind = route.kind();
                let fault = Fault::own(kind.what(), why);
                answer = Answer::failed(kind, gather.document, gather.seq, fault);
            }
            self.answered(editor, workers, &key, generation, answer);
        }
    }

    /// One completion or code action list from every server's, in their
    /// order; the first failure when there is nothing in it.
    fn merge(&mut self, editor: &mut Editor, route: Route, gather: Gather) {
        if matches!(route, Route::Lenses(_)) {
            self.merge_lenses(editor, gather);
            return;
        }
        let Gather {
            seq,
            document,
            servers,
            answers,
            unhelped: _,
        } = gather;
        let mut items = Vec::new();
        let mut incomplete = false;
        let mut rows = Vec::new();
        let mut failed: Option<ServerFailure> = None;
        let mut parts = Vec::new();
        for (key, answer) in servers.into_iter().zip(answers) {
            let len = match answer.map(|(_, answer)| answer) {
                Some(Answer::Completion {
                    result: Ok((more, some)),
                    ..
                }) => {
                    incomplete |= more;
                    let len = some.len();
                    items.extend(some);
                    len
                }
                Some(Answer::Actions {
                    result: Ok(some), ..
                }) => {
                    let len = some.len();
                    rows.extend(some);
                    len
                }
                Some(
                    Answer::Actions {
                        result: Err(fault), ..
                    }
                    | Answer::Completion {
                        result: Err(fault), ..
                    },
                ) => {
                    failed.get_or_insert_with(|| fault.shown(&key.name()));
                    0
                }
                _ => 0,
            };
            parts.push((key, len));
        }
        if route == Route::Completion {
            self.completion_parts = Some((seq, parts));
            let now = Instant::now();
            match failed {
                Some(failure) if items.is_empty() => {
                    editor.completion_failed(document, seq, failure, now);
                }
                _ => {
                    editor.completion_result(document, seq, incomplete, items, now);
                }
            }
        } else {
            self.action_parts = Some((seq, parts));
            let result = match failed {
                Some(failure) if rows.is_empty() => Err(failure),
                _ => Ok(rows),
            };
            editor.code_actions_result(seq, result);
        }
    }

    /// Every server's code lenses, in the servers' order; none when all
    /// failed, which keeps the ones shown.
    fn merge_lenses(&mut self, editor: &mut Editor, gather: Gather) {
        let mut found = None;
        for (key, answer) in gather.servers.into_iter().zip(gather.answers) {
            if let Some((
                _,
                Answer::CodeLenses {
                    result: Ok(lenses), ..
                },
            )) = answer
            {
                found.get_or_insert_with(Vec::new).extend(
                    lenses
                        .into_iter()
                        .map(|(pos, item)| (key.clone(), pos, item)),
                );
            }
        }
        self.code_lenses(editor, gather.document, gather.seq, found);
    }

    /// What a definition asked in a Vue document needs to be looked up
    /// when its server cannot answer it.
    pub(super) fn vue_ask(&self, editor: &Editor, seq: u64, encoding: Encoding) -> Option<VueAsk> {
        let (asked, document, kind, position) = self.goto_ask?;
        if asked != seq || kind != GotoKind::Definition {
            return None;
        }
        let doc = self.documents.get(&document)?;
        let language = editor.document(document).ok()?.language()?;
        let grammar = editor
            .languages()
            .iter()
            .find(|entry| entry.name == language)?
            .grammar
            .as_str();
        if glyph_syntax::Grammar::from_name(grammar) != Some(glyph_syntax::Grammar::Vue) {
            return None;
        }
        let text = editor.document(document).ok()?.text().clone();
        let cursor = clamped_char(
            text.slice(..),
            position.line,
            position.col,
            doc.encoding.unwrap_or(encoding),
        );
        Some(VueAsk {
            path: doc.path.clone(),
            text,
            cursor,
            root: doc.root.clone(),
        })
    }

    /// Sends Volar's waiting requests to a ready TypeScript server of the
    /// same documents; with none and none starting, answers them with
    /// nothing so Volar does not wait.
    pub(super) fn dispatch_forwards(&mut self, editor: &mut Editor) {
        let forwards = std::mem::take(&mut self.forwards);
        for mut forward in forwards {
            if forward.ts.is_some() {
                self.forwards.push(forward);
                continue;
            }
            match self.tsserver_for(&forward.volar) {
                Pick::Ready(ts) => {
                    let Some((command, args)) = forward.request.take() else {
                        continue;
                    };
                    let sent = self.send(
                        &ts,
                        Command::Tsserver {
                            volar: forward.volar.clone(),
                            id: forward.id.clone(),
                            command,
                            args,
                        },
                    );
                    if sent {
                        forward.ts = Some(ts);
                        self.forwards.push(forward);
                    } else {
                        self.send(
                            &forward.volar,
                            Command::TsserverResponse {
                                id: forward.id,
                                body: None,
                            },
                        );
                    }
                }
                Pick::Later => self.forwards.push(forward),
                Pick::Nowhere => {
                    self.no_bridge(editor, &forward.volar);
                    self.send(
                        &forward.volar,
                        Command::TsserverResponse {
                            id: forward.id,
                            body: None,
                        },
                    );
                }
            }
        }
    }

    /// The TypeScript server a Volar request goes to: another server of
    /// a document Volar has that runs `typescript.tsserverRequest`.
    fn tsserver_for(&self, volar: &ServerKey) -> Pick {
        let mut later = false;
        let others = self
            .documents
            .values()
            .filter(|doc| doc.attached(volar).is_some())
            .flat_map(|doc| doc.servers.iter())
            .filter(|attached| attached.key != *volar);
        for attached in others {
            match self
                .servers
                .get(&attached.key)
                .map(|server| (server, &server.state))
            {
                Some((server, State::Running { ready: Some(_), .. })) => {
                    if server
                        .commands
                        .iter()
                        .any(|command| command == glyph_lsp::TSSERVER_REQUEST)
                    {
                        return Pick::Ready(attached.key.clone());
                    }
                }
                Some((_, State::Running { ready: None, .. } | State::Waiting { .. })) => {
                    later = true;
                }
                Some((_, State::Stopped)) | None => {}
            }
        }
        if later { Pick::Later } else { Pick::Nowhere }
    }
}
