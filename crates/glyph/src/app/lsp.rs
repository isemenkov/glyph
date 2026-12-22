use std::thread;
use std::time::{Duration, Instant};

use glyph_config::{Experiments, Languages};
use glyph_editor::{Editor, LspRequest};

use super::ssh::Route;
use super::{Ctx, Then};
use crate::activity::{Loader, Shown};
use crate::laravel::Laravel;
use crate::lsp::{Groups, Lsp, LspDone};
use crate::outcome::Outcome;

/// How long quitting waits for the language servers to exit before
/// their process groups are killed.
const SERVER_EXIT_WAIT: Duration = Duration::from_secs(1);

/// The language servers and what Laravel projects tell them.
#[derive(Debug)]
pub(super) struct LspDomain {
    pub(super) servers: Lsp,
    laravel: Laravel,
}

impl LspDomain {
    pub(super) fn new(
        groups: &Groups,
        editor: &Editor,
        experiments: &Experiments,
        loader: &Loader,
    ) -> Self {
        let laravel = Laravel::new(groups.clone());
        let mut servers = Lsp::new(groups.clone());
        laravel.configure(&mut servers, experiments);
        servers.set_loader(loader.clone());
        servers.set_snippets(snippets(editor));
        Self { servers, laravel }
    }

    /// Takes the experiments and `languages` of a config read, `changed`
    /// when those are not the ones in use; the names of the servers it
    /// restarts.
    pub(super) fn configure(
        &mut self,
        ctx: &mut Ctx<'_>,
        experiments: &Experiments,
        languages: &Languages,
        changed: bool,
    ) -> Vec<String> {
        self.laravel.configure(&mut self.servers, experiments);
        let snippets = snippets(ctx.editor);
        if !changed && snippets == self.servers.snippets() {
            return Vec::new();
        }
        self.servers.set_snippets(snippets);
        self.servers.reconfigure(ctx.editor, ctx.workers, languages)
    }

    pub(super) fn finished(&mut self, ctx: &mut Ctx<'_>, done: LspDone) {
        self.servers.finished(ctx.editor, ctx.workers, done);
        ctx.then(Then::Redraw);
    }

    pub(super) fn tick(&mut self, ctx: &mut Ctx<'_>, now: Instant) {
        if self.servers.tick(ctx.editor, ctx.workers, now) {
            ctx.then(Then::Requests);
            ctx.then(Then::Redraw);
        }
    }

    pub(super) fn request(&mut self, ctx: &mut Ctx<'_>, request: LspRequest) {
        match request {
            LspRequest::Run { command, document } => {
                self.laravel
                    .run(&mut self.servers, ctx.editor, command, document);
            }
            LspRequest::WillRenameFiles { op, files } => {
                self.servers
                    .will_rename(ctx.editor, op, &files, Instant::now());
            }
            request @ (LspRequest::LanguageServer { .. }
            | LspRequest::DidChange { .. }
            | LspRequest::DidSave { .. }
            | LspRequest::DidClose { .. }
            | LspRequest::Hover { .. }
            | LspRequest::Completion { .. }
            | LspRequest::Resolve { .. }
            | LspRequest::SignatureHelp { .. }
            | LspRequest::RestartLanguageServer { .. }
            | LspRequest::DocumentSymbols { .. }
            | LspRequest::WorkspaceSymbols { .. }
            | LspRequest::Goto { .. }
            | LspRequest::PrepareHierarchy { .. }
            | LspRequest::HierarchyLevel { .. }
            | LspRequest::PrepareRename { .. }
            | LspRequest::Rename { .. }
            | LspRequest::CodeActions { .. }
            | LspRequest::ChooseAction { .. }
            | LspRequest::Format { .. }
            | LspRequest::EditDone { .. }
            | LspRequest::DocumentColors { .. }
            | LspRequest::SemanticTokens { .. }
            | LspRequest::InlayHints { .. }
            | LspRequest::CodeLenses { .. }
            | LspRequest::ResolveCodeLenses { .. }
            | LspRequest::RunCodeLens { .. }) => {
                self.servers.request(ctx.editor, ctx.workers, request);
            }
        }
    }

    /// Asks every language server to exit, waits for them at most
    /// `SERVER_EXIT_WAIT`, then kills their process groups.
    pub(super) fn stop(&mut self, ctx: &mut Ctx<'_>) {
        self.servers.shutdown();
        let deadline = Instant::now() + SERVER_EXIT_WAIT;
        while self.servers.running() && Instant::now() < deadline {
            for outcome in ctx.workers.take() {
                if let Outcome::Lsp(done) = outcome {
                    self.servers.finished(ctx.editor, ctx.workers, done);
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        self.servers.kill_all();
    }
}

/// Whether the servers may answer with snippets.
fn snippets(editor: &Editor) -> bool {
    editor.experiment(glyph_editor::edit::snippet::EXPERIMENT)
}

pub(crate) fn shown(request: &LspRequest) -> Shown {
    match request {
        LspRequest::Format { document, .. } => Shown::Formatting(*document),
        LspRequest::WillRenameFiles { .. } => Shown::Followed,
        LspRequest::Hover { .. } => Shown::Asked("hover"),
        LspRequest::Goto { kind, .. } => Shown::Asked(kind.feature()),
        LspRequest::PrepareHierarchy { kind, .. } => Shown::Asked(kind.feature()),
        LspRequest::PrepareRename { .. } | LspRequest::Rename { .. } => Shown::Asked("rename"),
        LspRequest::CodeActions { .. } => Shown::Asked("code actions"),
        LspRequest::ChooseAction { .. } => Shown::Asked("code action"),
        LspRequest::DocumentSymbols { .. }
        | LspRequest::WorkspaceSymbols { .. }
        | LspRequest::HierarchyLevel { .. } => Shown::Rows,
        LspRequest::LanguageServer { .. }
        | LspRequest::DidChange { .. }
        | LspRequest::DidSave { .. }
        | LspRequest::DidClose { .. }
        | LspRequest::RestartLanguageServer { .. }
        | LspRequest::Run { .. }
        | LspRequest::Completion { .. }
        | LspRequest::Resolve { .. }
        | LspRequest::SignatureHelp { .. }
        | LspRequest::DocumentColors { .. }
        | LspRequest::SemanticTokens { .. }
        | LspRequest::InlayHints { .. }
        | LspRequest::CodeLenses { .. }
        | LspRequest::ResolveCodeLenses { .. }
        | LspRequest::RunCodeLens { .. }
        | LspRequest::EditDone { .. } => Shown::Nothing,
    }
}

pub(super) const fn route(request: &LspRequest) -> Route {
    match request {
        LspRequest::DidChange { .. }
        | LspRequest::DidSave { .. }
        | LspRequest::DidClose { .. }
        | LspRequest::RestartLanguageServer { .. }
        | LspRequest::Run { .. }
        | LspRequest::Hover { .. }
        | LspRequest::Completion { .. }
        | LspRequest::Resolve { .. }
        | LspRequest::SignatureHelp { .. }
        | LspRequest::DocumentSymbols { .. }
        | LspRequest::DocumentColors { .. }
        | LspRequest::SemanticTokens { .. }
        | LspRequest::InlayHints { .. }
        | LspRequest::CodeLenses { .. }
        | LspRequest::ResolveCodeLenses { .. }
        | LspRequest::RunCodeLens { .. }
        | LspRequest::WorkspaceSymbols { .. }
        | LspRequest::Goto { .. }
        | LspRequest::PrepareHierarchy { .. }
        | LspRequest::HierarchyLevel { .. }
        | LspRequest::PrepareRename { .. }
        | LspRequest::Rename { .. }
        | LspRequest::CodeActions { .. }
        | LspRequest::ChooseAction { .. }
        | LspRequest::EditDone { .. }
        | LspRequest::WillRenameFiles { .. } => Route::Here,
        LspRequest::Format { .. } => Route::Refused("formatting is not available over ssh"),
        LspRequest::LanguageServer { .. } => Route::Idle,
    }
}
