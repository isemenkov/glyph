use std::collections::VecDeque;
use std::num::NonZeroUsize;
use std::time::Instant;

use glyph_config::{EXPERIMENTAL_PREFIX, Experiments, Key, KeyCode, Modifiers};
use glyph_core::change::{keep_breaks, map_kept};
use glyph_core::grapheme::{next_grapheme_boundary, snap_to_grapheme_next};
use glyph_core::{Edit, History, HistoryError, Range, Revision, Rope, Selection, Transaction};

use super::{Editor, Held, PasteInto, Waiting};
use crate::command::{Context, Invocation, Scope};
use crate::commands;
use crate::document::Document;
use crate::edit::label::Labels;
use crate::edit::pairs;
use crate::error::EditorError;
use crate::input::{Action, KeyPress, Pending, printable};
use crate::keymap::Keymap;
use crate::mode::Mode;
use crate::prompt::PromptKind;
use crate::register::{ClipText, PRIMARY, Registers, SelectionTarget};
use crate::request::{PasteError, Request, UiRequest};
use crate::view::ViewId;

/// How `Editor::apply_recorded` records an edit in the history.
#[derive(Debug, Clone, Copy)]
enum Record {
    /// Merged with the edit before it as `History::apply` decides.
    Grouped,
    /// Composed into the current revision as `History::apply_joined` allows.
    Joined,
    /// A new revision.
    Sealed,
}

impl Editor {
    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.window.mode
    }

    /// Changing the mode seals the focused document's history and drops
    /// the pending keys; leaving insert mode ends the insert a change
    /// started.
    pub fn set_mode(&mut self, mode: Mode) {
        if mode != self.window.mode {
            if self.window.mode == Mode::Insert {
                self.finish_inserting();
            }
            self.seal_focused();
            let view = self.window.focused;
            if let Some(v) = self.views.get_mut(&view) {
                v.move_run = None;
            }
            self.window.mode = mode;
            self.window.pending.clear();
        }
    }

    #[must_use]
    pub const fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    /// Drops the pending keys of every window.
    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
        for window in self.all_windows_mut() {
            window.pending.clear();
        }
    }

    /// Drops the keys typed towards a binding and the labels of a label
    /// jump.
    pub(crate) fn clear_pending(&mut self) {
        self.window.pending.clear();
        self.window.labels = None;
    }

    /// The count and keys typed so far towards a binding.
    #[must_use]
    pub const fn pending(&self) -> &Pending {
        &self.window.pending
    }

    pub(crate) fn wait_for_char(
        &mut self,
        name: &'static str,
        count: Option<NonZeroUsize>,
        register: Option<char>,
    ) {
        self.window.pending.wait_for_char(name, count, register);
    }

    pub(crate) fn wait_for_second_char(
        &mut self,
        name: &'static str,
        count: Option<NonZeroUsize>,
        register: Option<char>,
        first: char,
    ) {
        self.window
            .pending
            .wait_for_second_char(name, count, register, first);
    }

    pub(crate) fn set_sticky(&mut self, view: ViewId, sticky: Option<(Selection, Vec<usize>)>) {
        if let Some(v) = self.views.get_mut(&view) {
            v.sticky = sticky;
            v.sticky_x = None;
        }
    }

    pub(crate) fn set_sticky_x(&mut self, view: ViewId, sticky: Option<(Selection, Vec<f32>)>) {
        if let Some(v) = self.views.get_mut(&view) {
            v.sticky_x = sticky;
            v.sticky = None;
        }
    }

    pub(crate) fn set_expansions(
        &mut self,
        view: ViewId,
        expansions: Option<(Selection, Vec<Selection>)>,
    ) {
        if let Some(v) = self.views.get_mut(&view) {
            v.expansions = expansions;
        }
    }

    /// One key press. While a prompt is open it edits the prompt's line
    /// and the keymap is not used: printable text goes in; `backspace`,
    /// `del`, `left`, `right`, `home` / `C-a`, `end` / `C-e`, `C-u` (clear
    /// to start) and `C-w` (word back) edit; `up` / `down` go through the
    /// history, `tab` / `S-tab` complete the command name, `C-v` / `C-V`
    /// paste the clipboard and `C-r` then a name a register, `ret` runs
    /// the line, `esc` / `C-c` and `backspace` on an empty line cancel. The
    /// quit question takes `y`, `n` and `esc` / `C-c`.
    ///
    /// Otherwise, in normal mode with no keys pending, digits make up
    /// the count. Other keys join the pending keys and are looked up in
    /// the keymap: a command runs with the count, a prefix waits for the
    /// next key. An unbound key types its text in insert mode when it is
    /// the first key and has no `C-` or `A-`; otherwise its fallback is
    /// tried, and if that is unbound too the key and the pending input
    /// are dropped. While a macro is recorded, the key is recorded after
    /// it is handled.
    ///
    /// # Errors
    ///
    /// As `run` and `insert_text`.
    pub fn key(&mut self, press: &KeyPress, now: Instant) -> Result<(), EditorError> {
        if let Some(waiting) = &mut self.window.waiting {
            if press.key == Key::new(KeyCode::Esc, Modifiers::NONE) {
                return self.cancel_paste();
            }
            return waiting.hold(Held::Key(press.clone(), now));
        }
        self.window.macros.learn(press);
        let recorded = self.window.macros.records_input();
        self.follow_inserting();
        let stood = self.conversations_before();
        let result = self.dispatch_key(press, now);
        self.conversations_after(stood);
        self.settle_snippet();
        self.settle_labels();
        self.settle_panels();
        self.settle_dashboard();
        self.settle_popups();
        self.offer_primary();
        self.open_offer();
        if recorded {
            let idle = self.window.pending.is_empty();
            self.window.macros.record(press.key, idle);
        }
        result
    }

    pub(crate) fn dispatch_key(
        &mut self,
        press: &KeyPress,
        now: Instant,
    ) -> Result<(), EditorError> {
        self.window.message = None;
        self.note_agent_key(now);
        if self.window.labels.as_ref().is_some_and(Labels::is_live) {
            return self.label_key(press, now);
        }
        if self.window.picker.is_some() {
            self.close_popups();
            let result = self.picker_key(press, now);
            self.note_workspace_query(now);
            self.note_live_query(now);
            return result;
        }
        if self.window.explorer.is_some() {
            self.close_popups();
            return self.explorer_key(press);
        }
        if let Some(kind) = self
            .window
            .prompt
            .as_ref()
            .map(|prompt| prompt.kind().clone())
        {
            return self.open_prompt_key(&kind, press, now);
        }
        if self.window.panel_focus.is_some() {
            self.close_popups();
            return self.panel_key(press, now);
        }
        if self.window.pending.is_empty()
            && let Some(result) = self.popup_key(press, now)
        {
            return result;
        }
        if self.window.pending.is_empty() && self.stop_shell_key(press) {
            return Ok(());
        }
        if let Some(result) = self.dashboard_key(press.key, now) {
            return result;
        }
        if self.window.pending.is_empty()
            && let Some(result) = self.log_key(press)
        {
            return result;
        }
        if self.window.pending.is_empty()
            && let Some(result) = self.agent_key(press, now)
        {
            return result;
        }
        let before = (
            self.focused_view().document(),
            self.focused_document().version(),
        );
        let in_log = self.window.mode != Mode::Insert && self.git_log_document() == Some(before.0);
        match self
            .window
            .pending
            .feed(&self.keymap, self.window.mode, in_log, press)
        {
            Action::Run {
                name,
                count,
                register,
                char,
                second_char,
            } => {
                let invocation = Invocation {
                    count,
                    register,
                    char,
                    second_char,
                    now,
                };
                let mode_before = self.window.mode;
                let waited = self.window.waiting.is_some();
                self.window.recording.not_a_change = false;
                let result = self.run(name, invocation);
                self.window.pending.forget_ran();
                if result.is_ok() {
                    let pasting = !waited
                        && self.window.waiting.as_ref().is_some_and(|waiting| {
                            matches!(waiting.into, PasteInto::Selection { .. })
                        });
                    self.note_change(name, invocation, mode_before, before, pasting);
                }
                let after = (
                    self.focused_view().document(),
                    self.focused_document().version(),
                );
                if self.window.mode == Mode::Insert && after.0 == before.0 && after != before {
                    self.popups_edited();
                }
                result
            }
            Action::Type(text) => self.type_text(text, now).map(|_| ()),
            Action::Wait | Action::Drop => Ok(()),
            Action::UnknownRegister(name) => Err(EditorError::UnknownRegister(name)),
        }
    }

    /// Applies `tx` as an edit made from `view` and records it. The view
    /// gets the transaction's selection, or its own mapped through the
    /// change; other views on the document map theirs. An edit that would
    /// join a lone `\r` with a `\n` into one break also turns that `\r`
    /// into the document's line ending, so both stay breaks.
    ///
    /// # Errors
    ///
    /// `UnknownView`; `ReadOnly`; `History` as in `History::apply`.
    /// Nothing changes then.
    pub fn apply(
        &mut self,
        view: ViewId,
        tx: &Transaction,
        now: Instant,
    ) -> Result<(), EditorError> {
        self.apply_recorded(view, tx, now, Record::Grouped)
    }

    /// As `apply` for a text move: the edit joins the undo step of the
    /// move before it when the view still shows the document, revision,
    /// selection and mode that move left, else it starts a new one.
    ///
    /// # Errors
    ///
    /// As `apply`.
    pub(crate) fn apply_joined(
        &mut self,
        view: ViewId,
        tx: &Transaction,
        now: Instant,
    ) -> Result<(), EditorError> {
        let mode = self.window.mode;
        let joins = {
            let v = self.view(view)?;
            let revision = self.document(v.document)?.history.current();
            v.move_run
                .as_ref()
                .is_some_and(|(document, at, selection, was)| {
                    *document == v.document
                        && *at == revision
                        && *selection == v.selection
                        && *was == mode
                })
        };
        let record = if joins {
            Record::Joined
        } else {
            Record::Sealed
        };
        self.apply_recorded(view, tx, now, record)?;
        let Some(v) = self.views.get(&view) else {
            return Ok(());
        };
        let run = self
            .documents
            .get(&v.document)
            .map(|doc| (v.document, doc.history.current(), v.selection.clone(), mode));
        if let Some(v) = self.views.get_mut(&view) {
            v.move_run = run;
        }
        Ok(())
    }

    fn apply_recorded(
        &mut self,
        view: ViewId,
        tx: &Transaction,
        now: Instant,
        record: Record,
    ) -> Result<(), EditorError> {
        let (document, before) = {
            let v = self.view(view)?;
            (v.document, v.selection.clone())
        };
        if self.window.preview_document == Some(document) {
            self.window.preview_document = None;
        }
        let now = self.clock.at(now);
        let doc = self.writable(document)?;
        let fix = keep_breaks(&doc.rope, tx.changes(), doc.line_ending.as_str())
            .map_err(HistoryError::from)?;
        let after = tx
            .selection()
            .cloned()
            .unwrap_or_else(|| before.map(tx.changes()));
        let kept;
        let tx = if fix.is_identity() {
            tx
        } else {
            let changes = tx.changes().compose(&fix).map_err(HistoryError::from)?;
            let after = after.transform(|range| {
                Range::new(map_kept(&fix, range.anchor), map_kept(&fix, range.head))
            });
            kept = Transaction::new(changes).with_selection(after);
            &kept
        };
        if doc.saved == Some(doc.history.current()) {
            doc.history.restart_group();
        }
        let text_before = doc.before_edit();
        match record {
            Record::Grouped => doc.history.apply(tx, &before, &mut doc.rope, now)?,
            Record::Joined => {
                let saved = doc.saved;
                doc.history
                    .apply_joined(tx, &before, &mut doc.rope, now, saved)?;
            }
            Record::Sealed => {
                doc.history.seal();
                doc.history.apply(tx, &before, &mut doc.rope, now)?;
            }
        }
        doc.edited(text_before, tx.changes());
        let after = tx.selection().cloned().unwrap_or(after);
        self.land(view, document, tx.changes(), after);
        Ok(())
    }

    /// Moves the document's history one step back; false at the root.
    ///
    /// # Errors
    ///
    /// `UnknownView`, `ReadOnly`.
    pub fn undo(&mut self, view: ViewId) -> Result<bool, EditorError> {
        self.step_history(view, History::undo)
    }

    /// Moves the document's history one step forward; false at a leaf.
    ///
    /// # Errors
    ///
    /// `UnknownView`, `ReadOnly`.
    pub fn redo(&mut self, view: ViewId) -> Result<bool, EditorError> {
        self.step_history(view, History::redo)
    }

    /// Moves the document's history to `revision`, across branches; false
    /// when it is there already.
    ///
    /// # Errors
    ///
    /// `UnknownView`, `ReadOnly`; `History` for a revision the history
    /// does not have.
    pub(crate) fn go_to_revision(
        &mut self,
        view: ViewId,
        revision: Revision,
    ) -> Result<bool, EditorError> {
        self.step_history(view, |history, rope| history.jump_to(revision, rope))
    }

    fn step_history(
        &mut self,
        view: ViewId,
        step: impl FnOnce(&mut History, &mut Rope) -> Result<Option<Transaction>, HistoryError>,
    ) -> Result<bool, EditorError> {
        let document = self.view(view)?.document;
        let doc = self.writable(document)?;
        let text_before = doc.before_edit();
        let tx = step(&mut doc.history, &mut doc.rope)?;
        if let Some(tx) = &tx {
            doc.edited(text_before, tx.changes());
        }
        Ok(self.land_step(view, document, tx))
    }

    /// Runs a registered command. Unless the mode after it is insert, the
    /// focused document's history is sealed afterwards, also when the
    /// command fails.
    ///
    /// # Errors
    ///
    /// `UnknownCommand`, or the command's own error.
    pub fn run(&mut self, name: &str, invocation: Invocation) -> Result<(), EditorError> {
        let command = *self
            .registry
            .get(name)
            .ok_or_else(|| EditorError::UnknownCommand(name.to_owned()))?;
        if !self.command_on(command.name) {
            let rest = &command.name[EXPERIMENTAL_PREFIX.len()..];
            let experiment = self
                .settings
                .experiments()
                .of_command(command.name)
                .unwrap_or(rest);
            return Err(EditorError::ExperimentOff(experiment.to_owned()));
        }
        if let Some(why) = self.refused_remotely(command.name) {
            self.set_message(why);
            return Ok(());
        }
        if command.scope == Scope::Text {
            self.leave_panel();
        }
        if self.window.mode == Mode::Insert && self.snippet_before(command.name, invocation.now)? {
            return self.after_command(Ok(()));
        }
        let result = (command.run)(&mut Context::new(self, Some(command.name), invocation));
        self.after_command(result)
    }

    pub(super) fn after_command(
        &mut self,
        result: Result<(), EditorError>,
    ) -> Result<(), EditorError> {
        if self.window.mode != Mode::Insert {
            self.seal_focused();
        }
        self.scroll_to_cursor(self.window.focused);
        result
    }

    /// Typed text: into the `:` line while one is open; else in insert
    /// mode, inserted at every cursor of the focused view, which then sits
    /// after it. Not sealed, so typing merges into one undo step until a
    /// pause or a command. False and no change outside insert mode, for
    /// empty text, and while the quit question is open. While a system
    /// paste is read the text is held and true returned.
    ///
    /// # Errors
    ///
    /// As `apply`; `InputDropped` when too much input is held.
    pub fn insert_text(&mut self, text: &str, now: Instant) -> Result<bool, EditorError> {
        if let Some(waiting) = &mut self.window.waiting {
            return waiting
                .hold(Held::Text(text.to_owned(), now))
                .map(|()| true);
        }
        self.follow_inserting();
        let recorded = self.window.macros.records_input();
        let typed = self.type_text(text, now);
        self.settle_snippet();
        self.settle_popups();
        self.offer_primary();
        if recorded && matches!(typed, Ok(true)) {
            self.window.macros.record_text(text);
        }
        typed
    }

    pub(crate) fn type_text(&mut self, text: &str, now: Instant) -> Result<bool, EditorError> {
        if let Some(picker) = &mut self.window.picker {
            let typed = printable(Some(text)).is_some();
            if typed {
                picker.insert(text);
                self.switch_typed_prefix();
                self.note_live_query(now);
            }
            return Ok(typed);
        }
        if self.window.explorer.is_some() {
            return Ok(self.explorer_text(text));
        }
        if let Some(prompt) = &mut self.window.prompt {
            let line = prompt.kind().is_comment_text()
                || matches!(
                    prompt.kind(),
                    PromptKind::Command
                        | PromptKind::Search(_)
                        | PromptKind::Shell(_)
                        | PromptKind::SurroundTag(_)
                        | PromptKind::Rename
                        | PromptKind::ReplaceFiles
                        | PromptKind::Branch
                        | PromptKind::SshTarget
                        | PromptKind::AgentRefusal { .. }
                        | PromptKind::AgentAnswer { .. }
                        | PromptKind::Answer
                        | PromptKind::Secret
                );
            let typed = line && printable(Some(text)).is_some();
            if typed {
                let before = prompt.input().to_owned();
                prompt.insert(text);
                self.after_line_edit(Some(&before));
            }
            return Ok(typed);
        }
        if self.window.mode != Mode::Insert || text.is_empty() {
            return Ok(false);
        }
        self.writable(self.focused_view().document)?;
        self.take_placeholder(now)?;
        let view = self.window.focused;
        let doc = self.focused_document();
        let rope = doc.text().slice(..);
        let pairs = self.pairs_of(doc);
        let mut chars = text.chars();
        let single = chars.next().filter(|_| chars.next().is_none());
        let tx = pairs::transaction(
            rope,
            self.focused_view().selection(),
            |pos| (Edit::insert(pos, text), text.chars().count()),
            |pos| single.and_then(|c| pairs::typed(rope, pos, c, pairs)),
        )?;
        self.apply(view, &tx, now)?;
        let settled = commands::settle(
            self.focused_document().text().slice(..),
            self.focused_view().selection(),
            self.window.mode,
            snap_to_grapheme_next,
        );
        if let Some(selection) = settled {
            self.set_selection(view, selection)?;
        }
        self.popups_typed(text, now);
        Ok(true)
    }

    #[must_use]
    pub const fn registers(&self) -> &Registers {
        self.histories.registers()
    }

    /// Whether Glyph holds `target`; while it does, pastes from it use the
    /// kept value at once.
    pub const fn set_selection_owned(&mut self, target: SelectionTarget, owned: bool) {
        self.histories.registers_mut().set_owned(target, owned);
    }

    /// Whether the system clipboard can be reached; without it `+` and `*`
    /// are registers inside Glyph.
    pub const fn set_clipboard_available(&mut self, available: bool) {
        self.histories.registers_mut().set_available(available);
    }

    /// False for an `exp_` command whose experiment is off or unknown.
    pub(crate) fn command_on(&self, name: &str) -> bool {
        command_on(self.settings.experiments(), name)
    }

    /// The pairs typing in `doc` uses: its language's, none while
    /// pairing is off.
    pub(crate) fn pairs_of(&self, doc: &Document) -> &[(char, char)] {
        let language = doc
            .path()
            .and_then(|path| self.languages.language_for(path));
        pairs::pairs_for(self.settings.auto_pairs(), language)
    }

    /// The `seq` of the system paste input waits for.
    #[must_use]
    pub fn waiting_paste(&self) -> Option<u64> {
        self.window.waiting.as_ref().map(|waiting| waiting.seq)
    }

    /// Stores `values` in the register; for `+` and `*` also offers them
    /// to other apps.
    pub(crate) fn write_register(&mut self, name: char, values: Vec<Rope>) {
        if let Some(target) = SelectionTarget::of_register(name) {
            if self.histories.registers().available() {
                let separator = self.focused_document().line_ending();
                self.request(Request::Ui(UiRequest::SetSelection {
                    target,
                    text: ClipText::new(values.clone(), separator),
                }));
            } else {
                self.tell_unavailable();
            }
        }
        self.histories.registers_mut().set(name, values);
    }

    /// The message that the system clipboard cannot be reached, once.
    pub(crate) fn tell_unavailable(&mut self) {
        if self.histories.registers_mut().tell_unavailable() {
            self.set_message(PasteError::Unavailable.to_string());
        }
    }

    /// Asks for `target`'s text; input is held until it comes.
    pub(crate) fn start_paste(&mut self, target: SelectionTarget, into: PasteInto) {
        let seq = self.histories.next_paste();
        self.window.pending.clear();
        self.window.waiting = Some(Waiting {
            seq,
            into,
            held: VecDeque::new(),
        });
        self.request(Request::Ui(UiRequest::Paste { target, seq }));
    }

    /// The text of the system paste `seq`, pasted at the selection as the
    /// command that asked would have, or into the prompt that asked while
    /// it is open; then the held input runs in order. A result for
    /// another `seq` is dropped.
    ///
    /// # Errors
    ///
    /// The paste's error, else the first error of the held input.
    pub(crate) fn paste_result_here(
        &mut self,
        seq: u64,
        target: SelectionTarget,
        result: Result<String, PasteError>,
        now: Instant,
    ) -> Result<(), EditorError> {
        let Some(waiting) = self.window.waiting.take_if(|waiting| waiting.seq == seq) else {
            return Ok(());
        };
        let pasted = match result {
            Ok(text) => {
                if !text.is_empty() {
                    self.histories
                        .registers_mut()
                        .set(target.register(), vec![Rope::from_str(&text)]);
                }
                match waiting.into {
                    PasteInto::Selection { placement, count } => {
                        let invocation = Invocation {
                            count,
                            register: None,
                            char: None,
                            second_char: None,
                            now,
                        };
                        let result = commands::paste_text(
                            &mut Context::new(self, None, invocation),
                            &text,
                            placement,
                        );
                        self.after_command(result)
                    }
                    PasteInto::Prompt(id) => {
                        self.insert_into_prompt(id, &text);
                        Ok(())
                    }
                }
            }
            Err(err) => Err(EditorError::Paste(err)),
        };
        self.fit_focused();
        let replayed = self.replay(waiting.held);
        self.offer_primary();
        pasted.and(replayed)
    }

    /// Gives up the system paste `seq`: nothing is pasted, the held input
    /// runs.
    ///
    /// # Errors
    ///
    /// `Paste(TimedOut)` when it was still waited for; errors of the held
    /// input are dropped then.
    pub(crate) fn paste_timeout_here(&mut self, seq: u64) -> Result<(), EditorError> {
        let Some(waiting) = self.window.waiting.take_if(|waiting| waiting.seq == seq) else {
            return Ok(());
        };
        self.fit_focused();
        self.replay(waiting.held).ok();
        self.offer_primary();
        Err(EditorError::Paste(PasteError::TimedOut))
    }

    fn cancel_paste(&mut self) -> Result<(), EditorError> {
        let Some(waiting) = self.window.waiting.take() else {
            return Ok(());
        };
        self.fit_focused();
        let replayed = self.replay(waiting.held);
        self.offer_primary();
        replayed
    }

    /// Runs held input; a paste it starts holds the rest again.
    fn replay(&mut self, held: VecDeque<Held>) -> Result<(), EditorError> {
        let mut first = Ok(());
        for event in held {
            let result = match event {
                Held::Key(press, at) => self.key(&press, at),
                Held::Text(text, at) => self.insert_text(&text, at).map(drop),
            };
            if first.is_ok() {
                first = result;
            }
        }
        first
    }

    /// Offers the focused primary range as the primary selection when it
    /// is longer than one grapheme and not the one offered last.
    pub(crate) fn offer_primary(&mut self) {
        if !self.settings.primary_selection() || self.window.waiting.is_some() {
            return;
        }
        let view = self.focused_view();
        let document = view.document;
        let range = view.selection.primary();
        let doc = &self.documents[&document];
        let text = doc.rope.slice(..);
        if range.is_empty() || next_grapheme_boundary(text, range.from()) >= range.to() {
            return;
        }
        let offered = (document, doc.version, range);
        if !self.histories.offer(offered) {
            return;
        }
        let values = vec![Rope::from(text.slice(range.from()..range.to()))];
        if self.histories.registers().available() {
            let separator = doc.line_ending;
            self.request(Request::Ui(UiRequest::SetSelection {
                target: SelectionTarget::Primary,
                text: ClipText::new(values.clone(), separator),
            }));
        }
        self.histories.registers_mut().set(PRIMARY, values);
    }
}

pub(super) fn command_on(experiments: &Experiments, name: &str) -> bool {
    !name.starts_with(EXPERIMENTAL_PREFIX)
        || experiments
            .of_command(name)
            .is_some_and(|experiment| experiments.is_on(experiment))
}
