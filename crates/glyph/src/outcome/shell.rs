use glyph_editor::ShellOutput;

/// How the runs of a shell command ended.
#[derive(Debug)]
pub(crate) struct ShellOutcome {
    pub(crate) job: u64,
    /// `Err` is the message to show.
    pub(crate) result: Result<ShellOutput, String>,
}
