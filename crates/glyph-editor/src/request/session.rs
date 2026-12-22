use super::ProjectOpen;
use crate::projects::ProjectAt;

/// What `:set` does with a setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingChange {
    Show,
    /// Use this value, as typed, over the file's.
    Set(String),
    /// Go back to the file's value.
    Reset,
}

/// The project and the state kept between runs: recovery, config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionRequest {
    /// Go to the recent project `project`, `how` it was picked.
    OpenProject {
        project: ProjectAt,
        how: ProjectOpen,
    },
    /// Look for documents crashed sessions left and offer them.
    ScanRecovery,
    /// Read the config files again and apply what changed.
    ReloadConfig,
    /// Show or change the setting at the dotted path `key` for this run.
    Setting { key: String, change: SettingChange },
    /// The answer to the recovery offer: restore the documents, or
    /// discard them.
    Recover { restore: bool },
}
