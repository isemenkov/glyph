//! Which requests a remote Glyph carries out over SFTP, keeps in memory,
//! or refuses.

use std::time::Instant;

use glyph_editor::{
    FileOpFailure, FileOpsOutcome, FileRequest, LspRequest, Request, SearchRequest, UiRequest,
};
use log::info;

use super::{App, agent, file, git, lsp, remote, search, session, shell, syntax, ui};

/// What a remote Glyph does with a request.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Route {
    /// Carried out as in a local Glyph, through the backend.
    Here,
    /// Needs the place, or a message says it is not there yet.
    Placed,
    /// Refused with this message.
    Refused(&'static str),
    /// Dropped: what answers it would find nothing remotely.
    Idle,
}

/// The route of every request in a remote Glyph. No wildcard: a new
/// request needs a decision here, so none reads a local file by a remote
/// path.
const fn route(request: &Request) -> Route {
    match request {
        Request::Git(request) => git::route(request),
        Request::Lsp(request) => lsp::route(request),
        Request::File(request) => file::route(request),
        Request::Search(request) => search::route(request),
        Request::Syntax(request) => syntax::route(request),
        Request::Remote(request) => remote::route(request),
        Request::Session(request) => session::route(request),
        Request::Shell(request) => shell::route(request),
        Request::Agent(request) => agent::route(request),
        Request::Ui(request) => ui::route(request),
    }
}

impl App {
    /// The window title: the project's name, `Glyph`, then the host in
    /// a remote Glyph.
    pub(super) fn title(&self) -> String {
        title(self.editor.project_name().as_deref(), self.backend.host())
    }

    /// Takes the requests a remote Glyph refuses or drops, and those
    /// that wait for the place; the rest is returned to be carried out.
    pub(super) fn route_remote(&mut self, request: Request) -> Option<Request> {
        if !self.backend.is_remote() {
            return Some(request);
        }
        match route(&request) {
            Route::Here => Some(request),
            Route::Placed if self.remote.place.is_some() => Some(request),
            Route::Placed => {
                if !self.remote.placing {
                    self.not_placed(&request);
                }
                None
            }
            Route::Refused(message) => {
                self.refuse(request, message);
                None
            }
            Route::Idle => {
                if let Request::Lsp(LspRequest::LanguageServer { .. }) = request
                    && !self.remote.logged_lsp()
                {
                    info!("no language servers start over ssh");
                }
                None
            }
        }
    }

    /// Answers a listing that will not get its place; while the place is
    /// being found, listings wait and are asked again with it.
    fn not_placed(&mut self, request: &Request) {
        let Some(remote) = self.editor.remote() else {
            return;
        };
        let message = remote
            .error
            .clone()
            .unwrap_or_else(|| format!("not connected to {}", remote.host));
        match request {
            Request::Search(SearchRequest::ListFiles { picker, .. }) => {
                self.editor.picker_error(*picker, &message);
            }
            Request::File(FileRequest::ListDir {
                explorer,
                generation,
                ..
            }) => {
                self.editor
                    .explorer_list_failed(*explorer, *generation, &message);
            }
            _ => {}
        }
    }

    fn refuse(&mut self, request: Request, message: &str) {
        match request {
            Request::Ui(UiRequest::OpenLog) => {
                let message = match &self.ui.log {
                    Some(path) => format!("the log is at {}", path.display()),
                    None => "no log file, logging to stderr".to_owned(),
                };
                self.editor.set_message(message);
            }
            Request::Search(SearchRequest::Grep {
                picker,
                search,
                root,
                pattern,
                options,
                documents,
            }) => {
                let job =
                    crate::grep::GrepJob::new(picker, search, root, pattern, options, documents);
                domain!(self.search.grepped(job.failed(message.to_owned())));
            }
            Request::File(
                FileRequest::ResolveFileOps { op, .. } | FileRequest::FileOp { op, .. },
            ) => {
                let failed = FileOpsOutcome {
                    failed: Some(FileOpFailure::new(message.to_owned())),
                    ..FileOpsOutcome::default()
                };
                self.editor.file_ops_done(op, failed);
            }
            Request::Lsp(LspRequest::Format { document, seq, .. }) => {
                self.editor
                    .format_result(document, seq, Err(message.into()), Instant::now());
            }
            _ => self.editor.set_message(message),
        }
    }
}

/// `<name> — Glyph — <host>`, the name and the host left out without.
fn title(name: Option<&str>, host: Option<&str>) -> String {
    let mut title = name.map_or_default(|name| format!("{name} — "));
    title.push_str("Glyph");
    if let Some(host) = host {
        title.push_str(" — ");
        title.push_str(host);
    }
    title
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use glyph_editor::{FileRequest, GitRequest, Request, SessionRequest, UiRequest};

    use super::{Route, route, title};

    #[test]
    fn title_names_the_project_then_glyph_then_the_host() {
        assert_eq!(title(None, None), "Glyph");
        assert_eq!(title(Some("glyph"), None), "glyph — Glyph");
        assert_eq!(title(None, Some("box")), "Glyph — box");
        assert_eq!(title(Some("glyph"), Some("box")), "glyph — Glyph — box");
    }

    #[test]
    fn git_and_servers_are_idle_and_writes_refused() {
        let path = PathBuf::from("/x");
        assert_eq!(
            route(&Request::Ui(UiRequest::OpenLog)),
            Route::Refused("log")
        );
        assert_eq!(
            route(&Request::Git(GitRequest::LogStop { load: 1 })),
            Route::Idle
        );
        assert_eq!(
            route(&Request::Git(GitRequest::ProjectHead {
                seq: 1,
                root: path.clone(),
            })),
            Route::Idle
        );
        assert_eq!(
            route(&Request::File(FileRequest::ListPathDir {
                seq: 1,
                dir: path
            })),
            Route::Placed
        );
        assert_eq!(
            route(&Request::Session(SessionRequest::ScanRecovery)),
            Route::Here
        );
    }
}
