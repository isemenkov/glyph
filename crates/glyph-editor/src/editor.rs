use std::collections::{BTreeMap, VecDeque};
use std::num::NonZeroUsize;
use std::ops;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use glyph_config::{Experiments, Languages, Snippet};
use glyph_core::search::{Found, Query};
use glyph_core::{Rope, RopeSlice, Selection};
use glyph_syntax::{LanguageNames, Span};

use crate::activity::{Activities, Loading};
use crate::agent::Agents;
use crate::clock::Clock;
use crate::command::{Command, Registry};
use crate::commands::{self, Placement};
use crate::document::{Document, DocumentId};
use crate::error::EditorError;
use crate::git::GitStates;
use crate::input::KeyPress;
use crate::keymap::Keymap;
use crate::lsp::inlays::Inlay;
use crate::lsp::inline_diagnostics::InlineDiagnostics;
use crate::lsp::server_messages::{ServerMessages, ServerStatus};
use crate::mode::Mode;
use crate::navigate::Asks;
use crate::panels::locations::Locations;
use crate::pickers::PickerState;
use crate::project::Project;
use crate::prompt::{Prompt, PromptKind, SearchKind};
use crate::request::Request;
use crate::rows::Top;
use crate::session::Restoring;
use crate::shell::ShellState;
use crate::view::{View, ViewId};
use crate::window::{WindowId, WindowState};

mod caches;
mod documents;
mod highlight;
mod history;
mod input;
mod prompt;
mod rows;
mod search;
mod serials;
mod settings;
mod spots;
mod views;

use caches::ViewCaches;
pub(crate) use highlight::highlight_lines;
use highlight::language_names;
use history::Histories;
pub use prompt::{Choice, Choices};
use serials::Serials;
use settings::Settings;

/// Lines kept visible above and below the primary cursor, fewer in views
/// too short for them.
const SCROLL_OFF: usize = 3;

/// The scroll-off of a view `height` lines tall, more than zero.
pub(crate) fn scroll_off(height: usize) -> usize {
    SCROLL_OFF.min(height.saturating_sub(1) / 2)
}

/// Keys and text held while a system paste is read; more are dropped.
pub const MAX_HELD: usize = 1024;

/// A system paste asked for; input waits for it.
#[derive(Debug)]
pub(crate) struct Waiting {
    pub(crate) seq: u64,
    into: PasteInto,
    held: VecDeque<Held>,
}

/// Where a system paste goes once its text comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasteInto {
    /// At the focused selection, as the paste command that asked.
    Selection {
        placement: Placement,
        count: Option<NonZeroUsize>,
    },
    /// Into the prompt with this id, if it is still open.
    Prompt(u64),
}

#[derive(Debug)]
pub(crate) enum Held {
    Key(KeyPress, Instant),
    Text(String, Instant),
}

/// The focused view as a pattern prompt found it, restored on `esc`.
#[derive(Debug)]
pub(crate) struct Preview {
    view: ViewId,
    version: u64,
    mode: Mode,
    selection: Selection,
    top: Top,
    far: Option<FarSearch>,
}

impl Preview {
    /// The search a worker runs for it.
    pub(crate) fn asked(&self) -> Option<u64> {
        match self.far.as_ref()?.state {
            FarState::Asked(generation) => Some(generation),
            FarState::Due | FarState::Answered(_) => None,
        }
    }
}

/// The search of a `/` or `?` prompt that the UI thread left to a worker.
#[derive(Debug)]
struct FarSearch {
    kind: SearchKind,
    pattern: String,
    state: FarState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FarState {
    Due,
    /// With the generation of the request.
    Asked(u64),
    Answered(Option<Found>),
}

/// The highlights a view was given last, for the frames that draw the
/// same lines of the same text and tree again.
#[derive(Debug)]
struct Highlighted {
    document: DocumentId,
    version: u64,
    /// The id, not a copy: the last copy of a replaced tree is freed
    /// where the parse answer is taken.
    tree: Option<u64>,
    lines: ops::Range<usize>,
    spans: Arc<[Span]>,
}

/// The inlays a view was given last, for the frames that draw the same
/// lines of the same text and inlays again.
#[derive(Debug)]
struct Inlaid {
    document: DocumentId,
    version: u64,
    generation: u64,
    lines: ops::Range<usize>,
    inlays: Arc<[Inlay]>,
}

/// The find-all asked for last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Wanted {
    document: DocumentId,
    version: u64,
    pattern: String,
    pub(crate) generation: u64,
}

/// A jump to a closed document, waiting for `view` to show `path` again.
#[derive(Debug)]
pub(crate) struct PendingJump {
    pub(crate) view: ViewId,
    pub(crate) path: PathBuf,
    pub(crate) selection: Selection,
    /// For a spot known by its line alone: lands at that line's start.
    pub(crate) line: Option<usize>,
}

impl PendingJump {
    /// The selection to land in `text`, the opened document's.
    pub(crate) fn landing(&self, text: RopeSlice<'_>) -> Selection {
        match self.line {
            Some(line) => Selection::point(text.line_to_char(line.min(text.len_lines() - 1))),
            None => self.selection.clone(),
        }
    }
}

impl Waiting {
    fn hold(&mut self, held: Held) -> Result<(), EditorError> {
        if self.held.len() >= MAX_HELD {
            return Err(EditorError::InputDropped);
        }
        self.held.push_back(held);
        Ok(())
    }
}

/// Documents, views on them, the mode and the commands.
///
/// There is always at least one view, and the focused one exists; every
/// view's document exists and its selection fits the text. The layout's
/// leaves are the views.
#[derive(Debug)]
pub struct Editor {
    pub(crate) window: WindowState,
    /// The other windows, each with its own views of the shared documents.
    pub(crate) parked: BTreeMap<WindowId, WindowState>,
    /// The window input went to last.
    pub(crate) typing: WindowId,
    pub(crate) explorer_taken: Option<crate::explorer::Taken>,
    pub(crate) documents: BTreeMap<DocumentId, Document>,
    pub(crate) views: BTreeMap<ViewId, View>,
    pub(crate) registry: Registry,
    pub(crate) keymap: Keymap,
    pub(crate) requests: Vec<Request>,
    pub(crate) pickers: PickerState,
    pub(crate) file_ops: crate::file_ops::FileOps,
    /// The pattern compiled last.
    query: Option<Query>,
    pub(crate) inline_diagnostics: InlineDiagnostics,
    /// Whether diagnostics show inside the text this run.
    pub(crate) inline_shown: bool,
    /// Whether swatches show this run.
    pub(crate) colors_shown: bool,
    /// What `toggle_inlay_hints` chose over the setting.
    pub(crate) hints_toggled: Option<bool>,
    pub(crate) languages: Languages,
    /// What `languages` calls the languages injected into a document.
    language_names: LanguageNames,
    /// The user's own snippets, for completion.
    pub(crate) snippets: Vec<Snippet>,
    pub(crate) restoring: Restoring,
    pub(crate) activities: Activities,
    pub(crate) server_messages: ServerMessages,
    /// Every language server, for the list of messages.
    pub(crate) servers: Vec<ServerStatus>,
    pub(crate) loading: Loading,
    pub(crate) asks: Asks,
    pub(crate) locations: Locations,
    pub(crate) serials: Serials,
    pub(crate) settings: Settings,
    pub(crate) histories: Histories,
    pub(crate) caches: ViewCaches,
    pub(crate) project: Project,
    pub(crate) git: GitStates,
    pub(crate) shell: ShellState,
    pub(crate) agents: Agents,
    pub(crate) clock: Clock,
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}
impl Editor {
    /// An editor with one empty scratch document shown in a focused view.
    #[must_use]
    pub fn new() -> Self {
        let document = DocumentId(0);
        let view = ViewId(0);
        let first = View {
            focused_at: 1,
            ..View::new(document)
        };
        Self {
            git: GitStates::default(),
            shell: ShellState::default(),
            agents: Agents::default(),
            clock: Clock::new(),
            project: Project::default(),
            caches: ViewCaches::default(),
            histories: Histories::default(),
            settings: Settings::default(),
            serials: Serials::default(),
            window: WindowState::new(WindowId(0), view),
            parked: BTreeMap::new(),
            typing: WindowId(0),
            explorer_taken: None,
            documents: BTreeMap::from([(document, Document::new(Rope::new(), None))]),
            views: BTreeMap::from([(view, first)]),
            registry: Registry::default(),
            keymap: Keymap::default(),
            requests: Vec::new(),
            pickers: PickerState::default(),
            file_ops: crate::file_ops::FileOps::default(),
            query: None,
            inline_diagnostics: InlineDiagnostics::default(),
            inline_shown: true,
            colors_shown: true,
            hints_toggled: None,
            languages: Languages::builtin(),
            snippets: Vec::new(),
            language_names: language_names(&Languages::builtin()),
            restoring: Restoring::default(),
            activities: Activities::default(),
            server_messages: ServerMessages::default(),
            servers: Vec::new(),
            loading: Loading::default(),
            asks: Asks::default(),
            locations: Locations::default(),
        }
        .with_panels_placed()
    }

    fn with_panels_placed(mut self) -> Self {
        self.place_panels();
        self
    }

    /// `new` with the built-in commands registered.
    #[must_use]
    pub fn with_builtin_commands() -> Self {
        let mut editor = Self::new();
        for command in commands::builtin() {
            let registered = editor.registry.register(command);
            debug_assert!(registered.is_ok(), "{registered:?}");
        }
        editor
    }

    #[must_use]
    pub const fn registry(&self) -> &Registry {
        &self.registry
    }

    /// # Errors
    ///
    /// `DuplicateCommand` if the name is taken.
    pub fn register(&mut self, command: Command) -> Result<(), EditorError> {
        self.registry.register(command)
    }

    /// The theme in use, which `:theme` names.
    pub fn set_theme_name(&mut self, name: impl Into<String>) {
        self.settings.set_theme_name(name.into());
    }

    #[must_use]
    pub fn theme_name(&self) -> &str {
        self.settings.theme_name()
    }

    /// The themes `:theme` completes.
    pub fn set_theme_names(&mut self, names: Vec<String>) {
        self.settings.set_theme_names(names);
    }

    #[must_use]
    pub fn theme_names(&self) -> &[String] {
        self.settings.theme_names()
    }

    /// Asks whether to restore the documents named, now or as soon as the
    /// open prompt closes; without names says there is nothing to recover.
    pub fn offer_recovery(&mut self, names: &[String]) {
        let Some(first) = names.first() else {
            self.window.offer = None;
            self.set_message("nothing to recover");
            return;
        };
        let question = match names.len() {
            1 => format!("1 unsaved document from a crash: {first}. Restore? y/n, esc later"),
            n => format!(
                "{n} unsaved documents from a crash: {first} and {} more. Restore? y/n, esc later",
                n - 1
            ),
        };
        self.window.offer = Some(question);
        self.open_offer();
    }

    pub(crate) fn open_offer(&mut self) {
        if self.open_question() {
            return;
        }
        if self.window.prompt.is_none()
            && self.window.picker.is_none()
            && self.window.explorer.is_none()
            && let Some(question) = self.window.offer.take()
        {
            self.open_prompt(Prompt::new(PromptKind::Recover, question));
        }
    }

    /// The directories pickers work from: buffer labels are relative to
    /// `working`, the file picker lists `root`. Both empty until set. A
    /// new root under a shown dashboard has its `HEAD` read.
    pub fn set_directories(&mut self, working: PathBuf, root: PathBuf) {
        if self.project.set_directories(working, root) {
            self.refresh_project_head();
        }
    }

    /// The working directory buffer labels are relative to; empty until
    /// set.
    #[must_use]
    pub fn working_dir(&self) -> &Path {
        self.project.working_dir()
    }

    /// The directory the file picker lists; empty until set.
    #[must_use]
    pub fn project_root(&self) -> &Path {
        self.project.root()
    }

    /// The home directory project labels show as `~`.
    pub fn set_home(&mut self, home: Option<PathBuf>) {
        self.project
            .set_home(home.filter(|home| home.is_absolute()));
    }

    /// The project's name: the last component of its root, lossy as
    /// UTF-8; `None` without a root, for `/` and for the home directory
    /// (the host's in a remote Glyph), which are no project.
    #[must_use]
    pub fn project_name(&self) -> Option<String> {
        let home = match self.project.remote() {
            Some(remote) => remote.home.as_deref(),
            None => self.project.home(),
        };
        if home == Some(self.project.root()) {
            return None;
        }
        self.project
            .root()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
    }

    /// The root as shown: under the home directory with `~` for it.
    #[must_use]
    pub fn root_label(&self, root: &Path) -> String {
        match self.project.home().map(|home| root.strip_prefix(home)) {
            Some(Ok(rest)) if rest.as_os_str().is_empty() => "~".to_owned(),
            Some(Ok(rest)) => format!("~/{}", rest.display()),
            _ => root.display().to_string(),
        }
    }

    /// The path relative to the working directory when under it, else as
    /// it is; the scratch name without a path.
    pub(crate) fn document_name(&self, doc: &Document) -> String {
        doc.path()
            .map_or_else(|| doc.name(), |path| self.relative(path))
    }

    /// The document's path relative to the working directory, or its
    /// name without one.
    pub(crate) fn document_label(&self, document: DocumentId) -> String {
        self.documents
            .get(&document)
            .map_or_default(|doc| self.document_name(doc))
    }

    pub(crate) fn relative(&self, path: &Path) -> String {
        path.strip_prefix(self.project.working_dir())
            .unwrap_or(path)
            .display()
            .to_string()
    }

    pub fn request(&mut self, request: Request) {
        self.requests.push(request);
    }

    /// Whether a selection longer than one grapheme becomes the primary
    /// selection after each input.
    pub const fn set_primary_selection(&mut self, on: bool) {
        self.settings.set_primary_selection(on);
    }

    /// Whether typing pairs brackets and quotes in insert mode.
    pub const fn set_auto_pairs(&mut self, on: bool) {
        self.settings.set_auto_pairs(on);
    }

    /// Whether undo histories are kept for the next run.
    pub const fn set_undo_history(&mut self, on: bool) {
        self.settings.set_undo_history(on);
    }

    #[must_use]
    pub const fn undo_history(&self) -> bool {
        self.settings.undo_history()
    }

    /// Whether closing the last open document shows the dashboard.
    pub const fn set_dashboard_on_last_close(&mut self, on: bool) {
        self.settings.set_dashboard_on_last_close(on);
    }

    /// The experimental features that are on. Turning `agents` off closes
    /// its conversations.
    pub fn set_experiments(&mut self, experiments: Experiments) {
        self.settings.set_experiments(experiments);
        if self.has_agent() && !self.experiment(crate::agent::EXPERIMENT) {
            self.close_agents();
        }
        self.in_every_window(Self::place_panels);
    }

    /// Whether the experiment `name` is on.
    ///
    /// # Panics
    ///
    /// In debug builds, when `name` is not a known experiment.
    #[must_use]
    pub fn experiment(&self, name: &str) -> bool {
        self.settings.experiments().is_on(name)
    }

    /// The queued requests in the order they were made; empties the queue.
    /// Then a parse for every document whose tree is behind its text, the
    /// search the open `/` or `?` prompt left to a worker, a
    /// find-all for the hits of the focused document when they are stale,
    /// a ranking for the open picker when its newest query or items are
    /// not ranked yet, a `GitRequest::Diff` for every document whose git base
    /// changed, an `IndexWords` for every document never indexed, a
    /// `DocumentColors` and a `SemanticTokens` for every served document
    /// never asked, an `InlayHints` for the shown lines of one, a
    /// `CodeLenses` for one shown and never asked or saved since, and a
    /// `DidChange` for every synced document edited since the last one.
    /// Documents get the swatches of their shown colors.
    pub fn take_requests(&mut self) -> Vec<Request> {
        self.settle_diff_splits();
        self.queue_parses();
        self.queue_git_diffs();
        self.queue_word_index();
        self.sync_change_blocks();
        self.sync_diagnostic_blocks();
        self.sync_lens_blocks();
        self.sync_agents();
        self.sync_agent_files();
        self.sync_comments();
        self.queue_document_colors();
        self.queue_semantic_tokens();
        self.queue_inlay_hints();
        self.queue_code_lenses();
        self.queue_breadcrumb_symbols();
        self.sync_colors();
        self.sync_conflicts();
        self.align_diff_splits();
        self.queue_prompt_search();
        self.queue_find_all();
        self.queue_outline();
        self.queue_ranking();
        self.queue_explorer_ranking();
        self.note_visit();
        self.queue_preview();
        self.queue_log_more();
        let synced: Vec<DocumentId> = self
            .documents
            .iter()
            .filter(|(_, doc)| doc.synced.is_some())
            .map(|(&id, _)| id)
            .collect();
        for document in synced {
            self.flush_changes(document);
        }
        std::mem::take(&mut self.requests)
    }

    pub(crate) const fn next_popup_seq(&mut self) -> u64 {
        self.serials.next_popup()
    }
}

#[cfg(test)]
mod tests;
