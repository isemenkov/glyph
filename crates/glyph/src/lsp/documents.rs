use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use glyph_config::{Language, LanguageServer, ServerFeature};
use glyph_core::Rope;
use glyph_core::position::Encoding;
use glyph_editor::{DocumentId, Editor, TextChange, WorkspaceEdit as EditorEdit};
use glyph_lsp::Sync;
use glyph_lsp::protocol::{self, Id};
use log::{debug, warn};
use semver::Version;

use super::convert::{diagnostic, lsp_change};
use super::fault::Fault;
use super::requests::Command;
use super::roots::{Roots, ServerOptions, ServerRoots, entry_root, with_options};
use super::servers::{ServerKey, State};
use super::{Lsp, LspDone, NOT_STARTED};
use crate::activity;
use crate::workers::Workers;

/// The servers asked about the renames of a file operation batch and the
/// edits gathered so far; the batch goes ahead at `deadline` without the
/// ones that did not answer.
#[derive(Debug)]
pub(super) struct RenameWait {
    pub(super) op: u64,
    pub(super) left: BTreeSet<ServerKey>,
    pub(super) edits: Vec<EditorEdit>,
    pub(super) deadline: Instant,
}

/// How long a server may take to answer `workspace/willRenameFiles`.
pub(super) const WILL_RENAME_WAIT: Duration = Duration::from_secs(1);

/// What to do once the editor applied or refused a workspace edit.
#[derive(Debug)]
pub(super) struct Follow {
    pub(super) key: ServerKey,
    pub(super) generation: u64,
    /// A `workspace/applyEdit` to answer.
    pub(super) apply: Option<Id>,
    /// A code action's command to run after its edit.
    pub(super) command: Option<(DocumentId, protocol::Command)>,
}

#[derive(Debug)]
pub(super) struct Doc {
    pub(super) uri: String,
    pub(super) path: PathBuf,
    pub(super) language: String,
    pub(super) root: PathBuf,
    /// The installed versions of the packages its language's server
    /// conditions name.
    pub(super) packages: BTreeMap<String, Option<Version>>,
    pub(super) server_roots: ServerRoots,
    pub(super) options: ServerOptions,
    /// Its servers in priority order.
    pub(super) servers: Vec<Attached>,
    /// The encoding the editor gives its changes in, while synced.
    pub(super) encoding: Option<Encoding>,
}

/// One of a document's servers.
#[derive(Debug)]
pub(super) struct Attached {
    pub(super) key: ServerKey,
    /// The language's entry, with its feature limits.
    pub(super) config: LanguageServer,
    /// The version of the last `didOpen` or `didChange`.
    pub(super) version: i32,
    /// The editor's version of the text the server has.
    pub(super) editor_version: u64,
    pub(super) open: bool,
    /// Opened while the editor already kept changes for another server,
    /// some of which it may have: the next change goes as the whole text.
    whole_next: bool,
}

impl Doc {
    pub(super) fn attached(&self, key: &ServerKey) -> Option<(usize, &Attached)> {
        self.servers
            .iter()
            .enumerate()
            .find(|(_, attached)| &attached.key == key)
    }

    /// Whether a server has it open.
    #[cfg(test)]
    pub(super) fn open(&self) -> bool {
        self.servers.iter().any(|attached| attached.open)
    }
}

impl Lsp {
    /// `:lsp-restart`: the document's servers start again, those taking
    /// options from their roots with the options asked anew.
    pub(super) fn restart_document<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        document: DocumentId,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        let servers: Vec<(ServerKey, bool)> = self.documents.get(&document).map_or_default(|doc| {
            doc.servers
                .iter()
                .map(|a| (a.key.clone(), self.root_options.wants(&a.config)))
                .collect()
        });
        if servers.is_empty() {
            editor.set_message(NOT_STARTED);
            return;
        }
        let (rooted, keys): (Vec<_>, Vec<_>) = servers.into_iter().partition(|(_, wants)| *wants);
        let rooted: Vec<ServerKey> = rooted.into_iter().map(|(key, _)| key).collect();
        let keys: Vec<ServerKey> = keys.into_iter().map(|(key, _)| key).collect();
        let mut commands = self.find_options_again(editor, workers, &rooted);
        commands.extend(self.restarted(editor, workers, &keys));
        if !commands.is_empty() {
            editor.say_of_server(format!("restarting {}", commands.join(", ")));
        }
    }

    /// A server answered about the renames, or is gone.
    pub(super) fn renamed(
        &mut self,
        editor: &mut Editor,
        key: &ServerKey,
        op: u64,
        result: Result<Option<protocol::WorkspaceEdit>, Fault>,
    ) {
        let edit = match result {
            Ok(Some(edit)) => match self.editor_edit(editor, key, edit) {
                Ok(edit) => Some(edit),
                Err(message) => {
                    warn!("{}: rename edit not applied: {message}", key.command);
                    None
                }
            },
            Ok(None) => None,
            Err(fault) => {
                warn!("{}", fault.line(&key.name()));
                None
            }
        };
        let Some(wait) = self.renames.as_mut().filter(|wait| wait.op == op) else {
            return;
        };
        if !wait.left.remove(key) {
            return;
        }
        wait.edits.extend(edit);
        if wait.left.is_empty()
            && let Some(wait) = self.renames.take()
        {
            editor.will_rename_result(wait.op, wait.edits);
        }
    }

    pub(super) fn attach<T>(
        &mut self,
        editor: &mut Editor,
        workers: &Workers<T>,
        document: DocumentId,
        path: &Path,
        language: &Language,
        roots: Roots,
    ) where
        T: From<LspDone> + Send + 'static,
    {
        let Roots {
            root,
            packages,
            servers: server_roots,
            options,
        } = roots;
        let wanted = editor
            .document(document)
            .is_ok_and(|doc| doc.has_language_server() && doc.path() == Some(path));
        let Some(uri) = glyph_lsp::uri_from_path(path) else {
            return;
        };
        if !wanted || self.quitting {
            return;
        }
        let servers = self.attached_servers(language, &root, &server_roots, &options, &packages);
        if servers.is_empty() {
            return;
        }
        let configs: Vec<(ServerKey, LanguageServer)> = servers
            .iter()
            .map(|attached| (attached.key.clone(), attached.config.clone()))
            .collect();
        self.documents.insert(
            document,
            Doc {
                uri,
                path: path.to_path_buf(),
                language: language.name.clone(),
                root,
                packages,
                server_roots,
                options,
                servers,
                encoding: None,
            },
        );
        self.stale = true;
        let starting = self.loader.group(activity::starting);
        let _together = starting.hold();
        for (key, config) in configs {
            self.serve(editor, workers, &key, config, &starting);
        }
    }

    /// The language's servers that run where `packages` are installed,
    /// each in the root of its own markers or else `root`, a server named
    /// twice once; one whose markers are required and not found does not
    /// run. Each takes the options its root gave it.
    pub(super) fn attached_servers(
        &self,
        language: &Language,
        root: &Path,
        server_roots: &ServerRoots,
        options: &ServerOptions,
        packages: &BTreeMap<String, Option<Version>>,
    ) -> Vec<Attached> {
        let mut servers: Vec<Attached> = Vec::new();
        for config in &language.language_servers {
            if !config.applies(|name| packages.get(name).cloned().flatten()) {
                continue;
            }
            let Some(root) = entry_root(language, config, root, server_roots) else {
                continue;
            };
            let config = &with_options(
                config,
                options
                    .get(&(config.command.clone(), root.to_path_buf()))
                    .and_then(Option::as_ref),
            );
            let key = ServerKey::new(config, root.to_path_buf(), self.snippets);
            if servers.iter().any(|attached| attached.key == key) {
                continue;
            }
            servers.push(Attached {
                key,
                config: config.clone(),
                version: 0,
                editor_version: 0,
                open: false,
                whole_next: false,
            });
        }
        servers
    }

    /// Closes the document on each server it is open on and drops what
    /// they said about it.
    pub(super) fn close_everywhere(&mut self, editor: &mut Editor, document: DocumentId) {
        let Some(doc) = self.documents.get_mut(&document) else {
            return;
        };
        for attached in &mut doc.servers {
            if attached.open
                && let Some(State::Running { commands, .. }) =
                    self.servers.get(&attached.key).map(|server| &server.state)
            {
                let close = Command::Close {
                    uri: doc.uri.clone(),
                };
                commands.try_send(close.into()).ok();
            }
            attached.open = false;
        }
        doc.encoding = None;
        editor.unsync(document);
        editor.set_diagnostics(document, Vec::new()).ok();
        editor.set_server_states(document, Vec::new());
    }

    /// The server's documents are closed for it: its diagnostics
    /// cleared, changes no longer kept once no server has them.
    pub(super) fn forget_documents(&mut self, editor: &mut Editor, key: &ServerKey) {
        let ids: Vec<DocumentId> = self.documents.keys().copied().collect();
        for id in ids {
            let Some(doc) = self.documents.get_mut(&id) else {
                continue;
            };
            let Some(index) = doc.servers.iter().position(|attached| &attached.key == key) else {
                continue;
            };
            doc.servers[index].open = false;
            let still = doc.servers.iter().any(|attached| attached.open);
            if !still {
                doc.encoding = None;
                editor.unsync(id);
            }
            editor.set_server_diagnostics(id, index, Vec::new()).ok();
            if still {
                let features = self.features_of(id);
                editor.set_server_features(id, features).ok();
            }
        }
    }

    pub(super) fn follow(&mut self, follow: Follow) -> u64 {
        self.next_token += 1;
        self.follows.insert(self.next_token, follow);
        self.next_token
    }

    /// Opens every document of the server not open yet, with its text now.
    pub(super) fn open_waiting(
        &mut self,
        editor: &mut Editor,
        key: &ServerKey,
        (encoding, sync): (Encoding, Sync),
    ) {
        let mut opens = Vec::new();
        let mut opened = Vec::new();
        for (&id, doc) in &mut self.documents {
            let Some(index) = doc
                .servers
                .iter()
                .position(|attached| &attached.key == key && !attached.open)
            else {
                continue;
            };
            let Ok(text) = editor.document(id).map(|d| d.text().clone()) else {
                continue;
            };
            let attached = &mut doc.servers[index];
            if sync != Sync::None {
                if doc.encoding.is_none() {
                    editor.sync(id, encoding).ok();
                    doc.encoding = Some(encoding);
                } else {
                    attached.whole_next = true;
                }
            }
            attached.open = true;
            attached.version += 1;
            attached.editor_version = editor
                .document(id)
                .map_or(0, glyph_editor::Document::version);
            opens.push(Command::Open {
                uri: doc.uri.clone(),
                language: doc.language.clone(),
                version: attached.version,
                text,
            });
            opened.push(id);
        }
        for id in opened {
            let features = self.features_of(id);
            editor.set_server_features(id, features).ok();
        }
        for open in opens {
            self.send(key, open);
        }
    }

    /// The editor's changes to each open server: as given to one keeping
    /// them in the encoding they came in, as the whole text to the others.
    pub(super) fn change(
        &mut self,
        document: DocumentId,
        editor_version: u64,
        changes: &[TextChange],
        text: &Rope,
    ) {
        let Some(doc) = self.documents.get_mut(&document) else {
            return;
        };
        let mut sends = Vec::new();
        for attached in doc.servers.iter_mut().filter(|attached| attached.open) {
            let Some(State::Running {
                ready: Some((encoding, sync)),
                ..
            }) = self.servers.get(&attached.key).map(|server| &server.state)
            else {
                continue;
            };
            if *sync == Sync::None {
                continue;
            }
            attached.version += 1;
            attached.editor_version = editor_version;
            let (uri, version) = (doc.uri.clone(), attached.version);
            let whole =
                *sync == Sync::Full || attached.whole_next || doc.encoding != Some(*encoding);
            attached.whole_next = false;
            let command = if whole {
                Command::ChangeFull {
                    uri,
                    version,
                    text: text.clone(),
                }
            } else {
                Command::Change {
                    uri,
                    version,
                    changes: changes.iter().cloned().map(lsp_change).collect(),
                }
            };
            sends.push((attached.key.clone(), command));
        }
        for (key, command) in sends {
            self.send(&key, command);
        }
    }

    pub(super) fn diagnostics(
        &self,
        editor: &mut Editor,
        key: &ServerKey,
        uri: &str,
        version: Option<i32>,
        items: &[glyph_lsp::Diagnostic],
    ) {
        let Some(path) = glyph_lsp::path_from_uri(uri) else {
            debug!("diagnostics for {uri}, not a file");
            return;
        };
        let Some((id, index, attached)) = self.documents.iter().find_map(|(&id, doc)| {
            doc.attached(key)
                .filter(|(_, attached)| attached.open && doc.path == path)
                .map(|(index, attached)| (id, index, attached))
        }) else {
            return;
        };
        if version.is_some_and(|version| version < attached.version)
            || !attached.config.uses(ServerFeature::Diagnostics)
        {
            return;
        }
        let Some(State::Running {
            ready: Some((encoding, _)),
            ..
        }) = self.servers.get(key).map(|server| &server.state)
        else {
            return;
        };
        let Ok(text) = editor.document(id).map(|d| d.text().clone()) else {
            return;
        };
        let converted = items
            .iter()
            .map(|item| diagnostic(text.slice(..), item, *encoding))
            .collect();
        editor.set_server_diagnostics(id, index, converted).ok();
    }

    /// A `workspace/<feature>/refresh`: `again` for each document open
    /// on the server that uses it for `feature`.
    pub(super) fn refresh(
        &self,
        key: &ServerKey,
        feature: ServerFeature,
        mut again: impl FnMut(DocumentId),
    ) {
        for (&id, doc) in &self.documents {
            let used = doc
                .attached(key)
                .is_some_and(|(_, attached)| attached.open && attached.config.uses(feature));
            if used {
                again(id);
            }
        }
    }
}
