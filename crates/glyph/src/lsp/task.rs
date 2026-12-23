use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glyph_config::LanguageServer;
use glyph_core::Rope;
use glyph_core::position::Encoding;
use glyph_editor::{DocumentId, FileOp, GotoKind, Prepared, ServerId};
use glyph_lsp::protocol;
use glyph_lsp::{Client, Event, Framer, Goto, Init, Position, RequestId};
use log::{debug, warn};
use smol::channel::{self, Receiver, Sender};
use smol::future::{self, FutureExt};
use smol::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use super::answer::{Answer, Asked, FormatGroup, empty_answer};
use super::convert::{core_encoding, lines_range};
use super::fault::{Fault, Tail};
use super::gather::{Kind, Waiting};
use super::hierarchy;
use super::progress::Progress;
use super::requests::{ACTION_GONE, Command, Sent};
use super::servers::{Ended, Groups, ServerKey, State, crash_reason, kill_group};
use super::{Lsp, LspDone, NOT_STARTED};
use crate::activity::{Loader, Part};
use crate::workers::Spawner;

/// How long a server's task waits for the process to end after `exit`
/// or end of output before it kills the group.
const EXIT_WAIT: Duration = Duration::from_secs(1);

/// How long the rest of a crashed server's stderr is waited for, after
/// its group is killed.
const STDERR_WAIT: Duration = Duration::from_millis(200);
const READ_CHUNK: usize = 64 * 1024;

/// One server process and its conversation, run on the workers.
pub(super) struct Task<T> {
    pub(super) key: ServerKey,
    pub(super) generation: u64,
    pub(super) config: LanguageServer,
    pub(super) commands: Receiver<Sent>,
    pub(super) events: Spawner<T>,
    pub(super) groups: Groups,
    pub(super) loader: Loader,
    pub(super) server: ServerId,
    /// Shown until the server is ready.
    pub(super) starting: Option<Part>,
}

enum Step {
    Body(Option<Vec<u8>>),
    Command(Option<Sent>),
    Progress,
}

impl<T: From<LspDone> + Send + 'static> Task<T> {
    pub(super) async fn run(mut self) -> T {
        let starting = self.starting.take();
        let ended = self.serve(starting).await;
        T::from(LspDone::Ended {
            key: self.key,
            generation: self.generation,
            ended,
        })
    }

    fn deliver(&self, event: Event) {
        self.events.deliver(T::from(LspDone::Event {
            key: self.key.clone(),
            generation: self.generation,
            event,
        }));
    }

    fn deliver_answer(&self, answer: Answer, ended: bool) {
        self.events.deliver(T::from(LspDone::Answer {
            key: self.key.clone(),
            generation: self.generation,
            answer,
            ended,
        }));
    }

    /// Answers everything waiting as the server ends, or is told to.
    fn abandon(&self, asked: &mut Asked) {
        for answer in asked.end() {
            self.deliver_answer(answer, true);
        }
    }

    async fn serve(&self, starting: Option<Part>) -> Ended {
        #[expect(
            clippy::disallowed_methods,
            reason = "a language server with its arguments from languages.toml; no text from a document or a server"
        )]
        let mut command = std::process::Command::new(&self.config.command);
        command
            .args(&self.config.args)
            .envs(&self.config.env)
            .current_dir(&self.key.root)
            .process_group(0);
        let mut command = smol::process::Command::from(command);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ended::Missing,
            Err(err) => return Ended::NotStarted(err.to_string()),
        };
        let pid = i32::try_from(child.id()).unwrap_or(i32::MAX);
        self.groups.add(pid);
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            kill_group(pid);
            self.groups.remove(pid);
            return Ended::NotStarted("no pipes to the server".to_owned());
        };
        let name = self.config.command.clone();
        let (bodies, received) = channel::unbounded::<Vec<u8>>();
        let reader = read_bodies(stdout, bodies, name.clone());
        let tail = Tail::default();
        let mut errors = BufReader::new(stderr).split(b'\n');
        let mut asked = Asked::default();
        let result = {
            let io = async {
                future::zip(reader, read_errors(&mut errors, &name, &tail)).await;
                future::pending::<io::Result<bool>>().await
            };
            let talk = self.talk(stdin, received, starting, &mut asked, &tail);
            talk.or(io).await
        };
        self.abandon(&mut asked);
        self.commands.close();
        while let Ok(sent) = self.commands.try_recv() {
            if let Some(answer) = Answer::ended(sent.command) {
                self.deliver_answer(answer, true);
            }
        }
        let exit = async { Some(child.status().await) };
        let status = exit
            .or(async {
                smol::Timer::after(EXIT_WAIT).await;
                None
            })
            .await;
        kill_group(pid);
        self.groups.remove(pid);
        let reason = match result {
            Ok(true) => return Ended::Clean,
            Ok(false) => crash_reason(None, status),
            Err(err) => crash_reason(Some(&err), status),
        };
        let rest = read_errors(&mut errors, &name, &tail);
        let late = async {
            smol::Timer::after(STDERR_WAIT).await;
        };
        rest.or(late).await;
        Ended::Crashed {
            reason,
            stderr: tail.lines(),
        }
    }

    fn init(&self) -> Init {
        Init {
            process_id: Some(std::process::id()),
            client_name: "glyph".to_owned(),
            client_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            root_uri: glyph_lsp::uri_from_path(&self.key.root).unwrap_or_default(),
            root_name: self.key.root.file_name().map_or_else(
                || "/".to_owned(),
                |name| name.to_string_lossy().into_owned(),
            ),
            initialization_options: self.config.initialization_options.clone(),
            snippet_support: self.key.snippets,
        }
    }

    /// The client's side until `exit` is sent (`true`) or the server's
    /// output ends (`false`); an error is a failed write to the server.
    async fn talk(
        &self,
        mut stdin: smol::process::ChildStdin,
        bodies: Receiver<Vec<u8>>,
        mut starting: Option<Part>,
        asked: &mut Asked,
        tail: &Tail,
    ) -> io::Result<bool> {
        let mut client = Client::new(self.init());
        let mut exited = false;
        let mut closed = false;
        let mut ending = false;
        let mut progress = Progress::new(self.loader.clone(), self.server, self.key.name());
        loop {
            let out = client.outgoing();
            if !out.is_empty() {
                stdin.write_all(&out).await.and(stdin.flush().await)?;
            }
            if exited {
                return Ok(true);
            }
            let body = async { Step::Body(bodies.recv().await.ok()) };
            // A closed channel is ready at once; polled again, it would
            // keep the server's output from being read.
            let command = async {
                if closed {
                    future::pending::<()>().await;
                }
                Step::Command(self.commands.recv().await.ok())
            };
            let due = progress.due();
            let update = async {
                match due {
                    Some(at) => smol::Timer::at(at).await,
                    None => future::pending().await,
                };
                Step::Progress
            };
            let events = match body.or(command).or(update).await {
                Step::Body(None) => return Ok(false),
                Step::Body(Some(body)) => client.receive(&body),
                Step::Command(None) => {
                    closed = true;
                    ending = true;
                    self.abandon(asked);
                    progress.end_all();
                    client.shutdown()
                }
                Step::Command(Some(Sent {
                    command: Command::Shutdown,
                    ..
                })) => {
                    drop(starting.take());
                    ending = true;
                    self.abandon(asked);
                    progress.end_all();
                    client.shutdown()
                }
                Step::Progress => {
                    progress.update(Instant::now());
                    Vec::new()
                }
                Step::Command(Some(Sent { command, .. })) if ending => {
                    if let Some(answer) = Answer::ended(command) {
                        self.deliver_answer(answer, true);
                    }
                    Vec::new()
                }
                Step::Command(Some(Sent { command, shown })) => {
                    asked.shown = shown.map(Arc::new);
                    if let Some(answer) = apply(&mut client, command, asked) {
                        self.deliver_answer(answer, false);
                    }
                    asked.shown = None;
                    Vec::new()
                }
            };
            let encoding = core_encoding(client.encoding());
            for event in events {
                exited |= event == Event::Exited;
                if matches!(event, Event::Ready { .. } | Event::Failed(_)) {
                    drop(starting.take());
                }
                self.take_event(event, encoding, asked, &mut progress, tail);
            }
        }
    }

    /// Hands on an event of the server, or the answer it is.
    fn take_event(
        &self,
        mut event: Event,
        encoding: Encoding,
        asked: &mut Asked,
        progress: &mut Progress,
        tail: &Tail,
    ) {
        match event {
            Event::Failed(reason) => {
                self.events.deliver(T::from(LspDone::Refused {
                    key: self.key.clone(),
                    generation: self.generation,
                    reason,
                    stderr: tail.lines(),
                }));
                return;
            }
            Event::Progress {
                token,
                progress: said,
            } => {
                progress.take(token, said, Instant::now());
                return;
            }
            Event::Diagnostics {
                ref uri,
                ref items,
                ref mut raw,
                ..
            } => {
                let kept = items
                    .iter()
                    .map(|item| item.range)
                    .zip(std::mem::take(raw))
                    .collect();
                asked.diagnostics.insert(uri.clone(), kept);
            }
            _ => {}
        }
        match asked.answer(event, encoding, &self.config.command) {
            Ok(Some(answer)) => self.deliver_answer(answer, false),
            Ok(None) => {}
            Err(event) => self.deliver(event),
        }
    }
}

/// The server's stderr lines into the log and `tail`, until it ends.
async fn read_errors(
    errors: &mut smol::io::Split<BufReader<smol::process::ChildStderr>>,
    name: &str,
    tail: &Tail,
) {
    while let Some(Ok(line)) = smol::stream::StreamExt::next(errors).await {
        let line = String::from_utf8_lossy(&line);
        let line = line.trim_end_matches('\r');
        debug!(target: "glyph::lsp", "{name}: {line}");
        tail.push(line);
    }
}

async fn read_bodies(
    mut stdout: smol::process::ChildStdout,
    bodies: Sender<Vec<u8>>,
    name: String,
) {
    let mut framer = Framer::new();
    let mut buffer = vec![0; READ_CHUNK];
    loop {
        let n = match stdout.read(&mut buffer).await {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        for item in framer.feed(&buffer[..n]) {
            match item {
                Ok(body) => {
                    if bodies.send(body).await.is_err() {
                        return;
                    }
                }
                Err(err) => warn!(target: "glyph::lsp", "{name}: {err}"),
            }
        }
    }
}

/// Carries out a command; an answer known at once comes back.
fn apply(client: &mut Client, command: Command, asked: &mut Asked) -> Option<Answer> {
    match command {
        Command::Open {
            uri,
            language,
            version,
            text,
        } => client.did_open(&uri, &language, version, text.chunks()),
        Command::Change {
            uri,
            version,
            changes,
        } => client.did_change(&uri, version, changes),
        Command::ChangeFull { uri, version, text } => {
            client.did_change_full(&uri, version, text.chunks());
        }
        Command::Save { uri } => client.did_save(&uri),
        Command::Close { uri } => {
            asked.diagnostics.remove(&uri);
            client.did_close(&uri);
        }
        Command::Hover {
            document,
            uri,
            seq,
            position,
            text,
        } => {
            let id = client.hover(&uri, position);
            if id.is_none() {
                return Some(empty_answer(Kind::Hover, document, seq));
            }
            let waiting = Waiting::new(Kind::Hover, seq, document, Some(text));
            asked.sent(client, id, waiting);
        }
        Command::Completion {
            document,
            uri,
            seq,
            position,
            text,
            trigger,
        } => {
            let id = client.completion(&uri, position, trigger);
            if id.is_none() {
                return Some(empty_answer(Kind::Completion, document, seq));
            }
            let waiting = Waiting::new(Kind::Completion, seq, document, Some(text));
            asked.sent(client, id, waiting);
        }
        Command::Resolve {
            document,
            seq,
            list,
            item,
        } => {
            let id = asked
                .list
                .as_ref()
                .filter(|(asked_seq, _)| *asked_seq == list)
                .and_then(|(_, items)| items.get(item))
                .and_then(|item| client.resolve(item));
            let waiting = Waiting::new(Kind::Resolve, seq, document, None);
            asked.sent(client, id, waiting);
        }
        Command::Signature {
            document,
            uri,
            seq,
            position,
            text,
            trigger,
            retrigger,
        } => {
            let active = if retrigger { asked.help.clone() } else { None };
            let id = client.signature_help(&uri, position, trigger, active);
            if id.is_none() {
                return Some(empty_answer(Kind::Signature, document, seq));
            }
            let waiting = Waiting::new(Kind::Signature, seq, document, Some(text));
            asked.sent(client, id, waiting);
        }
        command @ (Command::DocumentColors { .. }
        | Command::SemanticTokens { .. }
        | Command::InlayHints { .. }
        | Command::CodeLenses { .. }) => {
            return ask_per_document(client, command, asked);
        }
        Command::ResolveLens { document, seq, raw } => {
            return resolve_lens(client, asked, document, seq, &raw);
        }
        command @ (Command::PrepareHierarchy { .. } | Command::HierarchyLevel { .. }) => {
            return hierarchy::ask(client, asked, command);
        }
        command => return apply_edit_command(client, command, asked),
    }
    None
}

/// The lens's command asked for; none at once when the server does not
/// resolve.
fn resolve_lens(
    client: &mut Client,
    asked: &mut Asked,
    document: DocumentId,
    seq: u64,
    raw: &protocol::RawJson,
) -> Option<Answer> {
    let Some(id) = client.resolve_code_lens(raw) else {
        return Some(Answer::LensResolved {
            document,
            seq,
            result: Ok(None),
        });
    };
    let waiting = Waiting::new(Kind::ResolveLens, seq, document, None);
    asked.sent(client, Some(id), waiting);
    None
}

/// A document's colors, semantic tokens, inlay hints or code lenses, the
/// request of its kind still waiting for it cancelled.
fn ask_per_document(client: &mut Client, command: Command, asked: &mut Asked) -> Option<Answer> {
    let mut range = None;
    let (kind, document, uri, seq, text) = match command {
        Command::DocumentColors {
            document,
            uri,
            seq,
            text,
        } => (Kind::DocumentColors, document, uri, seq, text),
        Command::SemanticTokens {
            document,
            uri,
            seq,
            text,
        } => (Kind::SemanticTokens, document, uri, seq, text),
        Command::InlayHints {
            document,
            uri,
            seq,
            lines,
            text,
        } => {
            let encoding = core_encoding(client.encoding());
            range = Some(lines_range(text.slice(..), &lines, encoding));
            (Kind::InlayHints, document, uri, seq, text)
        }
        Command::CodeLenses {
            document,
            uri,
            seq,
            text,
        } => (Kind::CodeLenses, document, uri, seq, text),
        _ => return None,
    };
    let waiting = Waiting::new(kind, seq, document, Some(text));
    asked.ask_per_document(client, waiting, &uri, range)
}

/// The chosen code action resolved first when it has no edit and the
/// server resolves; at once otherwise.
fn choose_action(
    client: &mut Client,
    asked: &mut Asked,
    document: DocumentId,
    seq: u64,
    index: usize,
) -> Option<Answer> {
    let listed = asked
        .actions
        .as_ref()
        .filter(|(listed, _)| *listed == seq)
        .and_then(|(_, actions)| actions.get(index))
        .cloned();
    let Some(item) = listed else {
        return Some(Answer::Chosen {
            seq,
            result: Err(Fault::own(
                Kind::ResolveAction.what(),
                ACTION_GONE.to_owned(),
            )),
        });
    };
    let action = item.action;
    if action.edit.is_none()
        && let Some(raw) = &item.raw
        && let Some(id) = client.resolve_code_action(raw)
    {
        let waiting = Waiting {
            command: action.command,
            ..Waiting::new(Kind::ResolveAction, seq, document, None)
        };
        asked.sent(client, Some(id), waiting);
        return None;
    }
    Some(Answer::Chosen {
        seq,
        result: Ok((action.edit, action.command)),
    })
}

/// Waits for the formatting requests `ids` as one group.
fn format_group(
    client: &mut Client,
    asked: &mut Asked,
    document: DocumentId,
    seq: u64,
    text: Rope,
    ids: Vec<RequestId>,
) -> Option<Answer> {
    if ids.is_empty() {
        return Some(Answer::Formatted {
            document,
            seq,
            result: Err(Fault::own(
                Kind::Format.what(),
                "the language server cannot format this".to_owned(),
            )),
        });
    }
    asked.formats.insert(
        seq,
        FormatGroup {
            document,
            text,
            left: ids.len(),
            edits: Vec::new(),
            failed: None,
        },
    );
    for id in ids {
        asked.sent(
            client,
            Some(id),
            Waiting::new(Kind::Format, seq, document, None),
        );
    }
    None
}

/// Asks for a go-to or references request's locations; none at once
/// when the server cannot be asked.
fn ask_goto(
    client: &mut Client,
    asked: &mut Asked,
    document: DocumentId,
    uri: &str,
    seq: u64,
    kind: GotoKind,
    position: Position,
) -> Option<Answer> {
    let id = match kind {
        GotoKind::Definition => client.goto(Goto::Definition, uri, position),
        GotoKind::Declaration => client.goto(Goto::Declaration, uri, position),
        GotoKind::TypeDefinition => client.goto(Goto::TypeDefinition, uri, position),
        GotoKind::Implementation => client.goto(Goto::Implementation, uri, position),
        GotoKind::References => client.references(uri, position),
    };
    if id.is_none() {
        return Some(Answer::Locations {
            seq,
            result: Ok(Vec::new()),
        });
    }
    let waiting = Waiting {
        what: kind.feature(),
        ..Waiting::new(Kind::Navigate, seq, document, None)
    };
    asked.sent(client, id, waiting);
    None
}

/// Asks to prepare a rename or to rename; the answer at once when the
/// server cannot be asked.
fn ask_rename(client: &mut Client, command: Command, asked: &mut Asked) -> Option<Answer> {
    match command {
        Command::PrepareRename {
            document,
            uri,
            seq,
            position,
            text,
        } => {
            let id = client.prepare_rename(&uri, position);
            if id.is_none() {
                let renames = client.is_ready() && client.features().rename.is_some();
                return Some(Answer::Prepared {
                    seq,
                    result: Ok(renames.then_some(Prepared::Default)),
                });
            }
            let waiting = Waiting::new(Kind::PrepareRename, seq, document, Some(text));
            asked.sent(client, id, waiting);
        }
        Command::Rename {
            document,
            uri,
            seq,
            position,
            new_name,
        } => {
            let id = client.rename(&uri, position, &new_name);
            if id.is_none() {
                return Some(Answer::Renamed {
                    seq,
                    result: Ok(None),
                });
            }
            asked.sent(client, id, Waiting::new(Kind::Rename, seq, document, None));
        }
        _ => {}
    }
    None
}

/// Runs Volar's request on this TypeScript server, or answers Volar.
fn forward(client: &mut Client, command: Command, asked: &mut Asked) -> Option<Answer> {
    match command {
        Command::Tsserver {
            volar,
            id,
            command,
            args,
        } => match client.tsserver_request(&command, &args) {
            Some(request) => {
                asked.tsserver.insert(request, (volar, id));
            }
            None => {
                return Some(Answer::Tsserver {
                    volar,
                    id,
                    result: Ok(None),
                });
            }
        },
        Command::TsserverResponse { id, body } => client.tsserver_response(&id, body.as_ref()),
        _ => {}
    }
    None
}

/// Asks for a document's or the workspace's symbols; the answer at once
/// when the server has none.
fn apply_symbols_command(
    client: &mut Client,
    command: Command,
    asked: &mut Asked,
) -> Option<Answer> {
    match command {
        Command::DocumentSymbols {
            document,
            uri,
            seq,
            text,
        } => {
            let Some(id) = client.document_symbols(&uri) else {
                return Some(Answer::DocumentSymbols {
                    seq,
                    result: Err(Fault::own(
                        Kind::DocumentSymbols.what(),
                        "the language server has no document symbols".to_owned(),
                    )),
                });
            };
            let waiting = Waiting::new(Kind::DocumentSymbols, seq, document, Some(text));
            asked.sent(client, Some(id), waiting);
        }
        Command::WorkspaceSymbols {
            document,
            seq,
            query,
        } => {
            let Some(id) = client.workspace_symbols(&query) else {
                return Some(Answer::WorkspaceSymbols {
                    seq,
                    result: Err(Fault::own(
                        Kind::WorkspaceSymbols.what(),
                        "the language server has no workspace symbols".to_owned(),
                    )),
                });
            };
            let waiting = Waiting::new(Kind::WorkspaceSymbols, seq, document, None);
            asked.sent(client, Some(id), waiting);
        }
        _ => {}
    }
    None
}

fn apply_edit_command(client: &mut Client, command: Command, asked: &mut Asked) -> Option<Answer> {
    match command {
        Command::Goto {
            document,
            uri,
            seq,
            kind,
            position,
        } => return ask_goto(client, asked, document, &uri, seq, kind, position),
        command @ (Command::DocumentSymbols { .. } | Command::WorkspaceSymbols { .. }) => {
            return apply_symbols_command(client, command, asked);
        }
        command @ (Command::PrepareRename { .. } | Command::Rename { .. }) => {
            return ask_rename(client, command, asked);
        }
        Command::CodeActions {
            document,
            uri,
            seq,
            range,
        } => {
            let diagnostics = asked.diagnostics_at(&uri, range);
            let id = client.code_action(&uri, range, diagnostics);
            if id.is_none() {
                return Some(Answer::Actions {
                    seq,
                    result: Ok(Vec::new()),
                });
            }
            asked.sent(client, id, Waiting::new(Kind::Actions, seq, document, None));
        }
        Command::ChooseAction {
            document,
            seq,
            index,
        } => return choose_action(client, asked, document, seq, index),
        Command::Execute {
            document,
            command,
            kind,
        } => {
            let Some(id) = client.execute_command(&command) else {
                return Some(Answer::Executed {
                    result: Err(Fault::own(
                        kind.what(),
                        format!("{} is not supported", command.command),
                    )),
                });
            };
            asked.sent(client, Some(id), Waiting::new(kind, 0, document, None));
        }
        Command::Raw {
            document,
            seq,
            method,
            params,
        } => {
            let Some(id) = client.request_raw(&method, &params) else {
                return Some(Answer::Raw {
                    seq,
                    result: Err(Fault::own(Kind::Raw.what(), NOT_STARTED.to_owned())),
                });
            };
            asked.sent(
                client,
                Some(id),
                Waiting::new(Kind::Raw, seq, document, None),
            );
        }
        Command::Format {
            document,
            uri,
            seq,
            text,
            ranges,
            options,
        } => {
            let ids: Vec<RequestId> = match ranges {
                None => client.formatting(&uri, options).into_iter().collect(),
                Some(ranges) => ranges
                    .into_iter()
                    .filter_map(|range| client.range_formatting(&uri, range, options))
                    .collect(),
            };
            return format_group(client, asked, document, seq, text, ids);
        }
        Command::AnswerApplyEdit { id, result } => client.answer_apply_edit(&id, result),
        command @ (Command::Tsserver { .. } | Command::TsserverResponse { .. }) => {
            return forward(client, command, asked);
        }
        Command::WillRename { op, files } => return will_rename(client, asked, op, &files),
        Command::FileOps { done } => did_file_ops(client, &done),
        _ => {}
    }
    None
}

/// The renames the server's `willRename` filters take, as URIs.
fn will_rename(
    client: &mut Client,
    asked: &mut Asked,
    op: u64,
    files: &[(PathBuf, PathBuf)],
) -> Option<Answer> {
    let filters = client.features().file_operations.will_rename.clone();
    let renames: Vec<protocol::FileRename> = files
        .iter()
        .filter(|(from, _)| matches_path(&filters, from, from.is_dir()))
        .filter_map(|(from, to)| file_rename(from, to))
        .collect();
    match client.will_rename_files(renames) {
        Some(id) => {
            asked.renames.insert(id, op);
            None
        }
        None => Some(Answer::WillRenamed {
            op,
            result: Ok(None),
        }),
    }
}

/// `didCreateFiles`, `didRenameFiles` and `didDeleteFiles` for what the
/// server's filters take; a deleted entry is matched as file and folder.
fn did_file_ops(client: &mut Client, done: &[FileOp]) {
    let operations = client.features().file_operations.clone();
    let mut created = Vec::new();
    let mut renamed = Vec::new();
    let mut deleted = Vec::new();
    for op in done {
        match op {
            FileOp::Create { path, dir } => {
                if matches_path(&operations.did_create, path, *dir) {
                    created.extend(glyph_lsp::uri_from_path(path));
                }
            }
            FileOp::Rename { from, to } | FileOp::Move { from, to } => {
                if matches_path(&operations.did_rename, from, to.is_dir()) {
                    renamed.extend(file_rename(from, to));
                }
            }
            FileOp::Trash { path } | FileOp::Remove { path } => {
                let filters = &operations.did_delete;
                if matches_path(filters, path, false) || matches_path(filters, path, true) {
                    deleted.extend(glyph_lsp::uri_from_path(path));
                }
            }
            FileOp::Copy { to, .. } => {
                if matches_path(&operations.did_create, to, to.is_dir()) {
                    created.extend(glyph_lsp::uri_from_path(to));
                }
            }
        }
    }
    client.did_create_files(created);
    client.did_rename_files(renamed);
    client.did_delete_files(deleted);
}

fn matches_path(filters: &[glyph_lsp::FileFilter], path: &Path, dir: bool) -> bool {
    path.to_str()
        .is_some_and(|path| glyph_lsp::any_matches(filters, path, dir))
}

fn file_rename(from: &Path, to: &Path) -> Option<protocol::FileRename> {
    Some(protocol::FileRename {
        old_uri: glyph_lsp::uri_from_path(from)?,
        new_uri: glyph_lsp::uri_from_path(to)?,
    })
}

impl Lsp {
    pub(super) fn send(&self, key: &ServerKey, command: Command) -> bool {
        self.send_shown(key, command, None)
    }

    /// As `send`, `shown` ending with the answer.
    pub(super) fn send_shown(
        &self,
        key: &ServerKey,
        command: Command,
        shown: Option<Part>,
    ) -> bool {
        self.try_send(key, command, shown).is_none()
    }

    /// The command back when the server does not take it.
    pub(super) fn try_send(
        &self,
        key: &ServerKey,
        command: Command,
        shown: Option<Part>,
    ) -> Option<Command> {
        let Some(State::Running { commands, .. }) = self.servers.get(key).map(|s| &s.state) else {
            return Some(command);
        };
        commands
            .try_send(Sent { command, shown })
            .err()
            .map(|err| err.into_inner().command)
    }
}
