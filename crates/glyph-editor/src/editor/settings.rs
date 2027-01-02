use glyph_config::Experiments;

use crate::document::WHOLE_FILE_LIMIT;
use crate::panels::PanelSettings;

/// The values the binary sets from the config; the editor reads them.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct Settings {
    auto_pairs: bool,
    /// Whether undo histories are kept for the next run.
    undo_history: bool,
    /// Whether views wrap lines wider than their text area.
    soft_wrap: bool,
    /// Whether document views tint their blocks.
    code_blocks: bool,
    /// Cells between tab stops.
    tab_width: usize,
    dashboard_on_last_close: bool,
    /// The characters label jumps use, in order of preference.
    jump_labels: Vec<char>,
    /// Whether `/` and `?` label the visible matches while typed.
    search_labels: bool,
    primary_selection: bool,
    /// Whether `color-preview` is on.
    color_preview: bool,
    /// Whether `agent-status` is on.
    agent_status: bool,
    /// Whether `agent-tasks-box` is on.
    agent_tasks_box: bool,
    /// Whether `[lsp] semantic-tokens` is on.
    semantic_tokens: bool,
    /// Whether `[lsp] inlay-hints` is on.
    inlay_hints: bool,
    /// Whether `[lsp] code-lens` is on.
    code_lens: bool,
    /// Whether shown documents keep their symbols for the breadcrumbs.
    breadcrumbs: bool,
    /// Whether saving formats first in a language that does not say.
    auto_format: bool,
    experiments: Experiments,
    /// The theme in use, and every theme `:theme` can switch to.
    theme_name: String,
    theme_names: Vec<String>,
    panels: PanelSettings,
    scan_limit: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_pairs: true,
            undo_history: true,
            soft_wrap: false,
            code_blocks: true,
            tab_width: 4,
            dashboard_on_last_close: true,
            jump_labels: glyph_config::JUMP_LABELS_DEFAULT.chars().collect(),
            search_labels: false,
            primary_selection: true,
            color_preview: true,
            agent_status: false,
            agent_tasks_box: false,
            semantic_tokens: true,
            inlay_hints: false,
            code_lens: true,
            breadcrumbs: false,
            auto_format: false,
            experiments: Experiments::default(),
            theme_name: String::new(),
            theme_names: Vec::new(),
            panels: PanelSettings::default(),
            scan_limit: WHOLE_FILE_LIMIT,
        }
    }
}

impl Settings {
    pub(crate) const fn auto_pairs(&self) -> bool {
        self.auto_pairs
    }

    pub(crate) const fn set_auto_pairs(&mut self, on: bool) {
        self.auto_pairs = on;
    }

    pub(crate) const fn undo_history(&self) -> bool {
        self.undo_history
    }

    pub(crate) const fn set_undo_history(&mut self, on: bool) {
        self.undo_history = on;
    }

    pub(crate) const fn soft_wrap(&self) -> bool {
        self.soft_wrap
    }

    pub(crate) const fn set_soft_wrap(&mut self, on: bool) {
        self.soft_wrap = on;
    }

    pub(crate) const fn code_blocks(&self) -> bool {
        self.code_blocks
    }

    pub(crate) const fn set_code_blocks(&mut self, on: bool) {
        self.code_blocks = on;
    }

    pub(crate) const fn tab_width(&self) -> usize {
        self.tab_width
    }

    pub(crate) const fn set_tab_width(&mut self, cells: usize) {
        self.tab_width = cells;
    }

    pub(crate) const fn dashboard_on_last_close(&self) -> bool {
        self.dashboard_on_last_close
    }

    pub(crate) const fn set_dashboard_on_last_close(&mut self, on: bool) {
        self.dashboard_on_last_close = on;
    }

    pub(crate) fn jump_labels(&self) -> &[char] {
        &self.jump_labels
    }

    pub(crate) fn set_jump_labels(&mut self, labels: Vec<char>) {
        self.jump_labels = labels;
    }

    pub(crate) const fn search_labels(&self) -> bool {
        self.search_labels
    }

    pub(crate) const fn set_search_labels(&mut self, on: bool) {
        self.search_labels = on;
    }

    pub(crate) const fn primary_selection(&self) -> bool {
        self.primary_selection
    }

    pub(crate) const fn set_primary_selection(&mut self, on: bool) {
        self.primary_selection = on;
    }

    pub(crate) const fn color_preview(&self) -> bool {
        self.color_preview
    }

    pub(crate) const fn set_color_preview(&mut self, on: bool) {
        self.color_preview = on;
    }

    pub(crate) const fn semantic_tokens(&self) -> bool {
        self.semantic_tokens
    }

    pub(crate) const fn set_semantic_tokens(&mut self, on: bool) {
        self.semantic_tokens = on;
    }

    pub(crate) const fn inlay_hints(&self) -> bool {
        self.inlay_hints
    }

    pub(crate) const fn set_inlay_hints(&mut self, on: bool) {
        self.inlay_hints = on;
    }

    pub(crate) const fn code_lens(&self) -> bool {
        self.code_lens
    }

    pub(crate) const fn set_code_lens(&mut self, on: bool) {
        self.code_lens = on;
    }

    pub(crate) const fn agent_status(&self) -> bool {
        self.agent_status
    }

    pub(crate) const fn set_agent_status(&mut self, on: bool) {
        self.agent_status = on;
    }

    pub(crate) const fn agent_tasks_box(&self) -> bool {
        self.agent_tasks_box
    }

    pub(crate) const fn set_agent_tasks_box(&mut self, on: bool) {
        self.agent_tasks_box = on;
    }

    pub(crate) const fn breadcrumbs(&self) -> bool {
        self.breadcrumbs
    }

    pub(crate) const fn set_breadcrumbs(&mut self, on: bool) {
        self.breadcrumbs = on;
    }

    pub(crate) const fn auto_format(&self) -> bool {
        self.auto_format
    }

    pub(crate) const fn set_auto_format(&mut self, on: bool) {
        self.auto_format = on;
    }

    pub(crate) const fn experiments(&self) -> &Experiments {
        &self.experiments
    }

    pub(crate) fn set_experiments(&mut self, experiments: Experiments) {
        self.experiments = experiments;
    }

    pub(crate) fn theme_name(&self) -> &str {
        &self.theme_name
    }

    pub(crate) fn set_theme_name(&mut self, name: String) {
        self.theme_name = name;
    }

    pub(crate) fn theme_names(&self) -> &[String] {
        &self.theme_names
    }

    pub(crate) fn set_theme_names(&mut self, names: Vec<String>) {
        self.theme_names = names;
    }

    pub(crate) const fn panel_settings(&self) -> &PanelSettings {
        &self.panels
    }

    pub(crate) const fn set_panel_settings(&mut self, settings: PanelSettings) {
        self.panels = settings;
    }

    pub(crate) const fn scan_limit(&self) -> usize {
        self.scan_limit
    }

    pub(crate) const fn set_scan_limit(&mut self, bytes: usize) {
        self.scan_limit = bytes;
    }
}
