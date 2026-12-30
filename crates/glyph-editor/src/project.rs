//! Leaving the project for another one in the same run.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use glyph_core::Rope;

use crate::dashboard::ProjectHead;
use crate::document::DocumentId;
use crate::editor::Editor;
use crate::panels::dock::DockSide;
use crate::projects::{ProjectAt, RunProjects};
use crate::remote::{Remote, SshHosts};
use crate::request::{Request, UiRequest};
use crate::view::View;
use crate::window::WindowState;

/// Where the editor is and what it is connected to.
#[derive(Debug, Default)]
pub(crate) struct Project {
    /// The working directory buffer labels are relative to.
    working_dir: PathBuf,
    /// The directory the file picker lists.
    root: PathBuf,
    /// Shown as `~` in project labels.
    home: Option<PathBuf>,
    projects: RunProjects,
    /// Local projects whose directory was gone when the list was read.
    hidden: BTreeSet<ProjectAt>,
    head: ProjectHead,
    /// The host and connection of a remote Glyph.
    remote: Option<Remote>,
    /// The config's ssh hosts, read for the open `ssh_connect` prompt.
    ssh_hosts: SshHosts,
}

impl Project {
    pub(crate) fn working_dir(&self) -> &Path {
        &self.working_dir
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Takes both directories; true when the root moved.
    pub(crate) fn set_directories(&mut self, working: PathBuf, root: PathBuf) -> bool {
        self.working_dir = working;
        let moved = self.root != root;
        self.root = root;
        moved
    }

    pub(crate) fn home(&self) -> Option<&Path> {
        self.home.as_deref()
    }

    pub(crate) fn set_home(&mut self, home: Option<PathBuf>) {
        self.home = home;
    }

    pub(crate) const fn projects(&self) -> &RunProjects {
        &self.projects
    }

    pub(crate) const fn projects_mut(&mut self) -> &mut RunProjects {
        &mut self.projects
    }

    pub(crate) fn is_hidden(&self, at: &ProjectAt) -> bool {
        self.hidden.contains(at)
    }

    pub(crate) fn set_hidden(&mut self, hidden: BTreeSet<ProjectAt>) {
        self.hidden = hidden;
    }

    pub(crate) fn unhide(&mut self, at: &ProjectAt) {
        self.hidden.remove(at);
    }

    pub(crate) const fn head(&self) -> &ProjectHead {
        &self.head
    }

    pub(crate) const fn head_mut(&mut self) -> &mut ProjectHead {
        &mut self.head
    }

    pub(crate) const fn remote(&self) -> Option<&Remote> {
        self.remote.as_ref()
    }

    pub(crate) const fn remote_mut(&mut self) -> Option<&mut Remote> {
        self.remote.as_mut()
    }

    pub(crate) fn set_remote(&mut self, remote: Option<Remote>) {
        self.remote = remote;
    }

    pub(crate) const fn ssh_hosts(&self) -> &SshHosts {
        &self.ssh_hosts
    }

    pub(crate) const fn ssh_hosts_mut(&mut self) -> &mut SshHosts {
        &mut self.ssh_hosts
    }
}

impl Editor {
    /// Closes every document, every window but the active one and, in
    /// that one, every view, popup, picker, panel and the explorer; the
    /// marks, jump lists, locations, a pending restore and the asks
    /// waiting for answers go too. The active window keeps its id and
    /// shows one empty scratch, what `toggle_inlay_hints` chose is
    /// forgotten. History, registers, settings, the theme,
    /// the recent projects and the explorer's place per root stay, and so
    /// does every id counter, so a late answer for what was closed
    /// matches nothing.
    pub fn leave_project(&mut self) {
        let documents: Vec<DocumentId> = self.documents.keys().copied().collect();
        for id in documents {
            self.remove_document(id);
        }
        for window in std::mem::take(&mut self.parked).into_keys() {
            self.requests
                .push(Request::Ui(UiRequest::CloseWindow { window }));
        }
        self.views.clear();
        *self.histories.marks_mut() = crate::edit::jump::Marks::default();
        self.hints_toggled = None;
        self.locations.places.clear();
        self.locations.current = None;
        self.locations.touched();
        self.restoring = crate::session::Restoring::default();
        self.asks.leave();
        self.stop_shells();
        self.forget_agent_check();
        self.file_ops.leave();
        self.pickers.leave();
        self.git.leave();
        self.explorer_taken = None;
        self.forget_view_caches();
        let document = self.open_document(Rope::new(), None);
        let view = self.serials.next_view();
        self.views.insert(view, View::new(document));
        let id = self.window.id;
        let mut window = WindowState::new(id, view);
        window.explorer_state = std::mem::take(&mut self.window.explorer_state);
        window.popups.settings = self.window.popups.settings;
        for side in DockSide::ALL {
            window
                .docks
                .resize(side, self.settings.panel_settings().size(side));
        }
        self.window = window;
        self.typing = id;
        self.place_panels();
        self.stamp_focus();
        self.serials.next_diagnostics();
    }
}
