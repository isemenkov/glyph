use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use crate::config::{
    BREADCRUMB_NAMES, Config, LEVEL_NAMES, LINE_NUMBER_NAMES, PANEL_DOCK_NAMES, TAB_BAR_NAMES,
    THRESHOLD_NAMES, UserConfig,
};
use crate::experimental::EXPERIMENTS;

/// What a setting's value is written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingValues {
    /// `true` or `false`.
    Switch,
    Number,
    /// One of these words.
    Words(&'static [&'static str]),
    Text,
    /// `#rrggbb` or `#rrggbbaa`.
    Color,
    /// The name of a theme.
    Theme,
    /// Strings in brackets, as `["sh", "-c"]`.
    List,
}

impl SettingValues {
    /// Whether the file holds it as a string, which `:set` takes without
    /// its quotes.
    const fn quoted(self) -> bool {
        match self {
            Self::Switch | Self::Number | Self::List => false,
            Self::Words(_) | Self::Text | Self::Color | Self::Theme => true,
        }
    }
}

/// One key of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    /// Its dotted path, as `panels.left-size`.
    pub key: String,
    /// One line on what it sets.
    pub about: &'static str,
    pub values: SettingValues,
}

use SettingValues::{Color, List, Number, Switch, Text, Theme, Words};

const KEYS: &[(&str, SettingValues, &str)] = &[
    (
        "log-level",
        Words(&LEVEL_NAMES),
        "The least severe lines the log keeps",
    ),
    ("font-family", Text, "The font of the text"),
    ("font-size", Number, "Logical pixels, 6 to 72"),
    (
        "line-height",
        Number,
        "The height of a line as a factor of the font size, 1.0 to 2.0",
    ),
    (
        "tab-width",
        Number,
        "Columns between the stops tabs go to, 1 to 16",
    ),
    ("ligatures", Switch, "Draw the font's ligatures"),
    (
        "primary-selection",
        Switch,
        "Selecting text lets other apps paste it with a middle click",
    ),
    (
        "auto-pairs",
        Switch,
        "Typing an opening bracket or quote types its closer",
    ),
    ("soft-wrap", Switch, "Show long lines on several rows"),
    ("code-blocks", Switch, "Tint code blocks by their depth"),
    (
        "color-preview",
        Switch,
        "Show a swatch before colors written in a file",
    ),
    (
        "agent-status",
        Switch,
        "Show how Claude stands and its limits in a box over a conversation",
    ),
    (
        "agent-tasks-box",
        Switch,
        "Show what Claude runs in the background in a box over a conversation",
    ),
    ("mouse", Switch, "Pointer buttons and the wheel work"),
    (
        "scroll-lines",
        Number,
        "Lines one wheel notch scrolls, 1 to 100",
    ),
    (
        "jump-labels",
        Text,
        "The characters label jumps use, the preferred first",
    ),
    (
        "search-labels",
        Switch,
        "Label the visible matches while a search is typed",
    ),
    (
        "auto-completion",
        Switch,
        "Typing opens the completion menu by itself",
    ),
    (
        "completion-trigger-len",
        Number,
        "Word characters that open the completion menu, 1 to 10",
    ),
    (
        "completion-delay",
        Number,
        "Milliseconds without a key before completion asks, 0 to 2000",
    ),
    (
        "word-completion",
        Switch,
        "Complete words of the open documents",
    ),
    ("path-completion", Switch, "Complete file paths"),
    (
        "syntax-completion",
        Switch,
        "Color the completion menu's items as code",
    ),
    (
        "restore-session",
        Switch,
        "Keep the project's layout at quit and bring it back at start",
    ),
    (
        "undo-history",
        Switch,
        "Keep undo histories, so undo reaches edits of earlier runs",
    ),
    (
        "dashboard-on-last-close",
        Switch,
        "Closing the last document shows the dashboard",
    ),
    ("auto-format", Switch, "Saving formats the document first"),
    (
        "shell",
        List,
        "The program shell commands run with, before the command",
    ),
    (
        "line-numbers",
        Words(&LINE_NUMBER_NAMES),
        "What the gutter numbers lines with",
    ),
    ("tab-bar", Words(&TAB_BAR_NAMES), "When the tab bar shows"),
    (
        "breadcrumbs",
        Words(&BREADCRUMB_NAMES),
        "What the row over each pane shows",
    ),
    (
        "picker-preview",
        Switch,
        "Pickers show the selected row's preview",
    ),
    ("picker-hints", Switch, "Pickers list their keys"),
    ("icons", Switch, "Draw marks as icons rather than text"),
    ("theme", Theme, "The colors of the UI and the code"),
    (
        "panels.left-size",
        Number,
        "The left dock's columns, 12 to 200",
    ),
    (
        "panels.right-size",
        Number,
        "The right dock's columns, 12 to 200",
    ),
    (
        "panels.bottom-size",
        Number,
        "The bottom dock's rows, 3 to 100",
    ),
    (
        "panels.problems",
        Words(&PANEL_DOCK_NAMES),
        "The dock of the Problems panel",
    ),
    (
        "panels.locations",
        Words(&PANEL_DOCK_NAMES),
        "The dock of the Locations panel",
    ),
    (
        "panels.preview-panel-selection",
        Switch,
        "Moving in a panel shows the selected place",
    ),
    (
        "diagnostics.cursor-line",
        Words(&THRESHOLD_NAMES),
        "The lowest severity shown under the cursor's line",
    ),
    (
        "diagnostics.other-lines",
        Words(&THRESHOLD_NAMES),
        "The lowest severity shown under other lines",
    ),
    (
        "diagnostics.end-of-line",
        Words(&THRESHOLD_NAMES),
        "The lowest severity shown after a line's text",
    ),
    (
        "lsp.semantic-tokens",
        Switch,
        "Language servers color the text over the grammar",
    ),
    (
        "lsp.inlay-hints",
        Switch,
        "Language servers' type and parameter hints show inside lines",
    ),
    (
        "lsp.code-lens",
        Switch,
        "Language servers' code lenses show above their lines",
    ),
];

const COLORS: &[(&str, &str)] = &[
    ("background", "The editor's background"),
    ("foreground", "Text"),
    ("current-line", "The line of the primary cursor"),
    ("selection", "Selected text"),
    ("search-hit", "Matches of the last search"),
    ("cursor", "The primary cursor"),
    ("secondary-cursor", "The other cursors"),
    ("status-background", "The status bar"),
    ("status-foreground", "The status bar's text"),
    (
        "status-inactive-foreground",
        "The status line's text of a view without focus",
    ),
    ("separator", "The line between views"),
    ("border", "The line around pickers, docks and popups"),
    ("error", "Errors"),
    ("warning", "Warnings"),
    ("info", "Information diagnostics"),
    ("hint", "Hint diagnostics"),
    ("picker-background", "The picker's box"),
    ("picker-group", "Group headers in the git status"),
    ("picker-match", "Characters the picker's query matched"),
    ("tree-guide", "The lines of a picker's tree"),
    ("gutter-background", "The gutter"),
    ("line-number", "Line numbers"),
    ("line-number-current", "The line number of the cursor"),
    ("mark", "Mark letters in the gutter"),
    ("scrollbar", "The scrollbar of a view without focus"),
    ("scrollbar-focused", "The scrollbar of the focused view"),
    ("scrollbar-hit", "Search matches on the scrollbar"),
    ("popup-background", "The box of popups"),
    ("markup-heading", "Headings in documentation"),
    ("markup-code", "Code in documentation"),
    ("markup-link", "Links in documentation"),
    ("signature-active", "The parameter being typed"),
    ("explorer-dir", "Directories in the file explorer"),
    ("explorer-error", "Names the file explorer cannot use"),
    ("panel-background", "The rows of a panel"),
    ("git-lane-1", "The git log's 1st branch color"),
    ("git-lane-2", "The git log's 2nd branch color"),
    ("git-lane-3", "The git log's 3rd branch color"),
    ("git-lane-4", "The git log's 4th branch color"),
    ("git-lane-5", "The git log's 5th branch color"),
    ("git-lane-6", "The git log's 6th branch color"),
    ("git-lane-7", "The git log's 7th branch color"),
    ("git-lane-8", "The git log's 8th branch color"),
    ("git-head", "The badge of the current branch"),
    ("git-branch", "Badges of local branches"),
    ("git-remote", "Badges of remote branches"),
    ("git-tag", "Badges of tags"),
    ("diff-added", "Signs of added lines"),
    ("diff-changed", "Signs of changed lines"),
    ("diff-deleted", "Signs of deleted lines"),
    ("diff-added-background", "Added lines shown inline"),
    ("diff-added-word", "Changed words on added lines"),
    ("diff-deleted-background", "Deleted lines shown inline"),
    ("diff-deleted-word", "Changed words on deleted lines"),
    ("conflict", "Marks of merge conflicts"),
    ("conflict-ours-background", "A conflict's lines of ours"),
    ("conflict-theirs-background", "A conflict's lines of theirs"),
    ("conflict-base-background", "A conflict's lines of the base"),
    ("code-block-1", "Code blocks at the 1st depth"),
    ("code-block-2", "Code blocks at the 2nd depth"),
    ("code-block-3", "Code blocks at the 3rd depth"),
    ("code-block-4", "Code blocks at the 4th depth"),
    ("code-block-scope", "The rule beside the cursor's block"),
    ("agent-prompt", "The bar beside your prompts to Claude"),
    (
        "agent-prompt-background",
        "The lines of your prompts to Claude",
    ),
    ("agent-call-background", "The boxes around what Claude does"),
    (
        "agent-question-background",
        "The lines of a question of Claude that waits",
    ),
    ("agent-command-background", "The commands Claude ran"),
    ("agent-done", "Calls of Claude that are done"),
    (
        "agent-muted",
        "Outputs, notes and side details in a conversation with Claude",
    ),
    (
        "agent-status-background",
        "The box with the status over a conversation with Claude",
    ),
    ("jump-label", "The text of jump labels"),
    ("jump-label-background", "The cell under a jump label"),
    (
        "jump-label-preview",
        "Jump labels before the second character",
    ),
    ("jump-target", "The pairs a label jump marks"),
    ("snippet-tabstop", "The line under a snippet's tabstops"),
    ("inlay-foreground", "Hints inside lines"),
    ("inlay-background", "The box under hints inside lines"),
    ("file-icon", "Icons of other files"),
    ("file-icon-rust", "Icons of Rust files"),
    ("file-icon-config", "Icons of config files"),
    ("file-icon-json", "Icons of JSON files"),
    ("file-icon-markdown", "Icons of Markdown files"),
    ("file-icon-shell", "Icons of shell scripts"),
    ("file-icon-python", "Icons of Python files"),
    ("file-icon-javascript", "Icons of JavaScript files"),
    ("file-icon-typescript", "Icons of TypeScript files"),
    ("file-icon-vue", "Icons of Vue files"),
    ("file-icon-html", "Icons of HTML files"),
    ("file-icon-css", "Icons of CSS and Sass files"),
    ("file-icon-c", "Icons of C and C++ files"),
    ("file-icon-go", "Icons of Go files"),
    ("file-icon-lua", "Icons of Lua files"),
    ("file-icon-php", "Icons of PHP files"),
    ("file-icon-git", "Icons of git's files"),
    ("file-icon-docker", "Icons of Docker files"),
    ("file-icon-make", "Icons of Makefiles"),
    ("file-icon-image", "Icons of images"),
    ("file-icon-archive", "Icons of archives"),
    ("file-icon-lock", "Icons of lock files"),
    ("file-icon-license", "Icons of license files"),
];

static SETTINGS: LazyLock<Vec<Setting>> = LazyLock::new(|| {
    let keys = KEYS.iter().map(|&(key, values, about)| Setting {
        key: key.to_owned(),
        about,
        values,
    });
    let colors = COLORS.iter().map(|&(name, about)| Setting {
        key: format!("colors.{name}"),
        about,
        values: Color,
    });
    let experiments = EXPERIMENTS.iter().map(|experiment| Setting {
        key: format!("experimental.{}", experiment.name),
        about: experiment.about,
        values: Switch,
    });
    let mut settings: Vec<Setting> = keys.chain(colors).chain(experiments).collect();
    settings.sort_unstable_by(|a, b| a.key.cmp(&b.key));
    settings
});

/// Every key `config.toml` takes, sorted.
#[must_use]
pub fn settings() -> &'static [Setting] {
    &SETTINGS
}

/// The setting at the dotted path `key`.
#[must_use]
pub fn setting(key: &str) -> Option<&'static Setting> {
    settings().iter().find(|setting| setting.key == key)
}

impl Config {
    /// The value of the setting at the dotted path `key`, as `:set` takes
    /// it.
    #[must_use]
    pub fn value(&self, key: &str) -> Option<String> {
        let whole = toml::Value::try_from(self).ok()?;
        let value = key
            .split('.')
            .try_fold(&whole, |value, part| value.get(part))?;
        match value {
            toml::Value::String(text) => Some(text.clone()),
            toml::Value::Integer(number) => Some(number.to_string()),
            toml::Value::Float(number) => Some(number.to_string()),
            toml::Value::Boolean(on) => Some(on.to_string()),
            toml::Value::Array(items) => {
                let items: toml_edit::Array =
                    items.iter().filter_map(toml::Value::as_str).collect();
                Some(items.to_string())
            }
            toml::Value::Datetime(_) | toml::Value::Table(_) => None,
        }
    }
}

/// Settings given while running, over what `config.toml` says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Overrides {
    /// Each key's value as TOML.
    values: BTreeMap<&'static str, String>,
    user: UserConfig,
}

impl Overrides {
    /// Gives the setting at `key` the value `typed`, read by the rules of
    /// `config.toml`; a string may leave out its quotes.
    ///
    /// # Errors
    ///
    /// What the file's error would say, and nothing changes.
    pub fn set(&mut self, key: &str, typed: &str) -> Result<(), String> {
        let setting = setting(key).ok_or_else(|| format!("no setting named {key}"))?;
        let mut value = typed.to_owned();
        if setting.values.quoted() && !is_string(typed) {
            value = toml_edit::Value::from(typed).to_string();
        }
        parse(&line(&setting.key, &value))?;
        let mut values = self.values.clone();
        values.insert(&setting.key, value);
        self.replace(values)
    }

    /// Drops what `key` was given; false when it was given nothing.
    pub fn unset(&mut self, key: &str) -> bool {
        let mut values = self.values.clone();
        values.remove(key).is_some() && self.replace(values).is_ok()
    }

    /// The values given, to apply over the file's.
    #[must_use]
    pub const fn user(&self) -> &UserConfig {
        &self.user
    }

    fn replace(&mut self, values: BTreeMap<&'static str, String>) -> Result<(), String> {
        let source: String = values.iter().map(|(key, value)| line(key, value)).collect();
        self.user = parse(&source)?;
        self.values = values;
        Ok(())
    }
}

fn line(key: &str, value: &str) -> String {
    format!("{key} = {value}\n")
}

/// Whether `typed` is a string with its quotes.
fn is_string(typed: &str) -> bool {
    typed
        .parse::<toml_edit::Value>()
        .is_ok_and(|value| value.is_str())
}

fn parse(source: &str) -> Result<UserConfig, String> {
    UserConfig::parse(source, Path::new(""))
        .map(|(user, _)| user)
        .map_err(|error| error.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaves(value: &toml::Value, path: &str, out: &mut Vec<String>) {
        let Some(table) = value.as_table() else {
            out.push(path.to_owned());
            return;
        };
        for (key, value) in table {
            let path = if path.is_empty() {
                key.clone()
            } else {
                format!("{path}.{key}")
            };
            leaves(value, &path, out);
        }
    }

    fn set(key: &str, typed: &str) -> Result<Config, String> {
        let mut overrides = Overrides::default();
        overrides.set(key, typed)?;
        Ok(overrides.user().apply(&Config::defaults()))
    }

    fn shown(key: &str, typed: &str) -> Result<String, String> {
        set(key, typed).map(|config| {
            config
                .value(key)
                .unwrap_or_else(|| panic!("{key} has no value"))
        })
    }

    #[test]
    fn every_key_of_the_config_is_listed() {
        let whole = toml::Value::try_from(Config::defaults()).unwrap_or_else(|e| panic!("{e}"));
        let mut keys = Vec::new();
        leaves(&whole, "", &mut keys);
        keys.sort_unstable();
        let listed: Vec<&str> = settings().iter().map(|s| s.key.as_str()).collect();
        assert_eq!(listed, keys);
        assert!(settings().iter().all(|setting| !setting.about.is_empty()));
    }

    #[test]
    fn every_default_can_be_set_as_it_is_shown() {
        let defaults = Config::defaults();
        for setting in settings() {
            let value = defaults
                .value(&setting.key)
                .unwrap_or_else(|| panic!("{}", setting.key));
            assert_eq!(
                set(&setting.key, &value).as_ref(),
                Ok(&defaults),
                "{} {value}",
                setting.key
            );
        }
    }

    #[test]
    fn every_word_listed_is_a_value() {
        for setting in settings() {
            let words: &[&str] = match setting.values {
                Words(words) => words,
                Switch => &["false", "true"],
                Number | Text | Color | Theme | List => &[],
            };
            for &word in words {
                assert_eq!(
                    shown(&setting.key, word).as_deref(),
                    Ok(word),
                    "{}",
                    setting.key
                );
            }
        }
    }

    #[test]
    fn values_are_shown_as_typed() {
        for (key, typed, value) in [
            ("tab-width", "2", "2"),
            ("font-size", "14", "14"),
            ("line-height", "1.45", "1.45"),
            ("font-family", "Fira Code", "Fira Code"),
            ("font-family", "\"Fira Code\"", "Fira Code"),
            ("font-family", "3270", "3270"),
            ("jump-labels", "\"abc", "\"abc"),
            ("colors.cursor", "#ff0000", "#ff0000"),
            ("colors.cursor", "#FF000080", "#ff000080"),
            ("panels.bottom-size", "20", "20"),
            ("shell", "[\"bash\", \"-c\"]", "[\"bash\", \"-c\"]"),
        ] {
            assert_eq!(shown(key, typed).as_deref(), Ok(value), "{key} {typed}");
        }
    }

    #[test]
    fn a_bad_value_errors_as_the_file_does_and_changes_nothing() {
        let mut overrides = Overrides::default();
        assert_eq!(overrides.set("tab-width", "2"), Ok(()));
        let before = overrides.clone();
        for (key, typed) in [
            ("tab-width", "0"),
            ("tab-width", "x"),
            ("tab-width", "\"4\""),
            ("soft-wrap", "1"),
            ("panels.left-size", "1"),
            ("colors.cursor", "\"red\""),
            ("shell", "bash"),
            ("shell", "[]"),
            ("shell", "[\"\"]"),
        ] {
            let error = UserConfig::parse(&format!("{key} = {typed}\n"), Path::new("c"))
                .err()
                .unwrap_or_else(|| panic!("{key} {typed}"));
            assert_eq!(overrides.set(key, typed), Err(error.message), "{key}");
        }
        assert_eq!(
            overrides.set("tab-width", "0"),
            Err("tab-width: must be between 1 and 16, got 0".to_owned())
        );
        assert_eq!(
            overrides.set("tab-bar", "some"),
            Err(
                "tab-bar: \"some\" is not a tab bar mode, use multiple, always or never".to_owned()
            )
        );
        assert_eq!(
            overrides.set("panels", "1"),
            Err("no setting named panels".to_owned())
        );
        assert_eq!(overrides, before);
    }

    #[test]
    fn unsetting_drops_one_key() {
        let mut overrides = Overrides::default();
        assert!(!overrides.unset("tab-width"));
        for (key, value) in [
            ("tab-width", "2"),
            ("colors.cursor", "#010203"),
            ("colors.mark", "#040506"),
            ("experimental.snippets", "true"),
        ] {
            assert_eq!(overrides.set(key, value), Ok(()));
        }
        assert!(overrides.unset("colors.cursor"));
        let config = overrides.user().apply(&Config::defaults());
        assert_eq!(config.tab_width, 2);
        assert_eq!(config.colors.cursor, Config::defaults().colors.cursor);
        assert_eq!(config.colors.mark, crate::Color::rgb(4, 5, 6));
        assert!(config.experimental.is_on("snippets"));
        for key in ["tab-width", "colors.mark", "experimental.snippets"] {
            assert!(overrides.unset(key), "{key}");
        }
        assert_eq!(overrides, Overrides::default());
    }
}
