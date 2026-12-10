use super::ProjectOpen;
use crate::projects::ProjectAt;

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
    /// The answer to the recovery offer: restore the documents, or
    /// discard them.
    Recover { restore: bool },
}
