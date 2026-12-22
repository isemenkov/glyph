//! Stashing the work tree's changes, and the picker that applies, pops
//! and drops stashes.

use std::path::PathBuf;

use glyph_git::{ObjectId, Stash, StashStep, SyncCommand};

use crate::command::{Command, Context, Scope};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::git::blame::age;
use crate::git::branch::UNSAVED;
use crate::git::status::StatusAt;
use crate::picker::{ActionId, Cell, CellStyle, Item, Items, PickerId, PickerKind, Target};
use crate::prompt::{Prompt, PromptKind};
use crate::request::{GitRequest, Request};
use crate::window::WindowId;

pub(crate) const BUILTIN: [Command; 2] = [
    Command {
        name: "git_stash",
        doc: "Stash the changes of the work tree and the index, asking for a message.",
        run: git_stash,
        scope: Scope::Global,
    },
    Command {
        name: "git_stash_list",
        doc: "Pick a stash of the repository to apply, pop or drop.",
        run: git_stash_list,
        scope: Scope::Global,
    },
];

const NO_STASHES: &str = "no stashes";

/// How a stash job went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StashOutcome {
    /// The stashes of the repository at `root`, newest first.
    List {
        root: PathBuf,
        stashes: Vec<Stash>,
    },
    Stashed,
    /// There was no change to stash.
    NoChanges,
    Applied,
    Popped,
    /// The stash of this commit was dropped.
    Dropped(ObjectId),
    /// An apply or pop left this many conflicted files; the stash is
    /// kept.
    Conflicts(usize),
    /// Files conflicted before are left, so nothing ran.
    Unmerged,
    /// The stash chosen is no longer in the list.
    Gone,
    NotRepo,
    /// A modified document lies in the repository.
    Unsaved,
    /// The repository runs a sync.
    Busy(SyncCommand),
    /// `git stash` failed: the first line it wrote.
    StashFailed(String),
    /// Reading the repository failed.
    Failed(String),
}

impl StashOutcome {
    /// Whether git ran and may have changed the index and the files.
    #[must_use]
    pub const fn ran(&self) -> bool {
        matches!(
            self,
            Self::Stashed
                | Self::Applied
                | Self::Popped
                | Self::Dropped(_)
                | Self::Conflicts(_)
                | Self::StashFailed(_)
        )
    }
}

/// A list read asked for.
#[derive(Debug, Clone, Copy)]
struct Asked {
    seq: u64,
    window: WindowId,
    /// The stash picker it fills when that was resumed.
    picker: Option<PickerId>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct StashState {
    seq: u64,
    asked: Option<Asked>,
}

impl StashState {
    /// Emptied for another project; the sequence goes on, so a late
    /// answer for this one matches nothing.
    pub(crate) fn leave(&mut self) {
        self.asked = None;
    }
}

const fn prompt_label(untracked: bool) -> &'static str {
    if untracked {
        "stash with untracked files (A-u): "
    } else {
        "stash without untracked files (A-u): "
    }
}

fn stash_item(stash: Stash, now: i64) -> Item {
    Item::new(
        [
            Cell::styled(stash.index.to_string(), CellStyle::Dim),
            Cell::matched(stash.branch.clone().unwrap_or_default()),
            Cell::matched(stash.message.as_str()),
            Cell::styled(age(now, stash.time), CellStyle::Dim),
        ],
        Target::Stash(Box::new(stash)),
    )
}

impl Editor {
    /// `git_stash`: asks for the message; refused at once while a
    /// modified document lies in the focused document's repository.
    fn ask_stash_message(&mut self) {
        let unsaved = self.focused_document().git_repo().is_some_and(|repo| {
            self.modified_paths()
                .iter()
                .any(|path| path.starts_with(&repo.root))
        });
        if unsaved {
            self.set_message(UNSAVED);
            return;
        }
        let kind = PromptKind::Stash { untracked: true };
        self.open_prompt(Prompt::new(kind, prompt_label(true)));
    }

    /// `A-u` in the stash prompt: whether untracked files go in too.
    pub(crate) fn toggle_stash_untracked(&mut self) {
        if let Some(prompt) = &mut self.window.prompt
            && let PromptKind::Stash { untracked } = *prompt.kind()
        {
            let untracked = !untracked;
            prompt.turn_into(PromptKind::Stash { untracked }, prompt_label(untracked));
        }
    }

    /// The stash's message entered, empty for git's own.
    pub(crate) fn accept_stash_message(&mut self, line: &str, untracked: bool) {
        let at = self.status_at();
        let modified = self.modified_paths();
        self.requests.push(Request::Git(GitRequest::Stash {
            at,
            message: line.trim().to_owned(),
            untracked,
            modified,
        }));
    }

    fn ask_stashes(&mut self, at: StatusAt, picker: Option<PickerId>) {
        self.git.stash.seq += 1;
        let seq = self.git.stash.seq;
        self.git.stash.asked = Some(Asked {
            seq,
            window: self.window.id,
            picker,
        });
        self.requests
            .push(Request::Git(GitRequest::Stashes { seq, at }));
    }

    /// `git_stash_list`: reads the stashes of the focused document's
    /// repository, else the working directory's, for the picker.
    fn list_stashes(&mut self) {
        let at = self.status_at();
        self.ask_stashes(at, None);
    }

    /// Opens the stash picker of `root` again over its stashes read anew.
    pub(crate) fn resume_stash_picker(&mut self, root: PathBuf) -> Option<PickerId> {
        let at = StatusAt {
            path: None,
            dir: root.clone(),
        };
        let id = self.open_picker(PickerKind::Stashes { root }, Items::default(), true)?;
        self.ask_stashes(at, Some(id));
        Some(id)
    }

    /// The answer to `GitRequest::Stashes` `seq`, for the window that
    /// asked; dropped unless it is the newest. True when taken.
    pub fn git_stashes(&mut self, seq: u64, outcome: StashOutcome) -> bool {
        let Some(asked) = self.git.stash.asked.take_if(|asked| asked.seq == seq) else {
            return false;
        };
        self.in_window(asked.window, |editor| {
            editor.stashes_here(asked.picker, outcome)
        })
        .unwrap_or(false)
    }

    fn stashes_here(&mut self, picker: Option<PickerId>, outcome: StashOutcome) -> bool {
        let open = self
            .window
            .picker
            .as_ref()
            .map(crate::picker::Picker::id)
            .filter(|&id| Some(id) == picker);
        if picker.is_some() && open.is_none() {
            return false;
        }
        let (root, stashes) = match outcome {
            StashOutcome::List { root, stashes } if !stashes.is_empty() => (root, stashes),
            outcome => {
                if open.is_some() {
                    self.close_picker();
                }
                self.git_stash_done(outcome);
                return true;
            }
        };
        let now = i64::try_from((self.pickers.clock)()).unwrap_or(i64::MAX);
        let items: Vec<Item> = stashes
            .into_iter()
            .map(|stash| stash_item(stash, now))
            .collect();
        if open.is_some() {
            if let Some(picker) = &mut self.window.picker {
                picker.append(items, true);
            }
        } else {
            self.open_picker(
                PickerKind::Stashes { root },
                items.into_iter().collect(),
                false,
            );
        }
        true
    }

    /// A row of the stash picker of `root` chosen with `action`; a drop
    /// asks first.
    pub(crate) fn stash_chosen(&mut self, root: PathBuf, stash: &Stash, action: ActionId) {
        let step = match action {
            ActionId::Accept => StashStep::Apply,
            ActionId::PopStash => StashStep::Pop,
            ActionId::DropStash => {
                let question = format!("drop stash {}: {}? (y/n)", stash.index, stash.message);
                let id = stash.id.clone();
                self.open_prompt(Prompt::new(PromptKind::StashDrop { root, id }, question));
                return;
            }
            _ => return,
        };
        self.request_stash_step(root, stash.id.clone(), step);
    }

    fn request_stash_step(&mut self, root: PathBuf, id: ObjectId, step: StashStep) {
        let modified = self.modified_paths();
        self.requests.push(Request::Git(GitRequest::StashStep {
            root,
            id,
            step,
            modified,
        }));
    }

    /// The answer to the drop question: `y` drops the stash, any other
    /// key keeps it.
    pub(crate) fn answer_stash_drop(&mut self, yes: bool, root: PathBuf, id: ObjectId) {
        if yes {
            self.request_stash_step(root, id, StashStep::Drop);
        }
    }

    /// A stash, apply, pop or drop ended with `outcome`.
    pub fn git_stash_done(&mut self, outcome: StashOutcome) {
        let message = match outcome {
            StashOutcome::List { .. } => NO_STASHES.to_owned(),
            StashOutcome::Stashed => "stashed the changes".to_owned(),
            StashOutcome::NoChanges => "no changes to stash".to_owned(),
            StashOutcome::Applied => "stash applied".to_owned(),
            StashOutcome::Popped => "stash popped".to_owned(),
            StashOutcome::Dropped(id) => {
                format!("dropped stash {}", id.as_str().get(..7).unwrap_or_default())
            }
            StashOutcome::Conflicts(count) => {
                let noun = if count == 1 { "file" } else { "files" };
                format!("stash applied and kept: {count} conflicted {noun}")
            }
            StashOutcome::Unmerged => "resolve the conflicted files first".to_owned(),
            StashOutcome::Gone => "the stash is gone".to_owned(),
            StashOutcome::NotRepo => "not a git repository".to_owned(),
            StashOutcome::Unsaved => UNSAVED.to_owned(),
            StashOutcome::Busy(running) => format!("{} is running", running.name()),
            StashOutcome::StashFailed(line) => format!("git stash failed: {line}"),
            StashOutcome::Failed(line) => line,
        };
        self.set_message(message);
    }

    /// What a switch stopped by local changes says: how to stash them.
    pub(crate) fn stash_hint(&self) -> String {
        let keys = self.bound_keys("git_stash");
        let how = if keys.is_empty() {
            ":git_stash".to_owned()
        } else {
            keys
        };
        format!("cannot switch: local changes are in the way, {how} stashes them")
    }
}

#[allow(clippy::unnecessary_wraps)]
fn git_stash(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().ask_stash_message();
    Ok(())
}

#[allow(clippy::unnecessary_wraps)]
fn git_stash_list(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().list_stashes();
    Ok(())
}
