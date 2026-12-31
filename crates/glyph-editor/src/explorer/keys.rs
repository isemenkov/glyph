use std::path::Path;

use glyph_config::{Key, KeyCode, Modifiers};

use super::{Explorer, ExplorerMode, Listing, Step};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::input::{KeyPress, has_command_modifier, printable};
use crate::layout::Axis;
use crate::line::LineInput;
use crate::request::{Request, SearchRequest};

impl Explorer {
    /// The selected row opened: a directory entered, a file opened.
    pub(super) fn accept(&self, axis: Option<Axis>) -> Step {
        match self.selected_path() {
            Some((path, true)) if axis.is_none() => Step::Enter(path.to_path_buf()),
            Some((path, false)) => Step::Open(path.to_path_buf(), axis),
            _ => Step::Done,
        }
    }

    fn key(&mut self, key: Key) -> Step {
        let ctrl = key.mods == Modifiers::CTRL;
        let alt = key.mods == Modifiers::ALT;
        let shift = key.mods == Modifiers::SHIFT;
        let plain = key.mods.is_empty();
        let was_help = std::mem::take(&mut self.help);
        let g = std::mem::take(&mut self.g);
        if self.question.is_some() {
            return Step::Answer(plain && key.code == KeyCode::Char('y'));
        }
        if self.mode == ExplorerMode::Edit {
            return self.edit_key(key);
        }
        match key.code {
            KeyCode::Char('c') if ctrl => return Step::Close,
            KeyCode::Char('p') if alt => return Step::TogglePreview,
            KeyCode::Up if shift => return Step::PreviewLines(-1),
            KeyCode::Down if shift => return Step::PreviewLines(1),
            KeyCode::PageUp if shift => return Step::PreviewPages(-1),
            KeyCode::PageDown if shift => return Step::PreviewPages(1),
            KeyCode::Tab if plain => return Step::ToggleDeep,
            KeyCode::Down if plain => self.step_by(1),
            KeyCode::Char('n') if ctrl => self.step_by(1),
            KeyCode::Up if plain => self.step_by(-1),
            KeyCode::Char('p') if ctrl => self.step_by(-1),
            KeyCode::PageDown if plain => self.step_by(self.page()),
            KeyCode::PageUp if plain => self.step_by(-self.page()),
            KeyCode::Char('d') if ctrl => self.step_by(self.half()),
            KeyCode::Char('u') if ctrl && self.mode == ExplorerMode::Rows => {
                self.step_by(-self.half());
            }
            KeyCode::Char('s') if ctrl => return self.accept(Some(Axis::Horizontal)),
            KeyCode::Char('v') if ctrl => return self.accept(Some(Axis::Vertical)),
            _ => {
                return match self.mode {
                    ExplorerMode::Rows => self.row_key(key, was_help, g),
                    ExplorerMode::Filter => self.filter_key(key),
                    ExplorerMode::Edit => self.edit_key(key),
                };
            }
        }
        Step::Done
    }

    fn row_key(&mut self, key: Key, was_help: bool, g: bool) -> Step {
        if key.mods == Modifiers::ALT && key.code == KeyCode::Char('a') {
            self.mark_all();
            return Step::Done;
        }
        if !key.mods.is_empty() {
            return Step::Other;
        }
        match key.code {
            KeyCode::Esc if self.filter.is_some() => self.clear_filter(),
            KeyCode::Esc => return Step::Escape,
            KeyCode::Char('q') => return Step::Close,
            KeyCode::Char(' ') => self.toggle_mark(),
            KeyCode::Char('a') => return Step::Create,
            KeyCode::Char('r') => return Step::Rename { end: false },
            KeyCode::Char('R') => return Step::Rename { end: true },
            KeyCode::Char('y') => return Step::Take { copy: true },
            KeyCode::Char('x') => return Step::Take { copy: false },
            KeyCode::Char('p') => return Step::Paste,
            KeyCode::Char('d') => return Step::Delete,
            KeyCode::Char('i') if self.for_agent => return Step::ForAgent { show: false },
            KeyCode::Char('I') if self.for_agent => return Step::ForAgent { show: true },
            KeyCode::Char('j') => self.step_by(1),
            KeyCode::Char('k') => self.step_by(-1),
            KeyCode::Char('g') if g => self.go_to(0),
            KeyCode::Char('g') => self.g = true,
            KeyCode::Home => self.go_to(0),
            KeyCode::Char('G') | KeyCode::End => self.go_to(usize::MAX),
            KeyCode::Char('l') | KeyCode::Right | KeyCode::Enter => return self.accept(None),
            KeyCode::Char('h') | KeyCode::Left | KeyCode::Backspace if self.deep.is_some() => {
                return Step::ToggleDeep;
            }
            KeyCode::Char('h') | KeyCode::Left | KeyCode::Backspace => return Step::Up,
            KeyCode::Char('/') => {
                self.mode = ExplorerMode::Filter;
                self.filter.get_or_insert_default().end();
                self.show_selected();
            }
            KeyCode::Char('v') => return Step::TogglePreview,
            KeyCode::Char('.') => return Step::ToggleHidden,
            KeyCode::Char('~') => return Step::Home,
            KeyCode::Char('-') => return Step::DocumentDir,
            KeyCode::Char('_') => return Step::Root,
            KeyCode::Char('?') => self.help = !was_help,
            _ => return Step::Other,
        }
        Step::Done
    }

    fn filter_key(&mut self, key: Key) -> Step {
        let ctrl = key.mods == Modifiers::CTRL;
        let plain = key.mods.is_empty();
        match key.code {
            KeyCode::Esc if plain => self.clear_filter(),
            KeyCode::Enter if plain => {
                self.mode = ExplorerMode::Rows;
                if self.query().is_empty() {
                    self.filter = None;
                }
                self.show_selected();
            }
            KeyCode::Backspace if plain && self.query().is_empty() => self.clear_filter(),
            KeyCode::Backspace if plain => self.edit_filter(LineInput::backspace),
            KeyCode::Delete if plain => self.edit_filter(LineInput::delete),
            KeyCode::Left if plain => self.edit_filter(LineInput::left),
            KeyCode::Right if plain => self.edit_filter(LineInput::right),
            KeyCode::Home if plain => self.edit_filter(LineInput::home),
            KeyCode::Char('a') if ctrl => self.edit_filter(LineInput::home),
            KeyCode::End if plain => self.edit_filter(LineInput::end),
            KeyCode::Char('e') if ctrl => self.edit_filter(LineInput::end),
            KeyCode::Char('u') if ctrl => self.edit_filter(LineInput::clear_to_start),
            KeyCode::Char('w') if ctrl => self.edit_filter(LineInput::delete_word_back),
            _ => return Step::Other,
        }
        Step::Done
    }

    /// A key while a row's name is typed: `ret` applies it, `esc` puts
    /// the row back.
    fn edit_key(&mut self, key: Key) -> Step {
        let ctrl = key.mods == Modifiers::CTRL;
        let plain = key.mods.is_empty();
        match key.code {
            KeyCode::Char('c') if ctrl => self.end_edit(),
            KeyCode::Esc if plain => self.end_edit(),
            KeyCode::Enter if plain => return Step::Apply,
            KeyCode::Backspace if plain => self.edit_line(LineInput::backspace),
            KeyCode::Delete if plain => self.edit_line(LineInput::delete),
            KeyCode::Left if plain => self.edit_line(LineInput::left),
            KeyCode::Right if plain => self.edit_line(LineInput::right),
            KeyCode::Home if plain => self.edit_line(LineInput::home),
            KeyCode::Char('a') if ctrl => self.edit_line(LineInput::home),
            KeyCode::End if plain => self.edit_line(LineInput::end),
            KeyCode::Char('e') if ctrl => self.edit_line(LineInput::end),
            KeyCode::Char('u') if ctrl => self.edit_line(LineInput::clear_to_start),
            KeyCode::Char('w') if ctrl => self.edit_line(LineInput::delete_word_back),
            _ => return Step::Other,
        }
        Step::Edited
    }
}

impl Editor {
    fn toggle_deep(&mut self) {
        let id = self.serials.next_picker();
        let Some(explorer) = &mut self.window.explorer else {
            return;
        };
        if explorer.deep.is_some() {
            let dir = explorer.dir.clone();
            let filter = explorer.filter.take();
            let mode = explorer.mode;
            explorer.reset(dir, None);
            explorer.filter = filter;
            explorer.mode = mode;
            let request = explorer.list();
            self.requests.push(request);
            return;
        }
        let filter = explorer.filter.take();
        let mode = explorer.mode;
        let dir = explorer.dir.clone();
        explorer.reset(dir.clone(), None);
        explorer.filter = filter;
        explorer.mode = mode;
        explorer.deep = Some(id);
        explorer.listing = Listing::Coming;
        self.requests
            .push(Request::Search(SearchRequest::ListFiles {
                picker: id,
                root: dir,
            }));
    }

    /// A key while the explorer is open; the keymap is not used.
    pub(crate) fn explorer_key(&mut self, press: &KeyPress) -> Result<(), EditorError> {
        let Some(explorer) = &mut self.window.explorer else {
            return Ok(());
        };
        let mut step = explorer.key(press.key);
        if step == Step::Other {
            if matches!(explorer.mode, ExplorerMode::Filter | ExplorerMode::Edit)
                && !has_command_modifier(press.key)
                && let Some(text) = printable(press.text.as_deref())
            {
                explorer.insert(text);
                self.say_edit_error();
                return Ok(());
            }
            if let Some(fallback) = press.fallback {
                step = explorer.key(fallback);
            }
        }
        self.explorer_step(step)
    }

    pub(super) fn explorer_step(&mut self, step: Step) -> Result<(), EditorError> {
        match step {
            Step::Done | Step::Other => {}
            Step::Close => self.close_explorer(),
            Step::Open(path, axis) => return self.explorer_open(path, axis),
            Step::Enter(dir) => self.explorer_enter(dir, None),
            Step::Up => {
                let Some(explorer) = &self.window.explorer else {
                    return Ok(());
                };
                let dir = explorer.dir.clone();
                if let Some(parent) = dir.parent() {
                    self.explorer_enter(parent.to_path_buf(), Some(dir));
                }
            }
            Step::Home => {
                if let Some(home) = self.project.home().map(Path::to_path_buf) {
                    self.explorer_enter(home, None);
                }
            }
            Step::DocumentDir => {
                let (dir, keep) = self.document_dir();
                self.explorer_enter(dir, keep);
            }
            Step::Root => {
                let root = self.project.root().to_path_buf();
                self.explorer_enter(root, None);
            }
            Step::ToggleDeep => self.toggle_deep(),
            Step::TogglePreview => self.pickers.preview_on = !self.pickers.preview_on,
            Step::ToggleHidden => {
                if let Some(explorer) = &mut self.window.explorer {
                    explorer.hidden = !explorer.hidden;
                    self.window.explorer_state.hidden = explorer.hidden;
                    if !explorer.deep() {
                        let request = explorer.relist();
                        self.requests.push(request);
                    }
                    self.forget_previews();
                }
            }
            Step::PreviewLines(lines) => {
                self.scroll_picker_preview(lines);
            }
            Step::PreviewPages(pages) => {
                let rows = self.pickers.preview_rows.unwrap_or(1).max(1);
                let rows = isize::try_from(rows).unwrap_or(isize::MAX);
                self.scroll_picker_preview(pages.saturating_mul(rows));
            }
            Step::Create => self.explorer_create(),
            Step::Rename { end } => self.explorer_rename(end),
            Step::Apply => self.explorer_apply(),
            Step::Edited => self.say_edit_error(),
            Step::Take { copy } => self.explorer_take(copy),
            Step::Paste => self.explorer_paste(),
            Step::Delete => self.explorer_delete(),
            Step::ForAgent { show } => {
                let Some(explorer) = &self.window.explorer else {
                    return Ok(());
                };
                let paths = explorer.chosen().into_iter().map(|(path, _)| path);
                let paths = paths.collect();
                self.close_explorer();
                return self.add_paths_to_agent(paths, show);
            }
            Step::Answer(yes) => self.answer_file_question(yes),
            Step::Escape => {
                let marked = self
                    .window
                    .explorer
                    .as_ref()
                    .is_some_and(|explorer| explorer.marked_count() > 0);
                if marked || self.explorer_taken.is_some() {
                    self.explorer_taken = None;
                    if let Some(explorer) = &mut self.window.explorer {
                        explorer.clear_marks();
                    }
                } else {
                    self.close_explorer();
                }
            }
        }
        Ok(())
    }
}
