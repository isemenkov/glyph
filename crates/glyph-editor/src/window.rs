use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use crate::agent::views::Covered;
use crate::dashboard::Shown;
use crate::document::DocumentId;
use crate::edit::jump::Spot;
use crate::edit::label::Labels;
use crate::edit::snippet::SnippetSession;
use crate::editor::{Editor, PendingJump, Preview, Waiting, Wanted};
use crate::error::EditorError;
use crate::explorer::{Explorer, ExplorerState};
use crate::git::log::GitLog;
use crate::input::Pending;
use crate::layout::{Layout, LayoutRoom};
use crate::macros::Macros;
use crate::mode::Mode;
use crate::mouse::Drag;
use crate::panels::dock::{DockSide, Docks};
use crate::panels::panel::{Panel, PanelId, PanelKind};
use crate::picker::{Picker, PickerId};
use crate::pickers::Resume;
use crate::popup::Popups;
use crate::prompt::Prompt;
use crate::repeat::Recording;
use crate::request::{Request, UiRequest};
use crate::search::Hits;
use crate::view::{View, ViewId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WindowId(pub(crate) u32);

impl fmt::Display for WindowId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// What one window shows and is typing; everything else of the editor is
/// shared by its windows.
#[derive(Debug)]
pub(crate) struct WindowState {
    pub(crate) id: WindowId,
    pub(crate) layout: Layout,
    /// What the last frame laid `layout` out in.
    pub(crate) room: LayoutRoom,
    pub(crate) focused: ViewId,
    pub(crate) mode: Mode,
    pub(crate) pending: Pending,
    pub(crate) message: Option<String>,
    /// Whether `message` is of a language server, so another one replaces
    /// it.
    pub(crate) message_of_server: bool,
    pub(crate) prompt: Option<Prompt>,
    pub(crate) picker: Option<Picker>,
    /// The switch picker a branch question or rename prompt took the
    /// place of, to come back after it.
    pub(crate) branches: Option<Resume>,
    /// The picker rows the layout has room for.
    pub(crate) picker_height: usize,
    pub(crate) explorer: Option<Explorer>,
    pub(crate) explorer_state: ExplorerState,
    pub(crate) docks: Docks,
    pub(crate) panels: BTreeMap<PanelId, Panel>,
    /// The panel with the keys; `None` while a view has them.
    pub(crate) panel_focus: Option<PanelId>,
    pub(crate) popups: Popups,
    pub(crate) preview: Option<Preview>,
    /// The document a panel's preview opened, until it turns ordinary.
    pub(crate) preview_document: Option<DocumentId>,
    /// The file a panel's preview asked to open.
    pub(crate) preview_path: Option<PathBuf>,
    /// Set while a panel's preview shows a place.
    pub(crate) previewing: bool,
    /// Where the view was before a panel's preview moved it.
    pub(crate) preview_origin: Option<Spot>,
    /// What of the agent's a panel's preview took the place of.
    pub(crate) covered: Option<Covered>,
    pub(crate) pending_jump: Option<PendingJump>,
    /// The pointer press a drag extends from.
    pub(crate) drag: Option<Drag>,
    pub(crate) dashboard: Option<Shown>,
    pub(crate) hits: Option<Hits>,
    /// Whether hits are drawn; off after `esc` until the next search.
    pub(crate) hits_on: bool,
    pub(crate) wanted: Option<Wanted>,
    pub(crate) waiting: Option<Waiting>,
    /// The recovery question, waiting for an open prompt to close.
    pub(crate) offer: Option<String>,
    pub(crate) git_log: Option<GitLog>,
    pub(crate) problems_built: u64,
    pub(crate) locations_built: u64,
    pub(crate) comments_built: u64,
    /// The labels of a label jump while they are shown.
    pub(crate) labels: Option<Labels>,
    /// The tabstops of the snippet being filled in.
    pub(crate) snippet: Option<SnippetSession>,
    /// What `repeat_last_change` is learning from the keys typed.
    pub(crate) recording: Recording,
    /// The macro being recorded and the ones being replayed.
    pub(crate) macros: Macros,
}

impl WindowState {
    pub(crate) fn new(id: WindowId, view: ViewId) -> Self {
        Self {
            id,
            layout: Layout::new(view),
            room: LayoutRoom::default(),
            focused: view,
            mode: Mode::Normal,
            pending: Pending::default(),
            message: None,
            message_of_server: false,
            prompt: None,
            picker: None,
            branches: None,
            picker_height: 0,
            explorer: None,
            explorer_state: ExplorerState::default(),
            docks: Docks::default(),
            panels: PanelKind::ALL
                .into_iter()
                .zip(0..)
                .map(|(kind, n)| (PanelId(n), Panel::new(PanelId(n), kind)))
                .collect(),
            panel_focus: None,
            popups: Popups::default(),
            preview: None,
            preview_document: None,
            preview_path: None,
            previewing: false,
            preview_origin: None,
            covered: None,
            pending_jump: None,
            drag: None,
            dashboard: None,
            hits: None,
            hits_on: false,
            wanted: None,
            waiting: None,
            offer: None,
            git_log: None,
            problems_built: 0,
            locations_built: 0,
            comments_built: 0,
            labels: None,
            snippet: None,
            recording: Recording::default(),
            macros: Macros::default(),
        }
    }
}

impl Editor {
    /// The window commands and keys act in.
    #[must_use]
    pub const fn active_window(&self) -> WindowId {
        self.window.id
    }

    /// Every window, in the order they were opened.
    #[must_use]
    pub fn windows(&self) -> Vec<WindowId> {
        let mut ids: Vec<WindowId> = self.parked.keys().copied().collect();
        ids.push(self.window.id);
        ids.sort_unstable();
        ids
    }

    /// The window's place in opening order, from 1, and the number of
    /// windows.
    #[must_use]
    pub fn window_number(&self, id: WindowId) -> Option<(usize, usize)> {
        let ids = self.windows();
        let at = ids.iter().position(|&window| window == id)?;
        Some((at + 1, ids.len()))
    }

    /// Opens another window whose one view shows the focused view's
    /// document as a split would, or both parts of the pair the focused view
    /// is in; the active window stays active.
    pub fn new_window(&mut self) -> WindowId {
        let focused = self.window.focused;
        let pair = self.window.layout.pair_of(focused);
        let twin = |editor: &Self, view| editor.views.get(&view).map(View::twin);
        let first = pair.map_or(focused, |pair| pair.upper);
        let view = twin(self, first).unwrap_or_else(|| self.focused_view().twin());
        let view_id = self.serials.next_view();
        self.views.insert(view_id, view);
        let window = self.add_window(view_id);
        if let Some(pair) = pair
            && let Some(lower) = twin(self, pair.lower)
        {
            self.in_window(window, |editor| {
                let lower = editor.insert_view_paired(view_id, lower);
                editor.window.layout.share_as(lower, pair);
                if focused == pair.lower {
                    editor.move_focus(lower);
                }
                editor.settle_view(view_id);
                editor.settle_view(lower);
            });
        }
        window
    }

    /// A parked window holding `view` alone, its docks and panels as
    /// configured and its explorer settings copied from the active one.
    pub(crate) fn add_window(&mut self, view: ViewId) -> WindowId {
        let id = self.serials.next_window();
        let mut window = WindowState::new(id, view);
        window.explorer_state = self.window.explorer_state.clone();
        window.popups.settings = self.window.popups.settings;
        for side in DockSide::ALL {
            window
                .docks
                .resize(side, self.settings.panel_settings().size(side));
        }
        self.parked.insert(id, window);
        self.in_window(id, |editor| {
            editor.place_panels();
            editor.stamp_focus();
        });
        self.requests
            .push(Request::Ui(UiRequest::NewWindow { window: id }));
        id
    }

    /// Makes `id` the window input goes to and commands act in. When the
    /// input came to another window before, the open revision of its
    /// focused document is sealed, so typing in two windows never makes
    /// one undo step; its mode stays. Rankings and the preview `id` asked
    /// for and has not taken are asked again.
    ///
    /// # Errors
    ///
    /// `UnknownWindow`.
    pub fn activate(&mut self, id: WindowId) -> Result<(), EditorError> {
        self.show_window(id)?;
        if self.typing != id {
            let left = self
                .all_windows()
                .find(|window| window.id == self.typing)
                .and_then(|window| self.views.get(&window.focused))
                .map(|view| view.document);
            if let Some(doc) = left.and_then(|left| self.documents.get_mut(&left)) {
                doc.history.seal();
            }
            self.typing = id;
            self.ask_again();
        }
        Ok(())
    }

    /// Makes `id` the window commands act in without counting it as
    /// input, as drawing it does; nothing is sealed.
    ///
    /// # Errors
    ///
    /// `UnknownWindow`.
    pub fn show_window(&mut self, id: WindowId) -> Result<(), EditorError> {
        if id == self.window.id {
            return Ok(());
        }
        if !self.parked.contains_key(&id) {
            return Err(EditorError::UnknownWindow(id));
        }
        self.swap_in(id);
        Ok(())
    }

    /// The ids whose `SearchRequest::ListFiles` some window still wants.
    #[must_use]
    pub fn listing_ids(&self) -> Vec<PickerId> {
        self.all_windows()
            .filter_map(|window| {
                window
                    .picker
                    .as_ref()
                    .map(Picker::id)
                    .or_else(|| window.explorer.as_ref().and_then(|explorer| explorer.deep))
            })
            .collect()
    }

    /// The generations of the `SearchRequest::FindPrompt`s whose answer a
    /// prompt of any window waits for.
    #[must_use]
    pub fn prompt_searches(&self) -> Vec<u64> {
        self.all_windows()
            .filter_map(|window| window.preview.as_ref()?.asked())
            .collect()
    }

    /// The ids of the pickers and explorers open in any window.
    #[must_use]
    pub fn overlay_ids(&self) -> Vec<PickerId> {
        self.all_windows()
            .filter_map(|window| {
                window
                    .picker
                    .as_ref()
                    .map(Picker::id)
                    .or_else(|| window.explorer.as_ref().map(Explorer::id))
            })
            .collect()
    }

    fn swap_in(&mut self, id: WindowId) {
        let Some(mut window) = self.parked.remove(&id) else {
            return;
        };
        std::mem::swap(&mut self.window, &mut window);
        self.parked.insert(window.id, window);
    }

    /// Closes the window and its views; the documents stay open. Closing
    /// the active one activates the window whose view had focus last.
    ///
    /// # Errors
    ///
    /// `UnknownWindow`; `LastWindow` for the only one.
    pub fn close_window(&mut self, id: WindowId) -> Result<(), EditorError> {
        if id != self.window.id && !self.parked.contains_key(&id) {
            return Err(EditorError::UnknownWindow(id));
        }
        if self.parked.is_empty() {
            return Err(EditorError::LastWindow);
        }
        if id == self.window.id {
            let heir = self
                .parked
                .values()
                .max_by_key(|window| {
                    self.views
                        .get(&window.focused)
                        .map_or(0, |view| view.focused_at)
                })
                .map(|window| window.id);
            if let Some(heir) = heir {
                self.show_window(heir)?;
                if self.typing == id {
                    self.typing = heir;
                }
            }
        }
        let Some(window) = self.parked.remove(&id) else {
            return Err(EditorError::UnknownWindow(id));
        };
        for view in window.layout.leaves() {
            if let Some(view) = self.views.remove(&view)
                && let Some(doc) = self.documents.get_mut(&view.document)
            {
                doc.left = Some((view.selection, view.top.line));
            }
            self.restoring.forget(view);
        }
        if let Some(preview) = window.preview_document
            && !self.views.values().any(|view| view.document == preview)
        {
            self.close_buffer_of(preview, false).ok();
        }
        self.requests
            .push(Request::Ui(UiRequest::CloseWindow { window: id }));
        Ok(())
    }

    /// The window whose layout holds the view.
    #[must_use]
    pub fn window_of_view(&self, view: ViewId) -> Option<WindowId> {
        self.all_windows()
            .find(|window| window.layout.contains(view))
            .map(|window| window.id)
    }

    /// The window whose picker, explorer or explorer's deep search has
    /// the id.
    #[must_use]
    pub fn window_of_picker(&self, picker: PickerId) -> Option<WindowId> {
        self.all_windows()
            .find(|window| {
                window.picker.as_ref().map(Picker::id) == Some(picker)
                    || window.explorer.as_ref().is_some_and(|explorer| {
                        explorer.id() == picker || explorer.deep == Some(picker)
                    })
            })
            .map(|window| window.id)
    }

    pub(crate) fn all_windows(&self) -> impl Iterator<Item = &WindowState> {
        std::iter::once(&self.window).chain(self.parked.values())
    }

    pub(crate) fn all_windows_mut(&mut self) -> impl Iterator<Item = &mut WindowState> {
        std::iter::once(&mut self.window).chain(self.parked.values_mut())
    }

    /// Runs `f` with `id` active, then makes the window active before
    /// active again; nothing is sealed. `None` for an unknown window.
    pub(crate) fn in_window<R>(
        &mut self,
        id: WindowId,
        f: impl FnOnce(&mut Self) -> R,
    ) -> Option<R> {
        if id == self.window.id {
            return Some(f(self));
        }
        if !self.parked.contains_key(&id) {
            return None;
        }
        let back = self.window.id;
        self.swap_in(id);
        let result = f(self);
        self.swap_in(back);
        Some(result)
    }

    /// Runs `f` in each window, as `in_window`.
    pub(crate) fn in_every_window(&mut self, mut f: impl FnMut(&mut Self)) {
        for id in self.windows() {
            self.in_window(id, &mut f);
        }
    }

    /// How many views the active window holds, a pair counted as one.
    pub(crate) fn window_view_count(&self) -> usize {
        self.window.layout.count()
    }

    /// Closes the focused view while the window has others, else the
    /// window while there are others; false when this is the last view of
    /// the last window, which quitting closes.
    ///
    /// # Errors
    ///
    /// As `close_view`.
    pub(crate) fn close_focused_or_window(&mut self) -> Result<bool, EditorError> {
        if self.window_view_count() > 1 {
            self.close_view(self.window.focused)?;
            return Ok(true);
        }
        if self.parked.is_empty() {
            return Ok(false);
        }
        self.close_window(self.window.id)?;
        Ok(true)
    }
}
