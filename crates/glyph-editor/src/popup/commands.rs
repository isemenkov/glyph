use super::Menu;
use crate::document::DocumentId;
use crate::editor::Editor;

impl Editor {
    /// The menu of commands at the word the cursor is in, at the start of an
    /// agent's prompt; an open one stays.
    pub(crate) fn offer_commands(&mut self) {
        self.start_for_commands();
        let focused = (self.window.focused, self.focused_view().document());
        let open = self.window.popups.menu.as_ref();
        if open.is_none_or(|menu| !menu.is_commands() || (menu.view, menu.document) != focused) {
            self.open_commands();
        }
    }

    fn open_commands(&mut self) {
        if let Some(start) = self.command_word_here() {
            self.open_menu_of(start, self.slash_items());
        }
    }

    /// The agent told its commands: an open menu shows them, with the row
    /// chosen kept, and one opens for a word that matched none before.
    pub(crate) fn commands_came(&mut self, prompt: DocumentId) {
        if self.focused_view().document() != prompt || self.command_word_here().is_none() {
            return;
        }
        let open = self.window.popups.menu.as_ref();
        if open.is_some_and(|menu| !menu.is_commands())
            || open.is_none() && (!self.window.popups.settings.auto || self.starts_with_command())
        {
            return;
        }
        let chosen = open
            .filter(|menu| menu.chosen)
            .and_then(|menu| Some(menu.item(menu.selected)?.label.clone()));
        self.open_commands();
        let rows = self.window.popups.menu_rows();
        if let (Some(label), Some(menu)) = (chosen, &mut self.window.popups.menu) {
            menu.choose(&label, rows);
        }
        self.highlight_menu();
        self.refresh_doc();
    }
}

impl Menu {
    /// Chooses the row `label`, if there is one.
    fn choose(&mut self, label: &str, rows: usize) {
        let at = (0..self.len()).find(|&n| self.item(n).is_some_and(|item| item.label == label));
        let Some(at) = at else {
            return;
        };
        self.selected = at;
        self.chosen = true;
        self.scroll = (at + 1).saturating_sub(rows.max(1));
    }
}
