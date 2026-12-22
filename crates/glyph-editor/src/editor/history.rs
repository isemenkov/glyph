use std::collections::VecDeque;

use glyph_core::Range;

use crate::command::Invocation;
use crate::document::DocumentId;
use crate::edit::jump::Marks;
use crate::prompt::{self, HISTORY_LEN};
use crate::register::Registers;
use crate::repeat::Change;
use crate::session::{History, RECENT_COMMANDS};

/// What the editor recalls later: typed lines, registers, marks and the
/// last motion, change and label jump.
#[derive(Debug, Default)]
pub(crate) struct Histories {
    commands: VecDeque<String>,
    searches: VecDeque<String>,
    shell: VecDeque<String>,
    /// Palette labels of the commands run from it, newest first.
    recent_commands: VecDeque<String>,
    registers: Registers,
    next_paste: u64,
    /// The range last offered as the primary selection, with its document
    /// and version.
    offered: Option<(DocumentId, u64, Range)>,
    /// The motion `repeat_last_motion` runs again, with what it was run
    /// with.
    last_motion: Option<(&'static str, Invocation)>,
    /// The change `repeat_last_change` makes again.
    last_change: Option<Change>,
    /// The pair the last label jump was given, for `g w ret`.
    last_label_pair: Option<(char, char)>,
    marks: Marks,
}

impl Histories {
    pub(crate) const fn commands(&self) -> &VecDeque<String> {
        &self.commands
    }

    pub(crate) const fn searches(&self) -> &VecDeque<String> {
        &self.searches
    }

    pub(crate) const fn shell(&self) -> &VecDeque<String> {
        &self.shell
    }

    pub(crate) fn remember_command(&mut self, line: &str) {
        prompt::remember(&mut self.commands, line);
    }

    pub(crate) fn remember_search(&mut self, line: &str) {
        prompt::remember(&mut self.searches, line);
    }

    pub(crate) fn remember_shell(&mut self, line: &str) {
        prompt::remember(&mut self.shell, line);
    }

    pub(crate) const fn recent_commands(&self) -> &VecDeque<String> {
        &self.recent_commands
    }

    /// Puts a palette label first among the recent commands.
    pub(crate) fn note_command(&mut self, label: String) {
        self.recent_commands.retain(|recent| *recent != label);
        self.recent_commands.push_front(label);
        self.recent_commands.truncate(RECENT_COMMANDS);
    }

    /// Writes the typed lines and recent commands into `history`.
    pub(crate) fn save(&self, history: &mut History) {
        history.commands = self.commands.iter().cloned().collect();
        history.searches = self.searches.iter().cloned().collect();
        history.shell = self.shell.iter().cloned().collect();
        history.palette = self.recent_commands.iter().cloned().collect();
    }

    /// Takes the typed lines and recent commands out of `history`, the
    /// newest up to the caps.
    pub(crate) fn seed(&mut self, history: &mut History) {
        fn newest(lines: Vec<String>, cap: usize) -> VecDeque<String> {
            let skip = lines.len().saturating_sub(cap);
            lines.into_iter().skip(skip).collect()
        }
        self.commands = newest(std::mem::take(&mut history.commands), HISTORY_LEN);
        self.searches = newest(std::mem::take(&mut history.searches), HISTORY_LEN);
        self.shell = newest(std::mem::take(&mut history.shell), HISTORY_LEN);
        self.recent_commands = std::mem::take(&mut history.palette)
            .into_iter()
            .take(RECENT_COMMANDS)
            .collect();
    }

    pub(crate) const fn registers(&self) -> &Registers {
        &self.registers
    }

    pub(crate) const fn registers_mut(&mut self) -> &mut Registers {
        &mut self.registers
    }

    pub(crate) const fn next_paste(&mut self) -> u64 {
        let seq = self.next_paste;
        self.next_paste += 1;
        seq
    }

    /// Records `offered` as the range last offered as the primary
    /// selection; false when it already was.
    pub(crate) fn offer(&mut self, offered: (DocumentId, u64, Range)) -> bool {
        if self.offered == Some(offered) {
            return false;
        }
        self.offered = Some(offered);
        true
    }

    pub(crate) const fn forget_offered(&mut self) {
        self.offered = None;
    }

    pub(crate) const fn last_motion(&self) -> Option<(&'static str, Invocation)> {
        self.last_motion
    }

    pub(crate) const fn set_last_motion(&mut self, name: &'static str, invocation: Invocation) {
        self.last_motion = Some((name, invocation));
    }

    pub(crate) const fn last_change(&self) -> Option<&Change> {
        self.last_change.as_ref()
    }

    pub(crate) fn set_last_change(&mut self, change: Change) {
        self.last_change = Some(change);
    }

    pub(crate) const fn last_label_pair(&self) -> Option<(char, char)> {
        self.last_label_pair
    }

    pub(crate) const fn set_last_label_pair(&mut self, pair: (char, char)) {
        self.last_label_pair = Some(pair);
    }

    pub(crate) const fn marks(&self) -> &Marks {
        &self.marks
    }

    pub(crate) const fn marks_mut(&mut self) -> &mut Marks {
        &mut self.marks
    }
}
