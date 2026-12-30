//! Language servers: one process per (server settings, root), shared by
//! every language with those settings, each driven by one async task on
//! the workers that owns its `glyph_lsp::Client`. The UI
//! thread sends ropes and change lists and gets typed events back; all
//! JSON is encoded and decoded in the task. A document may have several
//! servers: diagnostics, completion, code actions and code lenses are
//! merged from all of them, other answers come from the first that has one, and Volar's
//! TypeScript requests are forwarded to the document's TypeScript server.

mod answer;
mod component;
mod convert;
mod documents;
mod fault;
mod gather;
mod hierarchy;
mod lenses;
mod progress;
mod requests;
mod roots;
mod servers;
mod task;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use glyph_config::{Language, LanguageServer, Languages};
use glyph_core::ChangeSet;
use glyph_core::position::LineCol;
use glyph_editor::lsp::symbols::WorkspaceSymbolRow;
use glyph_editor::{
    DocumentId, Editor, FileOp, GotoKind, HierarchyRow, Location as NavLocation, LspRequest,
    ServerFailure,
};
use glyph_lsp::Event;
use glyph_lsp::protocol::RawJson;
use log::warn;
use semver::Version;

use crate::activity::{self, Group, Loader};
use crate::workers::Workers;
use answer::Answer;
use documents::{Doc, Follow, RenameWait, WILL_RENAME_WAIT};
use gather::{Forward, Gather, Parts, Route};
use lenses::Lenses;
use requests::Command;
use roots::{Hook, ServerOptions, ServerRoots, entry_root, find_servers};
use servers::{Ended, Server, ServerKey, State};

pub(crate) use fault::Tail;
pub(crate) use roots::RootOptions;
pub(crate) use servers::{Groups, kill_group};

/// A result for the UI thread.
#[derive(Debug)]
pub(crate) enum LspDone {
    Root {
        document: DocumentId,
        path: PathBuf,
        language: Language,
        root: PathBuf,
        /// The installed versions of the packages its servers' conditions
        /// name.
        packages: BTreeMap<String, Option<Version>>,
        server_roots: ServerRoots,
        options: ServerOptions,
    },
    Event {
        key: ServerKey,
        generation: u64,
        event: Event,
    },
    Answer {
        key: ServerKey,
        generation: u64,
        answer: Answer,
        /// The server ended before answering: taken also after another
        /// one started in its place.
        ended: bool,
    },
    /// The server refused `initialize`.
    Refused {
        key: ServerKey,
        generation: u64,
        reason: String,
        stderr: Vec<String>,
    },
    Ended {
        key: ServerKey,
        generation: u64,
        ended: Ended,
    },
    /// The locations of a go-to answer, files read where needed.
    Located {
        seq: u64,
        result: Result<Vec<NavLocation>, ServerFailure>,
    },
    /// The workspace symbols of an answer, files read where needed.
    SymbolsLocated {
        seq: u64,
        result: Result<Vec<WorkspaceSymbolRow>, ServerFailure>,
    },
    /// The symbols of a hierarchy's answer, files read where needed.
    HierarchyLocated {
        seq: u64,
        result: Result<Vec<HierarchyRow>, ServerFailure>,
    },
    /// An external formatter's answer.
    Formatted {
        document: DocumentId,
        seq: u64,
        result: Result<ChangeSet, ServerFailure>,
    },
}

/// What a raw request's answer is handed to with the server's root:
/// the server's answer, or why there is none as the status bar says it.
pub(crate) type RawThen = Box<dyn FnOnce(&mut Editor, &Path, Result<RawJson, String>)>;

/// The raw requests waiting for their answers, by seq.
#[derive(Default)]
struct RawWaits(BTreeMap<u64, RawThen>);

impl std::fmt::Debug for RawWaits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

/// Every server and the documents each one has.
#[derive(Debug, Default)]
pub(crate) struct Lsp {
    servers: BTreeMap<ServerKey, Server>,
    documents: BTreeMap<DocumentId, Doc>,
    groups: Groups,
    quitting: bool,
    follows: BTreeMap<u64, Follow>,
    next_token: u64,
    next_server: u64,
    /// Numbers every start across keys, so the last messages of a
    /// stopped server never reach a later one on its key.
    next_generation: u64,
    renames: Option<RenameWait>,
    /// Whether servers start told completion items may be snippets.
    snippets: bool,
    gathers: BTreeMap<Route, Gather>,
    /// The servers of the last completion list, for resolving its items.
    completion_parts: Option<(u64, Parts)>,
    /// The servers of the last code action list, for choosing one.
    action_parts: Option<(u64, Parts)>,
    /// The code lenses each document's editor shows.
    lenses: BTreeMap<DocumentId, Lenses>,
    /// The number of the last lens resolved.
    next_lens: u64,
    forwards: Vec<Forward>,
    /// The last go-to or references request: its seq, document, kind
    /// and position.
    goto_ask: Option<(u64, DocumentId, GotoKind, LineCol)>,
    loader: Loader,
    /// What shows the newest request of each kind that shows.
    asking: BTreeMap<Route, Group>,
    /// What the request being carried out asks, for what shows it.
    what: Option<&'static str>,
    /// The answers to what could not be sent, given once the request was
    /// carried out.
    unsent: Vec<(ServerKey, Answer)>,
    /// Whether the editor is to be told of the servers' states.
    stale: bool,
    root_options: Hook,
    raw: RawWaits,
    next_raw: u64,
}

const NOT_STARTED: &str = "the language server has not started yet";
pub(crate) const NO_SUCH_SERVER: &str = "no such language server for this file";

impl Lsp {
    pub(crate) fn new(groups: Groups) -> Self {
        Self {
            groups,
            ..Self::default()
        }
    }

    /// Gives servers options from their project roots; `None` stops it
    /// for servers started from now on.
    pub(crate) fn set_root_options(&mut self, hook: Option<Arc<dyn RootOptions>>) {
        self.root_options = Hook(hook);
    }

    /// Sends `method` with `params` to the first server of `document`
    /// whose entry `wants`; `then` gets the answer. Says why when no
    /// such server runs.
    pub(crate) fn request_raw(
        &mut self,
        document: DocumentId,
        wants: impl Fn(&LanguageServer) -> bool,
        method: &str,
        params: serde_json::Value,
        then: RawThen,
    ) -> Result<(), &'static str> {
        let key = self
            .documents
            .get(&document)
            .and_then(|doc| doc.servers.iter().find(|attached| wants(&attached.config)))
            .map(|attached| attached.key.clone())
            .ok_or(NO_SUCH_SERVER)?;
        self.next_raw += 1;
        let seq = self.next_raw;
        let command = Command::Raw {
            document,
            seq,
            method: method.to_owned(),
            params,
        };
        if !self.send(&key, command) {
            return Err(NOT_STARTED);
        }
        self.raw.0.insert(seq, then);
        Ok(())
    }

    /// Shows servers starting and what they are asked in `loader`.
    pub(crate) fn set_loader(&mut self, loader: Loader) {
        self.loader = loader;
    }

    pub(crate) const fn snippets(&self) -> bool {
        self.snippets
    }

    /// Whether servers started from now on are told about snippets;
    /// `reconfigure` restarts the running ones.
    pub(crate) const fn set_snippets(&mut self, on: bool) {
        self.snippets = on;
    }

    /// Carries out a language server request of the editor. `Run` and
    /// `WillRenameFiles` have their own ways in and are ignored.
    pub(crate) fn request<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        request: LspRequest,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        self.carry_out(editor, workers, request);
        for (key, answer) in std::mem::take(&mut self.unsent) {
            self.take_answer(editor, workers, &key, 0, answer);
        }
        self.tell(editor);
    }

    /// Takes a result of a job this started.
    pub(crate) fn finished<T>(&mut self, editor: &mut Editor, workers: &Workers<T>, done: LspDone)
    where
        T: From<LspDone> + Send + 'static,
    {
        self.take(editor, workers, done);
        self.tell(editor);
    }

    /// When the next waiting server is due to start again.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.servers
            .values()
            .filter_map(|server| match server.state {
                State::Waiting { until } => Some(until),
                State::Running { .. } | State::Stopped => None,
            })
            .chain(self.renames.as_ref().map(|wait| wait.deadline))
            .min()
    }

    /// Asks the ready servers about the renames of batch `op`; the
    /// editor gets their edits once all answered or the wait is over, at
    /// once when no server runs.
    pub(crate) fn will_rename(
        &mut self,
        editor: &mut Editor,
        op: u64,
        files: &[(PathBuf, PathBuf)],
        now: Instant,
    ) {
        if let Some(wait) = self.renames.take() {
            editor.will_rename_result(wait.op, wait.edits);
        }
        let left: BTreeSet<ServerKey> = self
            .servers
            .iter()
            .filter(|(_, server)| matches!(server.state, State::Running { ready: Some(_), .. }))
            .map(|(key, _)| key.clone())
            .collect();
        if left.is_empty() {
            editor.will_rename_result(op, Vec::new());
            return;
        }
        for key in &left {
            self.send(
                key,
                Command::WillRename {
                    op,
                    files: files.to_vec(),
                },
            );
        }
        self.renames = Some(RenameWait {
            op,
            left,
            edits: Vec::new(),
            deadline: now + WILL_RENAME_WAIT,
        });
    }

    /// The `did*` notifications of a finished batch to every ready
    /// server; each keeps those its filters take.
    pub(crate) fn did_file_ops(&self, done: &[FileOp]) {
        if done.is_empty() {
            return;
        }
        for (key, server) in &self.servers {
            if matches!(server.state, State::Running { ready: Some(_), .. }) {
                self.send(
                    key,
                    Command::FileOps {
                        done: done.to_vec(),
                    },
                );
            }
        }
    }

    /// Starts the waiting servers whose time has come.
    /// Also ends the wait for rename edits past its deadline; true when
    /// the editor got them.
    pub(crate) fn tick<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        now: Instant,
    ) -> bool
    where
        T: From<LspDone> + Send + 'static,
    {
        let due: Vec<ServerKey> = self
            .servers
            .iter()
            .filter(|(_, server)| matches!(server.state, State::Waiting { until } if until <= now))
            .map(|(key, _)| key.clone())
            .collect();
        let starting = self.loader.group(activity::starting);
        let _together = starting.hold();
        for key in due {
            self.start(editor, workers, &key, &starting);
        }
        if let Some(wait) = self.renames.take_if(|wait| wait.deadline <= now) {
            for key in &wait.left {
                warn!(
                    "{}: no answer to willRenameFiles in time; moving without its edit",
                    key.command
                );
            }
            editor.will_rename_result(wait.op, wait.edits);
            self.tell(editor);
            return true;
        }
        self.tell(editor);
        false
    }

    /// Asks every server to shut down; nothing restarts after this.
    pub(crate) fn shutdown(&mut self) {
        self.quitting = true;
        for server in self.servers.values_mut() {
            match &server.state {
                State::Running { commands, .. } => {
                    commands.try_send(Command::Shutdown.into()).ok();
                }
                State::Waiting { .. } => server.state = State::Stopped,
                State::Stopped => {}
            }
        }
    }

    /// Stops every server for a switch to another project; what they
    /// were asked and still answer is dropped, and servers start again as
    /// documents of the new project open.
    pub(crate) fn stop_all(&mut self, editor: &mut Editor) {
        let keys: Vec<ServerKey> = self.servers.keys().cloned().collect();
        for key in keys {
            self.stop(editor, &key);
        }
        self.documents.clear();
        self.follows.clear();
        self.renames = None;
        self.gathers.clear();
        self.completion_parts = None;
        self.action_parts = None;
        self.forwards.clear();
        for group in std::mem::take(&mut self.asking).into_values() {
            group.end();
        }
        self.stale = true;
        self.tell(editor);
    }

    /// Whether a server's task still runs.
    pub(crate) fn running(&self) -> bool {
        self.servers
            .values()
            .any(|server| matches!(server.state, State::Running { .. }))
    }

    pub(crate) fn kill_all(&self) {
        self.groups.kill_all();
    }

    /// After the languages changed: each document goes to the servers of
    /// its language's new settings, or none when the language has no
    /// server any more; a server left without documents stops. The
    /// commands of the servers started for moved documents, in key
    /// order.
    pub(crate) fn reconfigure<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        languages: &Languages,
    ) -> Vec<String>
    where
        T: From<LspDone> + Send + 'static,
    {
        if self.quitting {
            return Vec::new();
        }
        let mut moved: BTreeMap<ServerKey, LanguageServer> = BTreeMap::new();
        let mut dropped = Vec::new();
        let mut again = Vec::new();
        let ids: Vec<DocumentId> = self.documents.keys().copied().collect();
        for id in ids {
            let Some(doc) = self.documents.get(&id) else {
                continue;
            };
            let Some(language) = languages
                .iter()
                .find(|language| language.name == doc.language)
                .filter(|language| !language.language_servers.is_empty())
            else {
                dropped.push(id);
                continue;
            };
            let unread = language
                .language_servers
                .iter()
                .flat_map(|server| server.when_package.iter().chain(&server.unless_package))
                .any(|package| !doc.packages.contains_key(&package.name))
                || language
                    .language_servers
                    .iter()
                    .filter_map(|server| server.markers(language))
                    .any(|markers| !doc.server_roots.contains_key(markers))
                || language.language_servers.iter().any(|server| {
                    self.root_options.wants(server)
                        && entry_root(language, server, &doc.root, &doc.server_roots).is_some_and(
                            |root| {
                                !doc.options
                                    .contains_key(&(server.command.clone(), root.to_path_buf()))
                            },
                        )
                });
            if unread {
                again.push((id, doc.path.clone(), language.clone()));
                dropped.push(id);
                continue;
            }
            let servers = self.attached_servers(
                language,
                &doc.root,
                &doc.server_roots,
                &doc.options,
                &doc.packages,
            );
            let same = servers.len() == doc.servers.len()
                && servers
                    .iter()
                    .zip(&doc.servers)
                    .all(|(new, old)| new.key == old.key && new.config == old.config);
            if same {
                continue;
            }
            self.close_everywhere(editor, id);
            for attached in &servers {
                moved.insert(attached.key.clone(), attached.config.clone());
            }
            if let Some(doc) = self.documents.get_mut(&id) {
                doc.servers = servers;
            }
        }
        for id in dropped {
            self.close_everywhere(editor, id);
            self.documents.remove(&id);
        }
        let unused: Vec<ServerKey> = self
            .servers
            .keys()
            .filter(|key| {
                !self
                    .documents
                    .values()
                    .any(|doc| doc.attached(key).is_some())
            })
            .cloned()
            .collect();
        for key in unused {
            self.stop(editor, &key);
        }
        let mut restarted = Vec::new();
        let starting = self.loader.group(activity::starting);
        let _together = starting.hold();
        for (key, config) in moved {
            if !self.servers.contains_key(&key) {
                restarted.push(config.command.clone());
            }
            self.serve(editor, workers, &key, config, &starting);
        }
        for (id, path, language) in again {
            find_servers(workers, id, path, language, self.root_options.clone());
        }
        self.stale = true;
        self.tell(editor);
        restarted
    }
}
