//! Switching, creating, deleting and renaming branches, and the branch the status line
//! shows.

use std::path::PathBuf;

use glyph_git::{Head, ObjectId, RefEntry, RefKind, SyncCommand};

use crate::command::{Command, Context, Scope};
use crate::document::{Document, DocumentId};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::git::log::ref_items;
use crate::git::status::StatusAt;
use crate::picker::{ActionId, Items, Picker, PickerId, PickerKind, RefsMode, Target};
use crate::prompt::{Prompt, PromptKind};
use crate::request::{GitRequest, Request};
use crate::window::WindowId;

pub(crate) const BUILTIN: [Command; 2] = [
    Command {
        name: "git_switch",
        doc: "Switch to a branch, a remote branch or a tag of the repository.",
        run: git_switch,
        scope: Scope::Global,
    },
    Command {
        name: "git_branch_create",
        doc: "Create a branch at HEAD and switch to it.",
        run: git_branch_create,
        scope: Scope::Global,
    },
];

pub(crate) const UNSAVED: &str = "save or close modified files first";

const CURRENT: &str = "cannot delete the current branch";

fn unmerged_question(name: &str, lost: usize) -> String {
    let what = match lost {
        0 => "its commits are kept by other branches or tags".to_owned(),
        1 => "1 commit would be lost".to_owned(),
        n => format!("{n} commits would be lost"),
    };
    format!("{name} is not merged, {what}. Delete it? (y/n)")
}

/// What to switch to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchRef {
    /// A branch, remote branch or tag by its kind and short name.
    Ref { kind: RefKind, name: String },
    /// A commit, detached.
    Commit(ObjectId),
}

impl SwitchRef {
    /// The ref's name, a commit's short hash.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Ref { name, .. } => name,
            Self::Commit(id) => id.as_str().get(..7).unwrap_or(id.as_str()),
        }
    }
}

/// A change of a local branch from the switch picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchChange {
    /// Delete `name`; one that is not merged only while it points to
    /// `unmerged`, the commit the question was asked for.
    Delete {
        name: String,
        unmerged: Option<ObjectId>,
    },
    Rename {
        from: String,
        to: String,
    },
}

/// How a branch job went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchOutcome {
    /// The refs of the repository at `root`, for the switch picker.
    Refs {
        root: PathBuf,
        refs: Vec<RefEntry>,
    },
    /// Switched to this branch, tag or short hash.
    Switched(String),
    /// The ref chosen is the branch checked out.
    AlreadyOn(String),
    /// Created and switched to this branch.
    Created(String),
    /// Deleted this branch, which pointed to `tip`.
    Deleted {
        name: String,
        tip: ObjectId,
    },
    Renamed {
        from: String,
        to: String,
    },
    /// The branch is not merged and was kept; deleting it would lose
    /// `lost` commits no other ref reaches.
    Unmerged {
        name: String,
        tip: ObjectId,
        lost: usize,
    },
    /// The branch to delete is checked out.
    Current,
    /// There is no such branch any more.
    Gone(String),
    NotRepo,
    /// A modified document lies in the repository.
    Unsaved,
    /// The repository runs a sync.
    Busy(SyncCommand),
    /// Not a name git takes for a branch.
    Invalid,
    /// A branch of that name exists.
    Exists(String),
    /// Local changes or untracked files would be overwritten.
    Blocked,
    /// `git switch` failed: the first line it wrote.
    SwitchFailed(String),
    /// `git branch -d` failed: the first line it wrote.
    DeleteFailed(String),
    /// `git branch -m` failed: the first line it wrote.
    RenameFailed(String),
    /// Reading the repository failed.
    Failed(String),
}

/// A job asked for, and the window that asked.
#[derive(Debug, Clone, Copy)]
struct Asked {
    seq: u64,
    window: WindowId,
    /// The switch picker the answer is for: the one a refs read fills
    /// again, or the one a branch was changed from.
    picker: Option<PickerId>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct BranchState {
    seq: u64,
    /// The newest refs read.
    asked: Option<Asked>,
    /// The newest delete or rename.
    changing: Option<Asked>,
}

impl BranchState {
    /// Emptied for another project; the sequence goes on, so a late
    /// answer for this one matches nothing.
    pub(crate) fn leave(&mut self) {
        *self = Self {
            seq: self.seq,
            ..Self::default()
        };
    }
}

impl Document {
    /// Where `HEAD` of the document's repository is; `None` outside one
    /// and before the first read.
    #[must_use]
    pub const fn git_head(&self) -> Option<&Head> {
        self.git.head.as_ref()
    }
}

impl Editor {
    /// The paths of the modified documents.
    pub(crate) fn modified_paths(&self) -> Vec<PathBuf> {
        self.documents
            .values()
            .filter(|doc| doc.is_modified())
            .filter_map(|doc| doc.path().map(PathBuf::from))
            .collect()
    }

    const fn next_branch_job(&mut self, picker: Option<PickerId>) -> Asked {
        self.git.branch.seq += 1;
        Asked {
            seq: self.git.branch.seq,
            window: self.window.id,
            picker,
        }
    }

    fn ask_switch_refs(&mut self, at: StatusAt, picker: Option<PickerId>) {
        let asked = self.next_branch_job(picker);
        let seq = asked.seq;
        self.git.branch.asked = Some(asked);
        let modified = self.modified_paths();
        self.requests
            .push(Request::Git(GitRequest::SwitchRefs { seq, at, modified }));
    }

    /// `git_switch`: reads the refs of the focused document's
    /// repository, else the working directory's, for the switch picker.
    pub(crate) fn git_switch(&mut self) {
        let at = self.status_at();
        self.ask_switch_refs(at, None);
    }

    /// Opens the switch picker of `root` again over its refs read anew,
    /// those at `commit` alone when it is set.
    pub(crate) fn resume_switch_picker(
        &mut self,
        root: PathBuf,
        commit: Option<ObjectId>,
    ) -> Option<PickerId> {
        let at = StatusAt {
            path: None,
            dir: root.clone(),
        };
        let kind = PickerKind::Refs {
            mode: RefsMode::Switch { root, commit },
        };
        let id = self.open_picker(kind, Items::default(), true)?;
        self.ask_switch_refs(at, Some(id));
        Some(id)
    }

    /// A row of the switch picker of `root` chosen.
    pub(crate) fn switch_to(&mut self, root: PathBuf, target: &Target) {
        let Target::Ref { kind, name, .. } = target else {
            return;
        };
        let to = SwitchRef::Ref {
            kind: *kind,
            name: name.clone(),
        };
        self.request_switch(root, to);
    }

    fn request_switch(&mut self, root: PathBuf, to: SwitchRef) {
        let modified = self.modified_paths();
        self.requests
            .push(Request::Git(GitRequest::Switch { root, to, modified }));
    }

    /// Switches the repository at `root` from a git log row: to its one
    /// ref, a picker over several, a question to detach at `id` without
    /// any. `refs` leaves out `HEAD`; `head` is the name of the `HEAD`
    /// ref on the row, `HEAD` itself when detached.
    pub(crate) fn switch_at_commit(
        &mut self,
        root: PathBuf,
        id: ObjectId,
        refs: &[RefEntry],
        head: Option<String>,
    ) {
        if self
            .modified_paths()
            .iter()
            .any(|path| path.starts_with(&root))
        {
            self.set_message(UNSAVED);
            return;
        }
        match refs {
            [] => match head {
                Some(head) if head == "HEAD" => {
                    let short = SwitchRef::Commit(id);
                    self.set_message(format!("already at {}", short.label()));
                }
                Some(branch) => self.set_message(format!("already on {branch}")),
                None => {
                    let question = format!(
                        "detach HEAD at {}? (y/n)",
                        SwitchRef::Commit(id.clone()).label()
                    );
                    self.open_prompt(Prompt::new(PromptKind::GitDetach { root, id }, question));
                }
            },
            [one] => {
                let to = SwitchRef::Ref {
                    kind: one.kind,
                    name: one.name.clone(),
                };
                self.request_switch(root, to);
            }
            _ => {
                let kind = PickerKind::Refs {
                    mode: RefsMode::Switch {
                        root,
                        commit: Some(id),
                    },
                };
                let items = ref_items(refs, false, true);
                self.open_picker(kind, items.into_iter().collect(), false);
            }
        }
    }

    /// The answer to the detach question: `y` detaches, any other key
    /// does nothing.
    pub(crate) fn answer_git_detach(&mut self, yes: bool, root: PathBuf, id: ObjectId) {
        if yes {
            self.request_switch(root, SwitchRef::Commit(id));
        }
    }

    /// `git_branch_create`: asks for the new branch's name.
    fn ask_branch_name(&mut self) {
        self.open_prompt(Prompt::new(PromptKind::Branch, "new branch: "));
    }

    /// The new branch's name entered: the job checks and creates it.
    pub(crate) fn accept_branch_name(&mut self, line: &str) {
        let name = line.trim();
        if name.is_empty() {
            return;
        }
        let at = self.status_at();
        self.requests.push(Request::Git(GitRequest::BranchCreate {
            at,
            name: name.to_owned(),
        }));
    }

    /// `A-d` or `A-r` on the selected row of the switch picker: the
    /// question or the name prompt, the picker coming back after it; a
    /// row that cannot be changed says why.
    pub(crate) fn change_branch_row(&mut self, action: ActionId) {
        let Some(picker) = &self.window.picker else {
            return;
        };
        let (
            PickerKind::Refs {
                mode: RefsMode::Switch { root, .. },
            },
            Some(Target::Ref {
                kind,
                name,
                current,
                ..
            }),
        ) = (picker.kind(), picker.target())
        else {
            return;
        };
        let (root, kind, name, current) = (root.clone(), *kind, name.clone(), *current);
        let delete = action == ActionId::DeleteBranch;
        if kind != RefKind::Local {
            let done = if delete { "deleted" } else { "renamed" };
            self.set_message(format!("only local branches can be {done}"));
            return;
        }
        if delete && current {
            self.set_message(CURRENT);
            return;
        }
        let prompt = if delete {
            let question = format!("delete branch {name}? (y/n)");
            let kind = PromptKind::BranchDelete {
                root,
                name,
                unmerged: None,
            };
            Prompt::new(kind, question)
        } else {
            let kind = PromptKind::BranchRename {
                root,
                from: name.clone(),
            };
            Prompt::with_input(kind, "rename branch: ", name)
        };
        self.prompt_over_branches(prompt);
    }

    /// Opens `prompt` in place of the switch picker, kept to come back.
    fn prompt_over_branches(&mut self, prompt: Prompt) {
        self.take_picker();
        self.window.branches = self.last_closed();
        self.open_prompt(prompt);
    }

    /// The switch picker a branch prompt took the place of, open again.
    pub(crate) fn reopen_branches(&mut self) -> Option<PickerId> {
        let resume = self.window.branches.take()?;
        self.reopen_picker(resume)
    }

    /// The answer to the delete question: `y` deletes the branch, any
    /// other key keeps it.
    pub(crate) fn answer_branch_delete(
        &mut self,
        yes: bool,
        root: PathBuf,
        name: String,
        unmerged: Option<ObjectId>,
    ) {
        let picker = self.reopen_branches();
        if yes {
            self.request_branch_change(root, BranchChange::Delete { name, unmerged }, picker);
        }
    }

    /// The new name of the branch `from` entered: the job checks it and
    /// renames; an empty or the same one does nothing.
    pub(crate) fn accept_branch_rename(&mut self, root: PathBuf, from: &str, line: &str) {
        let picker = self.reopen_branches();
        let to = line.trim();
        if to.is_empty() || to == from {
            return;
        }
        let change = BranchChange::Rename {
            from: from.to_owned(),
            to: to.to_owned(),
        };
        self.request_branch_change(root, change, picker);
    }

    fn request_branch_change(
        &mut self,
        root: PathBuf,
        change: BranchChange,
        picker: Option<PickerId>,
    ) {
        let asked = self.next_branch_job(picker);
        self.git.branch.changing = Some(asked);
        self.requests.push(Request::Git(GitRequest::BranchChange {
            seq: asked.seq,
            root,
            change,
        }));
    }

    /// `GitRequest::BranchChange` `seq` ended with `outcome`: the switch
    /// picker it came from lists again, and a branch that is not merged
    /// asks once more. Without that picker the outcome is only told, so
    /// the question takes no key meant for something else.
    pub fn git_branch_changed(&mut self, seq: u64, outcome: BranchOutcome) {
        let Some(asked) = self.git.branch.changing.take_if(|asked| asked.seq == seq) else {
            self.git_branch_done(outcome);
            return;
        };
        self.in_window(asked.window, |editor| {
            editor.branch_changed_here(asked.picker, outcome);
        });
    }

    fn branch_changed_here(&mut self, picker: Option<PickerId>, outcome: BranchOutcome) {
        let open = self
            .window
            .picker
            .as_ref()
            .filter(|open| Some(open.id()) == picker);
        let Some(PickerKind::Refs {
            mode: RefsMode::Switch { root, .. },
        }) = open.map(Picker::kind)
        else {
            self.git_branch_done(outcome);
            return;
        };
        let root = root.clone();
        match &outcome {
            BranchOutcome::Unmerged { name, tip, lost } => {
                let question = unmerged_question(name, *lost);
                let kind = PromptKind::BranchDelete {
                    root,
                    name: name.clone(),
                    unmerged: Some(tip.clone()),
                };
                self.prompt_over_branches(Prompt::new(kind, question));
                return;
            }
            BranchOutcome::Deleted { name, .. } | BranchOutcome::Gone(name) => {
                self.list_branches_again(root, name, None);
            }
            BranchOutcome::Renamed { from, to } => self.list_branches_again(root, from, Some(to)),
            _ => {}
        }
        self.git_branch_done(outcome);
    }

    /// Reads the refs again into the open switch picker of `root`; the
    /// selection, when on the branch `old`, goes to `new`, else to the
    /// row next to it.
    fn list_branches_again(&mut self, root: PathBuf, old: &str, new: Option<&str>) {
        let Some(picker) = &mut self.window.picker else {
            return;
        };
        let selected = picker.target().cloned();
        picker.replace_on_next_chunk();
        if let Some(Target::Ref {
            kind: RefKind::Local,
            name,
            target,
            current,
        }) = selected
            && name == old
        {
            if let Some(new) = new {
                let renamed = Target::Ref {
                    kind: RefKind::Local,
                    name: new.to_owned(),
                    target,
                    current,
                };
                picker.restore(Some(renamed), Vec::new());
            } else if let Some(row) = picker.selected() {
                let next = if row + 1 < picker.len() {
                    row + 1
                } else {
                    row.saturating_sub(1)
                };
                picker.select(next);
            }
        }
        let id = picker.id();
        let at = StatusAt {
            path: None,
            dir: root,
        };
        self.ask_switch_refs(at, Some(id));
    }

    /// The answer to `GitRequest::SwitchRefs` `seq`, for the window that
    /// asked; dropped unless it is the newest. True when taken.
    pub fn git_switch_refs(&mut self, seq: u64, outcome: BranchOutcome) -> bool {
        let Some(asked) = self.git.branch.asked.take_if(|asked| asked.seq == seq) else {
            return false;
        };
        self.in_window(asked.window, |editor| {
            editor.switch_refs_here(asked.picker, outcome)
        })
        .unwrap_or(false)
    }

    fn switch_refs_here(&mut self, picker: Option<PickerId>, outcome: BranchOutcome) -> bool {
        let ours = |editor: &Self| {
            editor
                .window
                .picker
                .as_ref()
                .is_some_and(|open| Some(open.id()) == picker)
        };
        if picker.is_some() && !ours(self) {
            return false;
        }
        let BranchOutcome::Refs { root, mut refs } = outcome else {
            if picker.is_some() {
                self.close_picker();
            }
            self.git_branch_done(outcome);
            return true;
        };
        if let Some(open) = &self.window.picker
            && picker.is_some()
            && let PickerKind::Refs {
                mode:
                    RefsMode::Switch {
                        commit: Some(commit),
                        ..
                    },
            } = open.kind()
        {
            let commit = commit.clone();
            refs.retain(|r| r.target == commit && !r.current);
        }
        let items = ref_items(&refs, false, true);
        if picker.is_some() {
            if let Some(open) = &mut self.window.picker {
                open.append(items, true);
            }
            return true;
        }
        if items.is_empty() {
            self.set_message("no branch or tag");
            return true;
        }
        let kind = PickerKind::Refs {
            mode: RefsMode::Switch { root, commit: None },
        };
        self.open_picker(kind, items.into_iter().collect(), false);
        true
    }

    /// A branch job ended with `outcome`.
    pub fn git_branch_done(&mut self, outcome: BranchOutcome) {
        let message = match outcome {
            BranchOutcome::Refs { .. } => return,
            BranchOutcome::Switched(name) => format!("switched to {name}"),
            BranchOutcome::AlreadyOn(name) => format!("already on {name}"),
            BranchOutcome::Created(name) => format!("created and switched to {name}"),
            BranchOutcome::Deleted { name, tip } => {
                let short = tip.as_str().get(..7).unwrap_or(tip.as_str());
                format!("deleted {name} (was {short})")
            }
            BranchOutcome::Renamed { from, to } => format!("renamed {from} to {to}"),
            BranchOutcome::Unmerged { name, .. } => format!("{name} is not merged, kept"),
            BranchOutcome::Current => CURRENT.to_owned(),
            BranchOutcome::Gone(name) => format!("branch {name} is gone"),
            BranchOutcome::NotRepo => "not a git repository".to_owned(),
            BranchOutcome::Unsaved => UNSAVED.to_owned(),
            BranchOutcome::Busy(running) => format!("{} is running", running.name()),
            BranchOutcome::Invalid => "not a valid branch name".to_owned(),
            BranchOutcome::Exists(name) => format!("branch {name} exists"),
            BranchOutcome::Blocked => self.stash_hint(),
            BranchOutcome::SwitchFailed(line) => format!("cannot switch: {line}"),
            BranchOutcome::DeleteFailed(line) => format!("cannot delete: {line}"),
            BranchOutcome::RenameFailed(line) => format!("cannot rename: {line}"),
            BranchOutcome::Failed(line) => line,
        };
        self.set_message(message);
    }

    /// `HEAD` read by refresh number `refresh`; false and nothing
    /// changes when the document closed, has no repository, or a newer
    /// read was applied.
    pub fn set_git_head(&mut self, document: DocumentId, refresh: u64, head: Option<Head>) -> bool {
        let Some(doc) = self.documents.get_mut(&document) else {
            return false;
        };
        if doc.git_repo().is_none() || refresh <= doc.git.head_refresh {
            return false;
        }
        doc.git.head_refresh = refresh;
        doc.git.head = head;
        true
    }

    /// What the status line shows of the document's `HEAD`: the branch, `(<hash>)` detached or `(no commits)`.
    #[must_use]
    pub fn git_head_label(&self, document: DocumentId) -> Option<String> {
        let head = self.documents.get(&document)?.git_head()?;
        Some(head.label())
    }
}

#[allow(clippy::unnecessary_wraps)]
fn git_switch(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().git_switch();
    Ok(())
}

#[allow(clippy::unnecessary_wraps)]
fn git_branch_create(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().ask_branch_name();
    Ok(())
}
