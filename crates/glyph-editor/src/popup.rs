//! The popups a language server's answers fill: hover with the
//! diagnostics under the cursor, the completion menu and signature help.
//! Each request carries a sequence number; an answer that is not the
//! latest of its kind is dropped, as are hover and signature answers
//! for a changed text. A completion answer survives typing inside the
//! word it was asked in: its ranges are mapped through the changes since.
//! The menu also offers the words of the open documents after the
//! server's items, and alone for a document without a server. On a path
//! before the cursor it offers that directory's entries first, read on a
//! worker, and no words. At the start of an agent's prompt it offers the
//! commands of the agent alone.

mod commands;
mod complete;
mod hover;
mod menu;
mod signature;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use glyph_config::{Key, KeyCode, Languages, Modifiers};
use glyph_core::position::Encoding as PositionEncoding;
use glyph_core::{Assoc, ChangeSet, Operation};

use crate::command::{Command, Context, Scope};
use crate::cursor;
use crate::document::DocumentId;
use crate::edit::motion::{Class, class_of};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::explorer::DirEntry;
use crate::git::blame::BlameTarget;
use crate::git::commit_files::CommitFile;
use crate::input::KeyPress;
use crate::lsp::completion::{CompletionItem, is_word, word_start};
use crate::lsp::completion_style::{Shown, Style};
use crate::lsp::signature::SignatureHelp;
use crate::markup::Markup;
use crate::mode::Mode;
use crate::view::ViewId;

pub(crate) const BUILTIN: [Command; 3] = [
    Command {
        name: "hover",
        doc: "Show the diagnostics and the language server's documentation under the cursor.",
        run: hover,
        scope: Scope::Text,
    },
    Command {
        name: "completion",
        doc: "Show completions at the cursor: a directory's entries after a path, the language server's with your own snippets, then words from open documents. Insert mode only.",
        run: completion,
        scope: Scope::Text,
    },
    Command {
        name: "signature_help",
        doc: "Show the signature of the call around the cursor. Insert mode only.",
        run: signature_help,
        scope: Scope::Text,
    },
];

/// Rows the completion menu shows at most.
pub const MENU_ROWS: usize = 10;

/// Cells the completion menu is wide at most.
pub const MENU_CELLS: usize = 60;

const RESOLVE_DELAY: Duration = Duration::from_millis(100);

/// Hover text or documentation as a server sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    pub markdown: bool,
    pub text: String,
}

impl Doc {
    #[must_use]
    pub fn markup(&self, languages: &Languages) -> Markup {
        if self.markdown {
            Markup::markdown(&self.text, languages)
        } else {
            Markup::plain(&self.text)
        }
    }
}

/// What a document's language server answers beyond sync.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct ServerFeatures {
    /// The command the server was started with, which picks how its
    /// completion items are shown.
    pub server: String,
    pub hover: bool,
    /// Trigger strings, when the server completes.
    pub completion: Option<Vec<String>>,
    pub resolve: bool,
    /// Trigger and retrigger strings, when the server has signature help.
    pub signature: Option<(Vec<String>, Vec<String>)>,
    pub definition: bool,
    pub declaration: bool,
    pub type_definition: bool,
    pub implementation: bool,
    pub references: bool,
    /// Whether the server prepares a rename first, when it renames.
    pub rename: Option<bool>,
    pub code_action: bool,
    pub formatting: bool,
    pub range_formatting: bool,
    pub document_symbols: bool,
    pub workspace_symbols: bool,
    pub document_colors: bool,
    pub semantic_tokens: bool,
    pub inlay_hints: bool,
    pub code_lens: bool,
    pub call_hierarchy: bool,
    pub type_hierarchy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionTrigger {
    Invoked,
    Character(String),
    /// Again, for a list the server marked incomplete.
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignatureTrigger {
    Invoked,
    Character(String),
    ContentChange,
}

/// When completion asks by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct CompletionSettings {
    pub auto: bool,
    /// Word chars before the cursor needed to ask.
    pub trigger_len: usize,
    /// Time without another key before asking.
    pub delay: Duration,
    /// Whether the menu offers words from the open documents; off until
    /// the config turns it on, so an editor without one asks for no
    /// index.
    pub words: bool,
    /// Whether the menu offers a directory's entries after a path; off
    /// until the config turns it on, so an editor without one reads no
    /// directory.
    pub paths: bool,
    /// Whether menu rows show items as code colored by the grammar, or
    /// labels colored by kind; off until the config turns it on.
    pub syntax: bool,
}

impl Default for CompletionSettings {
    fn default() -> Self {
        Self {
            auto: true,
            trigger_len: 2,
            delay: Duration::from_millis(250),
            words: false,
            paths: false,
            syntax: false,
        }
    }
}

/// The hover popup: the diagnostics under the cursor, then the server's
/// documentation once it comes and the tooltips of the line's inlay
/// hints.
#[derive(Debug, Clone)]
pub struct HoverPopup {
    view: ViewId,
    document: DocumentId,
    anchor: usize,
    markup: Markup,
    diagnostics: bool,
    scroll: usize,
    pub(crate) target: Option<PopupTarget>,
}

/// What `ret` in a popup opens.
#[derive(Debug, Clone)]
pub(crate) enum PopupTarget {
    /// The commit of a blame popup; `y` copies its hash.
    Blame(BlameTarget),
    /// The file of a file history's commit.
    File(Box<CommitFile>),
}

#[derive(Debug, Clone)]
struct Asking {
    seq: u64,
    view: ViewId,
    document: DocumentId,
    /// Where the word asked for starts in the text now: on a path, its
    /// query.
    start: usize,
    /// From the text the request was made on to the text now.
    since: ChangeSet,
    incomplete: bool,
    /// Whether it was asked for, not by a trigger character.
    invoked: bool,
    /// The directory of the path it was asked on.
    path: Option<PathBuf>,
    /// Whether the user asked with a command.
    commanded: bool,
}

/// The directory of the path a menu is on.
#[derive(Debug, Clone)]
struct PathMenu {
    dir: PathBuf,
    /// Whether its path items include hidden entries; `None` before the
    /// listing came.
    hidden: Option<bool>,
}

#[derive(Debug, Clone)]
struct PathAsk {
    seq: u64,
    view: ViewId,
    document: DocumentId,
    dir: PathBuf,
}

/// The last listing read, kept while the cursor stays on a path in its
/// directory.
#[derive(Debug, Clone)]
struct Listing {
    view: ViewId,
    document: DocumentId,
    dir: PathBuf,
    entries: Vec<DirEntry>,
}

/// The completion menu.
#[derive(Debug, Clone)]
pub struct Menu {
    view: ViewId,
    document: DocumentId,
    seq: u64,
    start: usize,
    since: ChangeSet,
    /// The path items, then the server's, the snippets and the word items;
    /// or the commands of an agent alone.
    items: Vec<CompletionItem>,
    /// What each item's row shows.
    shown: Vec<Shown>,
    style: Style,
    /// The query the word items were picked for; `None` without words.
    words_query: Option<String>,
    /// Each item's place by sort text.
    order: Vec<u32>,
    incomplete: bool,
    /// Whether it was asked for, not opened by a trigger character.
    invoked: bool,
    /// Indices into `items`, best first.
    ranked: Vec<usize>,
    query: String,
    selected: usize,
    /// Whether a key chose the selected row.
    chosen: bool,
    scroll: usize,
    width: usize,
    doc: Option<Markup>,
    version: u64,
    path: Option<PathMenu>,
}

/// The signature help box.
#[derive(Debug, Clone)]
pub struct SignaturePopup {
    view: ViewId,
    document: DocumentId,
    help: SignatureHelp,
    active: usize,
    markup: Markup,
}

#[derive(Debug, Clone, Copy)]
struct SignatureAsk {
    seq: u64,
    document: DocumentId,
    version: u64,
    view: ViewId,
    /// Whether the user asked with a command.
    commanded: bool,
}

#[derive(Debug, Clone, Copy)]
struct HoverAsk {
    seq: u64,
    document: DocumentId,
    version: u64,
}

/// Every popup and the requests waiting for answers.
#[derive(Debug, Default)]
pub struct Popups {
    pub(crate) settings: CompletionSettings,
    /// Columns and rows a popup may take.
    size: (usize, usize),
    hover: Option<HoverPopup>,
    hover_ask: Option<HoverAsk>,
    menu: Option<Menu>,
    asking: Option<Asking>,
    /// When a delayed completion request is due, for the view and
    /// document it was typed in.
    due: Option<(Instant, ViewId, DocumentId)>,
    resolve_due: Option<Instant>,
    resolving: Option<(u64, u64, usize)>,
    signature: Option<SignaturePopup>,
    signature_ask: Option<SignatureAsk>,
    path_ask: Option<PathAsk>,
    listing: Option<Listing>,
}

impl Popups {
    #[must_use]
    pub const fn hover(&self) -> Option<&HoverPopup> {
        self.hover.as_ref()
    }

    #[must_use]
    pub const fn menu(&self) -> Option<&Menu> {
        self.menu.as_ref()
    }

    #[must_use]
    pub const fn signature(&self) -> Option<&SignaturePopup> {
        self.signature.as_ref()
    }

    /// The columns and rows a popup may take, as last set.
    #[must_use]
    pub const fn size(&self) -> (usize, usize) {
        self.size
    }

    /// Rows the menu shows.
    #[must_use]
    pub fn menu_rows(&self) -> usize {
        MENU_ROWS.min(self.size.1.max(1))
    }

    #[must_use]
    pub const fn settings(&self) -> CompletionSettings {
        self.settings
    }

    /// Whether anything is shown.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.hover.is_some() || self.menu.is_some() || self.signature.is_some()
    }

    /// Whether an answer with `seq` is one this window waits for.
    pub(crate) fn asked(&self, seq: u64) -> bool {
        self.hover_ask.is_some_and(|ask| ask.seq == seq)
            || self.asking.as_ref().is_some_and(|ask| ask.seq == seq)
            || self.resolving.is_some_and(|(asked, _, _)| asked == seq)
            || self.signature_ask.is_some_and(|ask| ask.seq == seq)
            || self.path_ask.as_ref().is_some_and(|ask| ask.seq == seq)
    }

    /// The menu and the server's request closed; a directory listed or
    /// read stays.
    fn close_menu(&mut self) {
        self.drop_menu();
        self.asking = None;
        self.due = None;
    }

    fn drop_menu(&mut self) {
        self.menu = None;
        self.resolve_due = None;
        self.resolving = None;
    }

    pub(crate) fn close_completion(&mut self) {
        self.close_menu();
        self.path_ask = None;
        self.listing = None;
    }

    fn close_signature(&mut self) {
        self.signature = None;
        self.signature_ask = None;
    }

    /// What `ret` in the open hover popup opens.
    pub(crate) fn set_hover_target(&mut self, target: Option<PopupTarget>) {
        if let Some(hover) = &mut self.hover {
            hover.target = target;
        }
    }

    fn close_hover(&mut self) {
        self.hover = None;
        self.hover_ask = None;
    }

    fn hover_rows(&self) -> usize {
        self.hover
            .as_ref()
            .map_or(0, |hover| hover.markup.rows(self.size.0).len())
    }

    fn clamp_hover(&mut self) {
        let total = self.hover_rows();
        let shown = total.min(self.size.1);
        if let Some(hover) = &mut self.hover {
            hover.scroll = hover.scroll.min(total - shown);
        }
    }
}

/// Whether the changes edit inside `start..=end` and nowhere across its
/// edges: typing and deleting inside the word.
fn edits_within(changes: &ChangeSet, start: usize, end: usize) -> bool {
    let mut pos = 0;
    let mut inside = false;
    for op in changes.ops() {
        let span = match op {
            Operation::Retain(n) => {
                pos += n;
                continue;
            }
            Operation::Delete(n) => {
                let span = (pos, pos + n);
                pos += n;
                span
            }
            Operation::Insert(_) => (pos, pos),
        };
        if span.0 >= start && span.1 <= end {
            inside = true;
        } else if span.0 < end && start < span.1 {
            return false;
        }
    }
    inside
}

fn is_key(press: &KeyPress, code: KeyCode, mods: Modifiers) -> bool {
    let key = Key::new(code, mods);
    press.key == key || press.fallback == Some(key)
}

impl Editor {
    #[must_use]
    pub const fn popups(&self) -> &Popups {
        &self.window.popups
    }

    /// The columns and rows a popup may take, from the layout; markup is
    /// wrapped to the columns and the hover scroll kept inside the rows.
    pub fn set_popup_size(&mut self, columns: usize, rows: usize) {
        self.window.popups.size = (columns, rows);
        self.window.popups.clamp_hover();
    }

    /// Takes `settings`; turning words off drops every document's words.
    pub fn set_completion_settings(&mut self, settings: CompletionSettings) {
        if !settings.words {
            self.forget_words();
        }
        for window in self.all_windows_mut() {
            window.popups.settings = settings;
        }
    }

    /// What the document's server answers; set once it runs, cleared by
    /// `unsync`.
    ///
    /// # Errors
    ///
    /// `UnknownDocument`.
    pub fn set_server_features(
        &mut self,
        document: DocumentId,
        features: ServerFeatures,
    ) -> Result<(), EditorError> {
        let doc = self
            .documents
            .get_mut(&document)
            .ok_or(EditorError::UnknownDocument(document))?;
        doc.features = Some(features);
        doc.symbols.ask_again();
        doc.lenses.ask_again();
        Ok(())
    }

    /// Scrolls the hover popup, or else the completion menu's rows, by
    /// `lines`, as the wheel over it does; false when nothing moved.
    pub fn scroll_popup(&mut self, lines: isize) -> bool {
        let (columns, rows) = self.window.popups.size;
        if let Some(hover) = &mut self.window.popups.hover {
            let total = hover.markup.rows(columns).len();
            let max = total - total.min(rows);
            let scroll = hover.scroll.saturating_add_signed(lines).min(max);
            let moved = scroll != hover.scroll;
            hover.scroll = scroll;
            return moved;
        }
        let shown = self.window.popups.menu_rows();
        if let Some(menu) = &mut self.window.popups.menu {
            let max = menu.len() - menu.len().min(shown);
            let scroll = menu.scroll.saturating_add_signed(lines).min(max);
            let moved = scroll != menu.scroll;
            menu.scroll = scroll;
            self.highlight_menu();
            return moved;
        }
        false
    }

    /// Closes every popup; answers still on their way are dropped.
    pub fn close_popups(&mut self) {
        self.window.popups.close_hover();
        self.window.popups.close_completion();
        self.window.popups.close_signature();
    }

    /// When `tick` has something to do: a delayed completion request,
    /// the selected item's documentation, a save giving up on its
    /// formatting, or the diff, words, server colors, semantic tokens,
    /// inlay hints or symbols of an edited document, or an agent nobody
    /// uses to end.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        [
            self.window.popups.due.map(|(at, _, _)| at),
            self.window.popups.resolve_due,
            self.held_deadline(),
            self.git_diff_deadline(),
            self.words_deadline(),
            self.workspace_deadline(),
            self.grep_deadline(),
            self.colors_deadline(),
            self.semantic_deadline(),
            self.hints_deadline(),
            self.breadcrumbs_deadline(),
            self.blame_deadline(),
            self.agents_deadline(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Asks for what is due at `now`.
    pub fn tick(&mut self, now: Instant) {
        if let Some((at, view, document)) = self.window.popups.due
            && at <= now
        {
            self.window.popups.due = None;
            let focused = self.focused_view();
            if view == self.window.focused
                && focused.document() == document
                && self.window.mode == Mode::Insert
            {
                self.ask_completion(CompletionTrigger::Invoked);
            }
        }
        if self.window.popups.resolve_due.is_some_and(|at| at <= now) {
            self.window.popups.resolve_due = None;
            self.ask_resolve();
        }
        self.release_held_saves(now);
        self.git_diff_tick(now);
        self.words_tick(now);
        self.workspace_tick(now);
        self.grep_tick(now);
        self.colors_tick(now);
        self.semantic_tick(now);
        self.hints_tick(now);
        self.breadcrumbs_tick(now);
        self.blame_tick(now);
        self.agents_tick(now);
    }

    /// `markup` in the hover popup at `anchor`, closed as hover is.
    pub(crate) fn open_info_popup(
        &mut self,
        view: ViewId,
        document: DocumentId,
        anchor: usize,
        markup: Markup,
    ) {
        self.window.popups.close_hover();
        self.window.popups.hover = Some(HoverPopup {
            view,
            document,
            anchor,
            markup,
            diagnostics: false,
            scroll: 0,
            target: None,
        });
        self.window.popups.clamp_hover();
    }

    fn features(&self, document: DocumentId) -> Option<(&ServerFeatures, PositionEncoding)> {
        let doc = self.documents.get(&document)?;
        Some((doc.features.as_ref()?, doc.synced.as_ref()?.encoding))
    }

    fn primary_cursor(&self) -> usize {
        let view = self.focused_view();
        cursor::cursor_position(
            self.focused_document().text().slice(..),
            view.selection().primary(),
        )
    }

    /// Whether `press` in a popup with `target` acted on it.
    fn popup_target_key(&mut self, press: &KeyPress, target: PopupTarget) -> bool {
        let ret = is_key(press, KeyCode::Enter, Modifiers::NONE);
        match target {
            PopupTarget::Blame(target) if ret => self.open_blame_commit(target),
            PopupTarget::Blame(target) if is_key(press, KeyCode::Char('y'), Modifiers::NONE) => {
                self.copy_blame_hash(&target);
            }
            PopupTarget::File(file) if ret => self.open_commit_file(*file),
            _ => return false,
        }
        true
    }

    /// A key a popup takes, before the keymap; `None` lets the keymap
    /// have it, after closing what the key closes.
    pub(crate) fn popup_key(
        &mut self,
        press: &KeyPress,
        now: Instant,
    ) -> Option<Result<(), EditorError>> {
        if self.window.popups.hover.is_some() {
            let down = is_key(press, KeyCode::Char('d'), Modifiers::CTRL);
            if down || is_key(press, KeyCode::Char('u'), Modifiers::CTRL) {
                let total = self.window.popups.hover_rows();
                let shown = total.min(self.window.popups.size.1);
                let half = (shown / 2).max(1);
                if let Some(hover) = &mut self.window.popups.hover {
                    hover.scroll = if down {
                        (hover.scroll + half).min(total - shown)
                    } else {
                        hover.scroll.saturating_sub(half)
                    };
                }
                return Some(Ok(()));
            }
            let target = self
                .window
                .popups
                .hover
                .as_mut()
                .and_then(|hover| hover.target.take());
            self.window.popups.close_hover();
            if target.is_some_and(|target| self.popup_target_key(press, target)) {
                return Some(Ok(()));
            }
        }
        if self.window.mode != Mode::Insert {
            return None;
        }
        if self.window.popups.menu.is_some() {
            let rows = self.window.popups.menu_rows();
            let next = is_key(press, KeyCode::Down, Modifiers::NONE)
                || is_key(press, KeyCode::Char('n'), Modifiers::CTRL);
            let prev = is_key(press, KeyCode::Up, Modifiers::NONE)
                || is_key(press, KeyCode::Char('p'), Modifiers::CTRL);
            if next || prev {
                if let Some(menu) = &mut self.window.popups.menu {
                    menu.step(next, rows);
                }
                self.highlight_menu();
                self.selected_changed(now);
                return Some(Ok(()));
            }
            if is_key(press, KeyCode::Tab, Modifiers::NONE) {
                return Some(self.accept_completion(now));
            }
            if is_key(press, KeyCode::Enter, Modifiers::NONE) {
                if self
                    .window
                    .popups
                    .menu
                    .as_ref()
                    .is_some_and(|menu| menu.chosen)
                {
                    return Some(self.accept_completion(now));
                }
                self.window.popups.close_completion();
                return None;
            }
            if is_key(press, KeyCode::Esc, Modifiers::NONE) {
                self.window.popups.close_completion();
            }
        }
        let back = is_key(press, KeyCode::Tab, Modifiers::SHIFT);
        if (back || is_key(press, KeyCode::Tab, Modifiers::NONE)) && self.in_snippet() {
            match self.snippet_step(!back) {
                Ok(false) => {}
                stepped => return Some(stepped.map(|_| ())),
            }
        }
        if self.window.popups.signature.is_some() {
            let next = is_key(press, KeyCode::Char('n'), Modifiers::ALT);
            if next || is_key(press, KeyCode::Char('p'), Modifiers::ALT) {
                if let Some(signature) = &mut self.window.popups.signature {
                    let len = signature.help.signatures.len();
                    signature.active = if next {
                        (signature.active + 1) % len
                    } else {
                        (signature.active + len - 1) % len
                    };
                }
                self.refresh_signature();
                return Some(Ok(()));
            }
            if is_key(press, KeyCode::Esc, Modifiers::NONE) {
                self.window.popups.close_signature();
            }
        }
        None
    }

    /// After `text` was typed in insert mode: completion and signature
    /// help asked for as their triggers say.
    pub(crate) fn popups_typed(&mut self, text: &str, now: Instant) {
        if self.command_word_here().is_some() {
            self.window.popups.due = None;
            if text.ends_with('/') || self.window.popups.settings.auto {
                self.offer_commands();
            }
            return;
        }
        let document = self.focused_view().document();
        let features = self.features(document).map(|(features, _)| features);
        let mut completion = features.and_then(|features| features.completion.clone());
        let signature = features.and_then(|features| features.signature.clone());
        if completion.is_none() && (self.words_on() || self.has_snippets(document)) {
            completion = Some(Vec::new());
        }
        let Some(c) = text.chars().last() else {
            return;
        };
        let word = class_of(c) == Class::Word;
        if let Some(triggers) = completion {
            let settings = self.window.popups.settings;
            let incomplete = self
                .window
                .popups
                .menu
                .as_ref()
                .is_some_and(|menu| menu.incomplete)
                || self
                    .window
                    .popups
                    .asking
                    .as_ref()
                    .is_some_and(|a| a.incomplete);
            if triggers.iter().any(|t| t == text) {
                self.ask_completion(CompletionTrigger::Character(text.to_owned()));
            } else if word && incomplete {
                self.ask_completion(CompletionTrigger::Incomplete);
            } else if word
                && settings.auto
                && self.window.popups.menu.is_none()
                && self.window.popups.asking.is_none()
            {
                let pos = self.primary_cursor();
                let start = word_start(self.focused_document().text().slice(..), pos);
                if pos - start >= settings.trigger_len {
                    self.window.popups.due =
                        Some((now + settings.delay, self.window.focused, document));
                }
            } else if !word {
                self.window.popups.due = None;
            }
        }
        if let Some(token) = self.path_token_here()
            && (c == '/' || self.window.popups.settings.auto)
        {
            self.list_path(&token);
        }
        if let Some((triggers, retriggers)) = signature {
            if triggers.iter().any(|t| t == text) {
                self.ask_signature(SignatureTrigger::Character(text.to_owned()));
            } else if self.window.popups.signature.is_some() {
                if retriggers.iter().any(|t| t == text) {
                    self.ask_signature(SignatureTrigger::Character(text.to_owned()));
                } else {
                    self.ask_signature(SignatureTrigger::ContentChange);
                }
            }
        }
    }

    /// After an insert-mode command other than typing changed the text,
    /// such as `backspace`.
    pub(crate) fn popups_edited(&mut self) {
        if self.command_word_here().is_some() {
            self.window.popups.due = None;
            if self.window.popups.settings.auto {
                self.offer_commands();
            }
            return;
        }
        let incomplete = self
            .window
            .popups
            .menu
            .as_ref()
            .is_some_and(|menu| menu.incomplete);
        if incomplete {
            self.ask_completion(CompletionTrigger::Incomplete);
        }
        if self.window.popups.settings.auto
            && let Some(token) = self.path_token_here()
        {
            self.list_path(&token);
        }
        if self.window.popups.signature.is_some() {
            self.ask_signature(SignatureTrigger::ContentChange);
        }
        self.window.popups.due = None;
    }

    /// Before `changes` made from `view` land in the document: the
    /// completion survives typing inside its word, its ranges mapped;
    /// anything else closes it, as a change closes the hover popup.
    pub(crate) fn popups_land(&mut self, view: ViewId, document: DocumentId, changes: &ChangeSet) {
        if changes.is_identity() {
            return;
        }
        if self
            .window
            .popups
            .hover
            .as_ref()
            .is_some_and(|h| h.document == document)
            || self
                .window
                .popups
                .hover_ask
                .is_some_and(|h| h.document == document)
        {
            self.window.popups.close_hover();
        }
        let cursor = self.views.get(&view).map(|v| v.selection().primary().head);
        let ours = |v: ViewId, d: DocumentId| v == view && d == document;
        let keep = |start: usize| {
            cursor.is_some_and(|cursor| {
                self.window.mode == Mode::Insert && edits_within(changes, start, cursor)
            })
        };
        let asking = self
            .window
            .popups
            .asking
            .as_ref()
            .map(|a| (a.view, a.document, a.start));
        if let Some((v, d, start)) = asking
            && d == document
        {
            if ours(v, d) && keep(start) {
                if let Some(asking) = &mut self.window.popups.asking {
                    asking.start = changes.map_pos(asking.start, Assoc::Before);
                    match asking.since.compose(changes) {
                        Ok(since) => asking.since = since,
                        Err(_) => self.window.popups.asking = None,
                    }
                }
            } else {
                self.window.popups.close_completion();
            }
        }
        let menu = self
            .window
            .popups
            .menu
            .as_ref()
            .map(|m| (m.view, m.document, m.start));
        if let Some((v, d, start)) = menu
            && d == document
        {
            if ours(v, d) && keep(start) {
                if let Some(menu) = &mut self.window.popups.menu {
                    menu.start = changes.map_pos(menu.start, Assoc::Before);
                    match menu.since.compose(changes) {
                        Ok(since) => menu.since = since,
                        Err(_) => self.window.popups.menu = None,
                    }
                }
            } else {
                self.window.popups.close_completion();
            }
        }
        if let Some(signature) = &self.window.popups.signature
            && signature.document == document
            && signature.view != view
        {
            self.window.popups.close_signature();
        }
    }

    /// After a key, typed text or a command: popups whose view lost focus
    /// or whose mode ended close, the completion closes once the cursor
    /// left its word or path and is filtered by what is typed now.
    pub(crate) fn settle_popups(&mut self) {
        if self
            .window
            .popups
            .hover
            .as_ref()
            .is_some_and(|hover| hover.view != self.window.focused)
        {
            self.window.popups.close_hover();
        }
        if self.window.mode != Mode::Insert {
            self.window.popups.close_completion();
            self.window.popups.close_signature();
            return;
        }
        if self
            .window
            .popups
            .signature
            .as_ref()
            .is_some_and(|s| s.view != self.window.focused)
        {
            self.window.popups.close_signature();
        }
        let focused = (self.window.focused, self.focused_view().document());
        let pos = self.primary_cursor();
        let text = self.focused_document().text().slice(..);
        let token = self.path_token_here();
        let in_dir = |view: ViewId, document: DocumentId, dir: &Path| {
            (view, document) == focused && token.as_ref().is_some_and(|t| t.dir == dir)
        };
        let fits =
            |view: ViewId, document: DocumentId, start: usize, dir: Option<&PathBuf>| match dir {
                Some(dir) => {
                    in_dir(view, document, dir) && token.as_ref().is_some_and(|t| t.start == start)
                }
                None => (view, document) == focused && start <= pos && is_word(text, start, pos),
            };
        let popups = &self.window.popups;
        let asking_ok = popups
            .asking
            .as_ref()
            .is_none_or(|a| fits(a.view, a.document, a.start, a.path.as_ref()));
        let command = self.command_word_here();
        let menu_ok = popups.menu.as_ref().is_none_or(|m| {
            if m.is_commands() {
                return (m.view, m.document) == focused && command == Some(m.start);
            }
            fits(m.view, m.document, m.start, m.path.as_ref().map(|p| &p.dir))
        });
        let ask_ok = popups
            .path_ask
            .as_ref()
            .is_none_or(|a| in_dir(a.view, a.document, &a.dir));
        let listing_ok = popups
            .listing
            .as_ref()
            .is_none_or(|l| in_dir(l.view, l.document, &l.dir));
        if !ask_ok {
            self.window.popups.path_ask = None;
        }
        if !listing_ok {
            self.window.popups.listing = None;
        }
        if !asking_ok || !menu_ok {
            self.window.popups.close_menu();
            return;
        }
        self.refilter_menu();
    }
}

#[allow(clippy::unnecessary_wraps)]
fn hover(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().open_hover();
    Ok(())
}

#[allow(clippy::unnecessary_wraps)]
fn completion(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().command_completion();
    Ok(())
}

#[allow(clippy::unnecessary_wraps)]
fn signature_help(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().command_signature();
    Ok(())
}

#[cfg(test)]
mod tests;
