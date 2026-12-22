//! Stash jobs: the stashes for the picker, `git stash push`, and
//! applying, popping and dropping one, each write refused while a sync
//! runs in the repository.

use std::path::{Path, PathBuf};

use glyph_editor::{Editor, GitRequest, ObjectId, Repo, StashOutcome, StashStep, StatusAt};
use glyph_git::Stash;
use log::warn;

use crate::activity::Loader;
use crate::git::commit::read_or_none;
use crate::git::status::repo_at;
use crate::git::sync::BusyRoots;
use crate::git::{GitError, MAX_ANSWER, RunError, Runner, message, read_conflicted};
use crate::workers::Workers;

/// A finished stash job.
#[derive(Debug)]
pub(crate) enum StashDone {
    List { seq: u64, outcome: StashOutcome },
    Finished(StashOutcome),
}

#[derive(Debug)]
pub(crate) struct StashJobs {
    runner: Runner,
    busy: BusyRoots,
    loader: Loader,
}

impl StashJobs {
    /// Jobs running `git` through `runner`, writes refused while `busy`
    /// holds their repository.
    pub(crate) fn new(runner: Runner, busy: BusyRoots) -> Self {
        Self {
            runner,
            busy,
            loader: Loader::default(),
        }
    }

    /// Shows what runs in `loader`.
    pub(crate) fn set_loader(&mut self, loader: Loader) {
        self.loader = loader;
    }

    /// `Stash`, `Stashes` and `StashStep`; others are ignored.
    pub(crate) fn request<T>(&self, workers: &Workers<T>, request: GitRequest)
    where
        T: From<StashDone> + Send + 'static,
    {
        let runner = self.runner.clone();
        let busy = self.busy.clone();
        let shown = self.loader.of(&request);
        let failed = |why| T::from(StashDone::Finished(StashOutcome::Failed(why)));
        let started = match request {
            GitRequest::Stashes { seq, at } => workers.blocking_held(
                shown,
                move || {
                    let outcome = list(&runner, &at);
                    T::from(StashDone::List { seq, outcome })
                },
                move |why| {
                    T::from(StashDone::List {
                        seq,
                        outcome: StashOutcome::Failed(why),
                    })
                },
            ),
            GitRequest::Stash {
                at,
                message,
                untracked,
                modified,
            } => workers.blocking_held(
                shown,
                move || {
                    T::from(StashDone::Finished(push(
                        &runner, &busy, &at, &message, untracked, &modified,
                    )))
                },
                failed,
            ),
            GitRequest::StashStep {
                root,
                id,
                step,
                modified,
            } => workers.blocking_held(
                shown,
                move || {
                    T::from(StashDone::Finished(run_step(
                        &runner, &busy, &root, &id, step, &modified,
                    )))
                },
                failed,
            ),
            _ => return,
        };
        if let Err(why) = started {
            warn!("{why}");
        }
    }

    /// Hands `done` to the editor; true when git ran, which may have
    /// changed the index and the files.
    pub(crate) fn finished(editor: &mut Editor, done: StashDone) -> bool {
        match done {
            StashDone::List { seq, outcome } => {
                editor.git_stashes(seq, outcome);
                false
            }
            StashDone::Finished(outcome) => {
                let ran = outcome.ran();
                editor.git_stash_done(outcome);
                ran
            }
        }
    }
}

fn failed(err: &GitError) -> StashOutcome {
    StashOutcome::Failed(message(err))
}

/// The outcome of a `git stash` that failed.
fn stash_failed(err: RunError) -> StashOutcome {
    match err {
        RunError::Failed(stderr) => {
            warn!(
                "git stash failed: {}",
                String::from_utf8_lossy(&stderr).trim_end()
            );
            StashOutcome::StashFailed(glyph_git::operation_error(&stderr))
        }
        err => failed(&err.into()),
    }
}

/// Why `repo` refuses a change of its files now: a sync, a modified
/// document of `modified`, or conflicted files.
fn refused(
    runner: &Runner,
    busy: &BusyRoots,
    repo: &Repo,
    modified: &[PathBuf],
) -> Option<StashOutcome> {
    if let Some(running) = running(busy, &repo.root) {
        return Some(running);
    }
    if modified.iter().any(|path| path.starts_with(&repo.root)) {
        return Some(StashOutcome::Unsaved);
    }
    match read_conflicted(runner, repo) {
        Ok(paths) if paths.is_empty() => None,
        Ok(_) => Some(StashOutcome::Unmerged),
        Err(err) => Some(failed(&err)),
    }
}

fn running(busy: &BusyRoots, root: &Path) -> Option<StashOutcome> {
    busy.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(root)
        .copied()
        .map(StashOutcome::Busy)
}

fn read_stashes(runner: &Runner, root: &Path) -> Result<Vec<Stash>, GitError> {
    let out = runner.run(root, glyph_git::STASH_LIST_ARGS, None, MAX_ANSWER)?;
    glyph_git::parse_stashes(&out)
        .ok_or_else(|| GitError::Failed("git stash list gave unreadable output".to_owned()))
}

fn list(runner: &Runner, at: &StatusAt) -> StashOutcome {
    let repo = match repo_at(runner, at) {
        Ok(Some(repo)) => repo,
        Ok(None) => return StashOutcome::NotRepo,
        Err(err) => return failed(&err),
    };
    match read_stashes(runner, &repo.root) {
        Ok(stashes) => StashOutcome::List {
            root: repo.root,
            stashes,
        },
        Err(err) => failed(&err),
    }
}

/// `git stash push`, which exits 0 without a change too: then the newest
/// stash is the one before.
fn push(
    runner: &Runner,
    busy: &BusyRoots,
    at: &StatusAt,
    message: &str,
    untracked: bool,
    modified: &[PathBuf],
) -> StashOutcome {
    let repo = match repo_at(runner, at) {
        Ok(Some(repo)) => repo,
        Ok(None) => return StashOutcome::NotRepo,
        Err(err) => return failed(&err),
    };
    if let Some(refused) = refused(runner, busy, &repo, modified) {
        return refused;
    }
    let root = &repo.root;
    let top = || read_or_none(runner, root, glyph_git::STASH_TOP_ARGS);
    let before = match top() {
        Ok(before) => before,
        Err(err) => return failed(&err),
    };
    let args = glyph_git::stash_push_args(message, untracked);
    if let Err(err) = runner.run_with(glyph_git::STASH_ENV, root, &args, MAX_ANSWER) {
        return stash_failed(err);
    }
    match top() {
        Ok(after) if after == before => StashOutcome::NoChanges,
        Ok(_) => StashOutcome::Stashed,
        Err(err) => failed(&err),
    }
}

/// `step` on the stash of commit `id`, wherever it is in the list now.
fn run_step(
    runner: &Runner,
    busy: &BusyRoots,
    root: &Path,
    id: &ObjectId,
    step: StashStep,
    modified: &[PathBuf],
) -> StashOutcome {
    let at = StatusAt {
        path: None,
        dir: root.to_path_buf(),
    };
    let repo = match repo_at(runner, &at) {
        Ok(Some(repo)) => repo,
        Ok(None) => return StashOutcome::NotRepo,
        Err(err) => return failed(&err),
    };
    let refused = if step == StashStep::Drop {
        running(busy, &repo.root)
    } else {
        refused(runner, busy, &repo, modified)
    };
    if let Some(refused) = refused {
        return refused;
    }
    let stash = match read_stashes(runner, &repo.root) {
        Ok(stashes) => stashes.into_iter().find(|stash| stash.id == *id),
        Err(err) => return failed(&err),
    };
    let Some(stash) = stash else {
        return StashOutcome::Gone;
    };
    let args = glyph_git::stash_step_args(step, &stash);
    let Err(err) = runner.run_with(glyph_git::STASH_ENV, &repo.root, &args, MAX_ANSWER) else {
        return match step {
            StashStep::Apply => StashOutcome::Applied,
            StashStep::Pop => StashOutcome::Popped,
            StashStep::Drop => StashOutcome::Dropped(stash.id),
        };
    };
    match read_conflicted(runner, &repo) {
        Ok(paths) if step != StashStep::Drop && !paths.is_empty() => {
            StashOutcome::Conflicts(paths.len())
        }
        _ => stash_failed(err),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::files::preview::diff_of;
    use crate::git::tests::{git, repo_dir, runner, write};
    use crate::test_dir::TestDir;

    fn repo(name: &str) -> (TestDir, PathBuf) {
        let (dir, root) = repo_dir(name);
        git(&root, &["config", "user.name", "t"]);
        git(&root, &["config", "user.email", "t@t"]);
        git(&root, &["config", "merge.conflictStyle", "merge"]);
        (dir, root)
    }

    fn at(root: &Path) -> StatusAt {
        StatusAt {
            path: None,
            dir: root.to_path_buf(),
        }
    }

    fn stash(root: &Path, message: &str, untracked: bool) -> StashOutcome {
        push(
            &runner(),
            &BusyRoots::default(),
            &at(root),
            message,
            untracked,
            &[],
        )
    }

    fn stashes(root: &Path) -> Vec<Stash> {
        match list(&runner(), &at(root)) {
            StashOutcome::List { root: of, stashes } => {
                assert_eq!(of, root);
                stashes
            }
            other => panic!("{other:?}"),
        }
    }

    fn step(root: &Path, id: &ObjectId, step: StashStep) -> StashOutcome {
        run_step(&runner(), &BusyRoots::default(), root, id, step, &[])
    }

    fn text(root: &Path, file: &str) -> Option<String> {
        fs::read_to_string(root.join(file)).ok()
    }

    #[test]
    fn untracked_files_go_in_unless_left_out() {
        let (_dir, root) = repo("stash-untracked");
        write(&root.join("a.txt"), "edited\n");
        write(&root.join("dir/new.txt"), "new\n");
        assert_eq!(stash(&root, "", false), StashOutcome::Stashed);
        assert_eq!(text(&root, "a.txt").as_deref(), Some("one\ntwo\n"));
        assert_eq!(text(&root, "dir/new.txt").as_deref(), Some("new\n"));
        assert_eq!(stash(&root, "", false), StashOutcome::NoChanges);
        assert_eq!(stash(&root, "-m: new", true), StashOutcome::Stashed);
        assert_eq!(text(&root, "dir/new.txt"), None);
        let found = stashes(&root);
        let shown: Vec<_> = found
            .iter()
            .map(|stash| (stash.index, stash.branch.as_deref(), stash.message.as_str()))
            .collect();
        assert_eq!(shown[0], (0, Some("main"), "-m: new"));
        assert_eq!((shown[1].0, shown[1].1), (1, Some("main")));
        assert!(shown[1].2.ends_with(" first"), "{shown:?}");
    }

    #[test]
    fn apply_keeps_the_stash_and_pop_removes_it() {
        let (_dir, root) = repo("stash-apply");
        write(&root.join("a.txt"), "edited\n");
        write(&root.join("new.txt"), "new\n");
        assert_eq!(stash(&root, "x", true), StashOutcome::Stashed);
        let id = stashes(&root)[0].id.clone();
        assert_eq!(step(&root, &id, StashStep::Apply), StashOutcome::Applied);
        assert_eq!(text(&root, "a.txt").as_deref(), Some("edited\n"));
        assert_eq!(text(&root, "new.txt").as_deref(), Some("new\n"));
        assert_eq!(stashes(&root).len(), 1);
        assert!(matches!(
            step(&root, &id, StashStep::Pop),
            StashOutcome::StashFailed(_)
        ));
        assert_eq!(stashes(&root).len(), 1);
        git(&root, &["checkout", "-q", "a.txt"]);
        fs::remove_file(root.join("new.txt")).unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(step(&root, &id, StashStep::Pop), StashOutcome::Popped);
        assert_eq!(text(&root, "a.txt").as_deref(), Some("edited\n"));
        assert_eq!(stashes(&root), []);
    }

    #[test]
    fn a_step_finds_its_stash_after_the_list_moved() {
        let (_dir, root) = repo("stash-moved");
        write(&root.join("a.txt"), "old\n");
        assert_eq!(stash(&root, "old", true), StashOutcome::Stashed);
        let old = stashes(&root)[0].id.clone();
        write(&root.join("a.txt"), "new\n");
        assert_eq!(stash(&root, "new", true), StashOutcome::Stashed);
        assert_eq!(
            step(&root, &old, StashStep::Drop),
            StashOutcome::Dropped(old.clone())
        );
        let left: Vec<String> = stashes(&root).into_iter().map(|s| s.message).collect();
        assert_eq!(left, ["new"]);
        for again in [StashStep::Apply, StashStep::Pop, StashStep::Drop] {
            assert_eq!(step(&root, &old, again), StashOutcome::Gone);
        }
        assert_eq!(stashes(&root).len(), 1);
    }

    #[test]
    fn a_conflicting_pop_keeps_the_stash_and_leaves_markers() {
        let (_dir, root) = repo("stash-conflict");
        write(&root.join("a.txt"), "stashed\n");
        assert_eq!(stash(&root, "x", true), StashOutcome::Stashed);
        write(&root.join("a.txt"), "committed\n");
        git(&root, &["commit", "-qam", "second"]);
        let id = stashes(&root)[0].id.clone();
        assert_eq!(step(&root, &id, StashStep::Pop), StashOutcome::Conflicts(1));
        assert_eq!(stashes(&root).len(), 1);
        let shown = text(&root, "a.txt").unwrap_or_default();
        let conflicts = glyph_editor::parse_conflicts(glyph_core::Rope::from_str(&shown).slice(..));
        assert_eq!(conflicts.len(), 1, "{shown}");
        assert_eq!(step(&root, &id, StashStep::Apply), StashOutcome::Unmerged);
        assert_eq!(stash(&root, "", true), StashOutcome::Unmerged);
        assert_eq!(
            step(&root, &id, StashStep::Drop),
            StashOutcome::Dropped(id.clone())
        );
    }

    #[test]
    fn unsaved_documents_a_sync_and_no_repository_refuse() {
        let (_dir, root) = repo("stash-refused");
        write(&root.join("a.txt"), "edited\n");
        assert_eq!(stash(&root, "", true), StashOutcome::Stashed);
        let id = stashes(&root)[0].id.clone();
        let busy = BusyRoots::default();
        let modified = [root.join("a.txt")];
        let run =
            |step, modified: &[PathBuf]| run_step(&runner(), &busy, &root, &id, step, modified);
        assert_eq!(run(StashStep::Apply, &modified), StashOutcome::Unsaved);
        assert_eq!(
            push(&runner(), &busy, &at(&root), "", true, &modified),
            StashOutcome::Unsaved
        );
        busy.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(root.clone(), glyph_editor::SyncCommand::Pull);
        for step in [StashStep::Apply, StashStep::Pop, StashStep::Drop] {
            assert_eq!(
                run(step, &[]),
                StashOutcome::Busy(glyph_editor::SyncCommand::Pull)
            );
        }
        assert_eq!(stashes(&root).len(), 1);
        let outside = TestDir::new("stash-outside");
        assert_eq!(list(&runner(), &at(outside.path())), StashOutcome::NotRepo);
        assert_eq!(stash(outside.path(), "", true), StashOutcome::NotRepo);
    }

    #[test]
    fn the_preview_lists_the_files_then_their_diffs() {
        let (_dir, root) = repo("stash-preview");
        write(&root.join("a.txt"), "edited\n");
        write(&root.join("new.txt"), "new\n");
        assert_eq!(stash(&root, "x", true), StashOutcome::Stashed);
        let id = stashes(&root)[0].id.clone();
        let args = glyph_git::stash_show_args(&id);
        let glyph_editor::PreviewFile::Text { text, .. } = diff_of(&runner(), &root, &args) else {
            panic!("no text");
        };
        let text = text.to_string();
        assert!(text.starts_with(" a.txt "), "{text}");
        assert!(text.contains("2 files changed"), "{text}");
        assert!(text.contains("+edited\n"), "{text}");
        assert!(text.contains("+++ b/new.txt\n"), "{text}");
    }
}
