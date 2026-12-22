use std::path::PathBuf;

use glyph_core::Rope;

/// Shell commands run over the selections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellRequest {
    /// Run `line` in the shell once per input, in `dir`, on this machine;
    /// the answer goes to `Editor::shell_result` with `job`.
    Run {
        job: u64,
        line: String,
        /// The working directory when empty.
        dir: PathBuf,
        /// What each run reads, `None` for nothing.
        inputs: Vec<Option<Rope>>,
        /// Whether what the runs print is wanted.
        output: bool,
    },
    /// Kill what these jobs run; they answer nothing the editor takes.
    Stop { jobs: Vec<u64> },
}
