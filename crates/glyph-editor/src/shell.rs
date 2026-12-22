//! Shell commands over the selections: the prompt, the runs asked for
//! and what they print put into the text, in one transaction once every
//! run ended.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use glyph_config::{Key, KeyCode, Modifiers};
use glyph_core::grapheme::snap_to_grapheme_next;
use glyph_core::{ChangeSet, Direction, Edit, Range, Rope, Selection, Transaction};

use crate::command::{Command, Context, Scope};
use crate::commands::{convert_line_endings, fit, snap_out};
use crate::document::{DocumentId, fits_whole_file};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::input::KeyPress;
use crate::mode::Mode;
use crate::prompt::{Prompt, PromptKind};
use crate::request::{Request, ShellRequest};
use crate::view::ViewId;
use crate::window::WindowId;

pub(crate) const BUILTIN: [Command; 4] = [
    Command {
        name: "shell_pipe",
        doc: "Replace each selection with what a shell command prints given it as input.",
        run: |ctx| open(ctx, ShellAction::Pipe),
        scope: Scope::Text,
    },
    Command {
        name: "shell_pipe_to",
        doc: "Run a shell command with each selection as input, the text kept.",
        run: |ctx| open(ctx, ShellAction::PipeTo),
        scope: Scope::Text,
    },
    Command {
        name: "shell_insert_output",
        doc: "Insert what a shell command prints before each selection.",
        run: |ctx| open(ctx, ShellAction::Insert),
        scope: Scope::Text,
    },
    Command {
        name: "shell_append_output",
        doc: "Insert what a shell command prints after each selection.",
        run: |ctx| open(ctx, ShellAction::Append),
        scope: Scope::Text,
    },
];

/// What a shell command does with the selections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellAction {
    /// `|`: each range is the input and becomes the output.
    Pipe,
    /// `A-|`: each range is the input, the output is dropped.
    PipeTo,
    /// `!`: the output goes before each range.
    Insert,
    /// `A-!`: the output goes after each range.
    Append,
}

impl ShellAction {
    const fn label(self) -> &'static str {
        match self {
            Self::Pipe => "pipe: ",
            Self::PipeTo => "pipe-to: ",
            Self::Insert => "insert-output: ",
            Self::Append => "append-output: ",
        }
    }

    const fn reads_ranges(self) -> bool {
        matches!(self, Self::Pipe | Self::PipeTo)
    }
}

/// What the runs of a shell command printed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShellOutput {
    /// One per input, in their order.
    pub texts: Vec<String>,
    /// Whether some of it was not UTF-8 and had bytes replaced.
    pub lossy: bool,
}

/// A command running, with what it was given.
#[derive(Debug, Clone)]
struct Run {
    action: ShellAction,
    window: WindowId,
    view: ViewId,
    document: DocumentId,
    version: u64,
    selection: Selection,
}

#[derive(Debug, Default)]
pub(crate) struct ShellState {
    seq: u64,
    running: BTreeMap<u64, Run>,
}

fn open(ctx: &mut Context<'_>, action: ShellAction) -> Result<(), EditorError> {
    if action != ShellAction::PipeTo {
        ctx.check_writable()?;
    }
    ctx.editor_mut()
        .open_prompt(Prompt::new(PromptKind::Shell(action), action.label()));
    Ok(())
}

impl Editor {
    /// Asks for `line` run over the focused view's ranges; nothing for a
    /// blank one.
    pub(crate) fn run_shell(&mut self, action: ShellAction, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        let view = self.focused_view();
        let doc = self.focused_document();
        let run = Run {
            action,
            window: self.window.id,
            view: self.window.focused,
            document: view.document(),
            version: doc.version(),
            selection: view.selection().clone(),
        };
        let inputs = run
            .selection
            .iter()
            .map(|range| {
                action
                    .reads_ranges()
                    .then(|| Rope::from(doc.text().slice(range.from()..range.to())))
            })
            .collect();
        let dir = self.shell_dir();
        if let Some(remote) = self.project.remote() {
            let message = format!(
                "running on this machine in {}, not on {}",
                self.root_label(&dir),
                remote.host
            );
            self.set_message(message);
        }
        self.shell.seq += 1;
        let job = self.shell.seq;
        self.shell.running.insert(job, run);
        self.requests.push(Request::Shell(ShellRequest::Run {
            job,
            line: line.to_owned(),
            dir,
            inputs,
            output: action != ShellAction::PipeTo,
        }));
    }

    /// The project root; the home directory in a remote Glyph, whose
    /// root is on the host.
    fn shell_dir(&self) -> PathBuf {
        if self.project.remote().is_some() {
            return self
                .project
                .home()
                .map_or_else(|| PathBuf::from("/"), PathBuf::from);
        }
        let root = self.project.root();
        if root.as_os_str().is_empty() {
            self.project.working_dir().to_path_buf()
        } else {
            root.to_path_buf()
        }
    }

    /// `C-c` or `esc` while shell commands run stops them; true when the
    /// key is used up. In insert mode `esc` also leaves it.
    pub(crate) fn stop_shell_key(&mut self, press: &KeyPress) -> bool {
        if self.shell.running.is_empty() {
            return false;
        }
        let is = |wanted: Key| {
            std::iter::once(press.key)
                .chain(press.fallback)
                .any(|key| key == wanted)
        };
        let esc = is(Key::new(KeyCode::Esc, Modifiers::NONE));
        if !esc && !is(Key::new(KeyCode::Char('c'), Modifiers::CTRL)) {
            return false;
        }
        self.stop_shells();
        self.set_message("stopped");
        !(esc && self.window.mode == Mode::Insert)
    }

    /// Stops every running shell command; what they printed is dropped.
    pub(crate) fn stop_shells(&mut self) {
        let jobs: Vec<u64> = std::mem::take(&mut self.shell.running)
            .into_keys()
            .collect();
        if !jobs.is_empty() {
            self.requests
                .push(Request::Shell(ShellRequest::Stop { jobs }));
        }
    }

    /// The answer to `ShellRequest::Run`: the output of every run, or why
    /// one failed, which changes nothing. A stopped job's is dropped.
    pub fn shell_result(&mut self, job: u64, result: Result<ShellOutput, String>, now: Instant) {
        let Some(run) = self.shell.running.remove(&job) else {
            return;
        };
        let window = if self.windows().contains(&run.window) {
            run.window
        } else {
            self.window.id
        };
        self.in_window(window, |editor| editor.shell_ended(&run, result, now));
    }

    fn shell_ended(&mut self, run: &Run, result: Result<ShellOutput, String>, now: Instant) {
        let output = match result {
            Ok(output) => output,
            Err(message) => {
                self.set_message(message);
                return;
            }
        };
        if run.action == ShellAction::PipeTo {
            return;
        }
        if !self.is_current(run.document, run.version) {
            self.set_message("output not used: the document changed while the command ran");
            return;
        }
        if run.action != ShellAction::Pipe && output.texts.iter().all(String::is_empty) {
            self.set_message("the command printed nothing");
            return;
        }
        match self.apply_output(run, &output.texts, now) {
            Ok(()) if output.lossy => {
                self.set_message("the output was not UTF-8, its bad bytes were replaced");
            }
            Ok(()) => {}
            Err(err) => self.set_message(err.to_string()),
        }
    }

    /// Puts each output at its range as one undo step. The view that
    /// asked selects the outputs, unless its selection moved meanwhile.
    fn apply_output(
        &mut self,
        run: &Run,
        outputs: &[String],
        now: Instant,
    ) -> Result<(), EditorError> {
        let doc = self.document(run.document)?;
        let text = doc.text().slice(..);
        let ending = doc.line_ending();
        let mut total: usize = 0;
        let mut shift: isize = 0;
        let mut edits = Vec::new();
        let mut ranges = Vec::with_capacity(run.selection.len());
        for (&range, output) in run.selection.iter().zip(outputs) {
            let (from, to) = (range.from(), range.to());
            let keeps_break =
                run.action.reads_ranges() && to > from && matches!(text.char(to - 1), '\n' | '\r');
            let output = if keeps_break {
                output
            } else {
                without_break(output)
            };
            let output = convert_line_endings(output, ending);
            total = total.saturating_add(output.len());
            if !fits_whole_file(total) {
                return Err(EditorError::OutputTooLarge);
            }
            let (start, end) = match run.action {
                ShellAction::Pipe | ShellAction::PipeTo => (from, to),
                ShellAction::Insert => (from, from),
                ShellAction::Append => (to, to),
            };
            let chars = output.chars().count();
            let (new_from, new_to) = if run.action != ShellAction::Pipe && chars == 0 {
                (from, to)
            } else {
                (start, start + chars)
            };
            let (new_from, new_to) = (
                new_from.saturating_add_signed(shift),
                new_to.saturating_add_signed(shift),
            );
            ranges.push(match range.direction() {
                Direction::Forward => Range::new(new_from, new_to),
                Direction::Backward => Range::new(new_to, new_from),
            });
            shift += chars.cast_signed() - (end - start).cast_signed();
            if text.slice(start..end) != output.as_str() {
                edits.push(Edit::replace(start, end, output));
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
        let len = text.len_chars();
        let changes = ChangeSet::from_edits(len, edits)?;
        let asked_here = self
            .views
            .get(&run.view)
            .is_some_and(|view| view.document == run.document && view.selection == run.selection);
        if !asked_here {
            return self.apply_to_document(run.document, &changes, now);
        }
        let after = Selection::new(ranges, run.selection.primary_index())
            .map_err(|_| EditorError::SelectionOutOfBounds { len })?;
        let tx = Transaction::new(changes).with_selection(after);
        self.writable(run.document)?.history.seal();
        self.apply(run.view, &tx, now)?;
        self.writable(run.document)?.history.seal();
        self.close_popups();
        let mode = self.window.mode;
        let text = self.document(run.document)?.text().slice(..);
        let settled = self.view(run.view)?.selection().transform(|range| {
            if mode == Mode::Insert {
                Range::point(snap_to_grapheme_next(text, range.to()))
            } else {
                fit(text, snap_out(text, range, mode), mode)
            }
        });
        self.set_selection(run.view, settled)
    }
}

/// `output` without one line break at its end.
fn without_break(output: &str) -> &str {
    output
        .strip_suffix("\r\n")
        .or_else(|| output.strip_suffix('\n'))
        .unwrap_or(output)
}
