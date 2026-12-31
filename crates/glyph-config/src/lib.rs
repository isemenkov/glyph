mod accounts;
mod color;
mod config;
mod error;
mod experimental;
pub mod key;
pub mod keymap;
mod languages;
mod settings;
pub mod snippets;
mod theme;

pub use accounts::{AGENT_ACCOUNTS, AgentAccount, UserAgentAccounts};
pub use color::Color;
pub use config::{
    BOTTOM_DOCK_MAX, BOTTOM_DOCK_MIN, BottomDockSize, Breadcrumbs, COMPLETION_DELAY_MAX, Colors,
    CompletionDelay, Config, Diagnostics, FONT_SIZE_MAX, FONT_SIZE_MIN, FontSize,
    JUMP_LABELS_DEFAULT, JumpLabels, LINE_HEIGHT_DEFAULT, LINE_HEIGHT_MAX, LINE_HEIGHT_MIN,
    LineHeight, LineNumbers, LogLevel, LspSettings, PanelDock, Panels, SCROLL_LINES_MAX,
    SCROLL_LINES_MIN, SIDE_DOCK_MAX, SIDE_DOCK_MIN, ScrollLines, Shell, SideDockSize,
    TAB_WIDTH_MAX, TAB_WIDTH_MIN, TRIGGER_LEN_MAX, TRIGGER_LEN_MIN, TabBar, TabWidth, Threshold,
    TriggerLen, UserColors, UserConfig, UserDiagnostics, UserLspSettings, UserPanels,
};
pub use error::{ConfigError, Location};
pub use experimental::{
    EXPERIMENTAL_PREFIX, EXPERIMENTS, Experiment, Experiments, Synced, UserExperiments, sync,
};
pub use key::{Key, KeyCode, KeyError, KeySequence, Modifiers};
pub use keymap::{Binding, KeymapFile, ModeBindings};
pub use languages::{
    ColorFormat, DEFAULT_COLOR_FORMATS, DEFAULT_PAIRS, Formatter, Language, LanguageServer,
    Languages, PATH_PLACEHOLDER, PackageVersion, Pairs, SERVER_FEATURES, ServerFeature,
};
pub use settings::{Overrides, Setting, SettingValues, setting, settings};
pub use snippets::Snippet;
pub use theme::{DEFAULT_THEME, SyntaxStyle, Theme, ThemeFile};
