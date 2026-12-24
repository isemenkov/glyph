//! Branch jobs: the refs for the switch picker, `git switch`, and the
//! creation, deletion and renaming of a branch, each refused while a sync runs in the
//! repository.

use std::path::{Path, PathBuf};

use glyph_editor::{BranchChange, BranchOutcome, Editor, GitRequest, RefKind, StatusAt, SwitchRef};
use glyph_git::{ObjectId, SwitchTo};
use log::warn;

use crate::activity::Loader;
use crate::git::commit::{read_branch, read_or_none};
use crate::git::status::repo_at;
use crate::git::sync::BusyRoots;
use crate::git::{GitError, RunError, Runner, message};
use crate::workers::Workers;

/// Refs past this are not read.
const MAX_REFS: usize = 16 * 1024 * 1024;

/// A finished branch job.
#[derive(Debug)]
pub(crate) enum BranchDone {
    Refs { seq: u64, outcome: BranchOutcome },
    Changed { seq: u64, outcome: BranchOutcome },
    Finished(BranchOutcome),
}

#[derive(Debug)]
pub(crate) struct BranchJobs {
    runner: Runner,
    busy: BusyRoots,
    loader: Loader,
}

impl BranchJobs {
    /// Jobs running `git` through `runner`, refused while `busy` holds
    /// their repository.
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

    /// `SwitchRefs`, `Switch`, `BranchCreate` and `BranchChange`; others
    /// are ignored.
    pub(crate) fn request<T>(&self, workers: &Workers<T>, request: GitRequest)
    where
        T: From<BranchDone> + Send + 'static,
    {
        let runner = self.runner.clone();
        let busy = self.busy.clone();
        let shown = self.loader.of(&request);
        let started = match request {
            GitRequest::SwitchRefs { seq, at, modified } => workers.blocking_held(
                shown,
                move || {
                    let outcome = refs(&runner, &busy, &at, &modified);
                    T::from(BranchDone::Refs { seq, outcome })
                },
                move |why| {
                    T::from(BranchDone::Refs {
                        seq,
                        outcome: BranchOutcome::Failed(why),
                    })
                },
            ),
            GitRequest::Switch { root, to, modified } => workers.blocking_held(
                shown,
                move || {
                    T::from(BranchDone::Finished(switch(
                        &runner, &busy, &root, &to, &modified,
                    )))
                },
                |why| T::from(BranchDone::Finished(BranchOutcome::Failed(why))),
            ),
            GitRequest::BranchCreate { at, name } => workers.blocking_held(
                shown,
                move || T::from(BranchDone::Finished(create(&runner, &busy, &at, &name))),
                |why| T::from(BranchDone::Finished(BranchOutcome::Failed(why))),
            ),
            GitRequest::BranchChange { seq, root, change } => workers.blocking_held(
                shown,
                move || {
                    let outcome = change_branch(&runner, &busy, &root, change);
                    T::from(BranchDone::Changed { seq, outcome })
                },
                move |why| {
                    T::from(BranchDone::Changed {
                        seq,
                        outcome: BranchOutcome::Failed(why),
                    })
                },
            ),
            _ => return,
        };
        if let Err(why) = started {
            warn!("{why}");
        }
    }

    /// Hands `done` to the editor; true when a switch or create ran,
    /// which moves `HEAD` and may change the files, or a branch was
    /// deleted or renamed.
    pub(crate) fn finished(editor: &mut Editor, done: BranchDone) -> bool {
        match done {
            BranchDone::Refs { seq, outcome } => {
                editor.git_switch_refs(seq, outcome);
                false
            }
            BranchDone::Changed { seq, outcome } => {
                let changed = matches!(
                    outcome,
                    BranchOutcome::Deleted { .. } | BranchOutcome::Renamed { .. }
                );
                editor.git_branch_changed(seq, outcome);
                changed
            }
            BranchDone::Finished(outcome) => {
                let ran = matches!(
                    outcome,
                    BranchOutcome::Switched(_)
                        | BranchOutcome::Created(_)
                        | BranchOutcome::Blocked
                        | BranchOutcome::SwitchFailed(_)
                );
                editor.git_branch_done(outcome);
                ran
            }
        }
    }
}

/// Why the repository at `root` refuses a switch now.
fn refused(busy: &BusyRoots, root: &Path, modified: Option<&[PathBuf]>) -> Option<BranchOutcome> {
    let running = busy
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(root)
        .copied();
    if let Some(running) = running {
        return Some(BranchOutcome::Busy(running));
    }
    modified
        .is_some_and(|paths| paths.iter().any(|path| path.starts_with(root)))
        .then_some(BranchOutcome::Unsaved)
}

fn failed(err: &GitError) -> BranchOutcome {
    BranchOutcome::Failed(message(err))
}

fn refs(runner: &Runner, busy: &BusyRoots, at: &StatusAt, modified: &[PathBuf]) -> BranchOutcome {
    let repo = match repo_at(runner, at) {
        Ok(Some(repo)) => repo,
        Ok(None) => return BranchOutcome::NotRepo,
        Err(err) => return failed(&err),
    };
    if let Some(refused) = refused(busy, &repo.root, Some(modified)) {
        return refused;
    }
    match runner.run(&repo.root, glyph_git::REFS_ARGS, None, MAX_REFS) {
        Ok(out) => BranchOutcome::Refs {
            root: repo.root,
            refs: glyph_git::parse_ref_list(&out),
        },
        Err(err) => failed(&err.into()),
    }
}

fn args(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

/// Whether the local branch `name` exists.
fn exists(runner: &Runner, root: &Path, name: &str) -> Result<bool, GitError> {
    let line = glyph_git::branch_exists_args(name);
    Ok(read_or_none(runner, root, &args(&line))?.is_some())
}

/// Why the local branch `name` cannot be made; `None` when it can.
fn name_refused(runner: &Runner, root: &Path, name: &str) -> Option<BranchOutcome> {
    if name.starts_with('-') {
        return Some(BranchOutcome::Invalid);
    }
    let line = glyph_git::check_branch_args(name);
    match runner.run(root, &line, None, MAX_REFS) {
        Ok(out) if glyph_git::valid_branch(name, &out) => {}
        Ok(_) | Err(RunError::Failed(_)) => return Some(BranchOutcome::Invalid),
        Err(err) => return Some(failed(&err.into())),
    }
    match exists(runner, root, name) {
        Ok(true) => Some(BranchOutcome::Exists(name.to_owned())),
        Ok(false) => None,
        Err(err) => Some(failed(&err)),
    }
}

/// Whether `HEAD` is on the branch `name`.
fn is_current(runner: &Runner, root: &Path, name: &str) -> Result<bool, GitError> {
    Ok(read_branch(runner, root)?.as_deref() == Some(name))
}

/// Where a switch to `to` goes: a remote branch with a local one of its
/// name switches to that, else to a new one tracking it.
fn target(runner: &Runner, root: &Path, to: &SwitchRef) -> Result<SwitchTo, GitError> {
    let (kind, name) = match to {
        SwitchRef::Ref { kind, name } => (*kind, name),
        SwitchRef::Commit(id) => return Ok(SwitchTo::Commit(id.clone())),
    };
    Ok(match kind {
        RefKind::Local | RefKind::Head => SwitchTo::Local(name.clone()),
        RefKind::Tag => SwitchTo::Detach(name.clone()),
        RefKind::Remote => {
            let remotes = read_or_none(runner, root, glyph_git::REMOTES_ARGS)?
                .map_or_default(|out| glyph_git::parse_remotes(&out));
            let names: Vec<&str> = remotes.iter().map(|remote| remote.name.as_str()).collect();
            let Some((remote, branch)) = glyph_git::split_remote(name, &names) else {
                return Err(GitError::Failed(format!("{name} names no branch")));
            };
            if exists(runner, root, branch)? {
                SwitchTo::Local(branch.to_owned())
            } else {
                SwitchTo::Track {
                    remote: remote.to_owned(),
                    branch: branch.to_owned(),
                }
            }
        }
    })
}

/// `git switch` to `to`; `done` names the outcome of a success.
fn run_switch(
    runner: &Runner,
    root: &Path,
    to: &SwitchTo,
    done: fn(String) -> BranchOutcome,
) -> BranchOutcome {
    match runner.write(root, &glyph_git::switch_args(to), None) {
        Ok(_) => done(to.name().to_owned()),
        Err(RunError::Failed(stderr)) => {
            let line = glyph_git::switch_error(&stderr);
            warn!(
                "git switch failed: {}",
                String::from_utf8_lossy(&stderr).trim_end()
            );
            if glyph_git::switch_blocked(&stderr) {
                BranchOutcome::Blocked
            } else {
                BranchOutcome::SwitchFailed(line)
            }
        }
        Err(err) => failed(&err.into()),
    }
}

fn switch(
    runner: &Runner,
    busy: &BusyRoots,
    root: &Path,
    to: &SwitchRef,
    modified: &[PathBuf],
) -> BranchOutcome {
    if let Some(refused) = refused(busy, root, Some(modified)) {
        return refused;
    }
    let to = match target(runner, root, to) {
        Ok(to) => to,
        Err(err) => return failed(&err),
    };
    if let SwitchTo::Local(name) = &to {
        match is_current(runner, root, name) {
            Ok(true) => return BranchOutcome::AlreadyOn(name.clone()),
            Ok(false) => {}
            Err(err) => return failed(&err),
        }
    }
    run_switch(runner, root, &to, BranchOutcome::Switched)
}

fn create(runner: &Runner, busy: &BusyRoots, at: &StatusAt, name: &str) -> BranchOutcome {
    let repo = match repo_at(runner, at) {
        Ok(Some(repo)) => repo,
        Ok(None) => return BranchOutcome::NotRepo,
        Err(err) => return failed(&err),
    };
    let root = &repo.root;
    if let Some(refused) = refused(busy, root, None) {
        return refused;
    }
    if let Some(refused) = name_refused(runner, root, name) {
        return refused;
    }
    run_switch(
        runner,
        root,
        &SwitchTo::Create(name.to_owned()),
        BranchOutcome::Created,
    )
}

fn change_branch(
    runner: &Runner,
    busy: &BusyRoots,
    root: &Path,
    change: BranchChange,
) -> BranchOutcome {
    if let Some(refused) = refused(busy, root, None) {
        return refused;
    }
    match change {
        BranchChange::Delete { name, unmerged } => {
            delete(runner, root, name, unmerged.as_ref()).unwrap_or_else(|err| failed(&err))
        }
        BranchChange::Rename { from, to } => rename(runner, root, from, to),
    }
}

/// The first line of a failed `git branch`, the whole logged.
fn branch_error(stderr: &[u8]) -> String {
    warn!(
        "git branch failed: {}",
        String::from_utf8_lossy(stderr).trim_end()
    );
    glyph_git::operation_error(stderr)
}

/// Deletes the local branch `name`; one that is not merged only while it
/// still points to `unmerged`.
fn delete(
    runner: &Runner,
    root: &Path,
    name: String,
    unmerged: Option<&ObjectId>,
) -> Result<BranchOutcome, GitError> {
    if is_current(runner, root, &name)? {
        return Ok(BranchOutcome::Current);
    }
    let line = glyph_git::branch_tip_args(&name);
    let Some(tip) = read_or_none(runner, root, &args(&line))?
        .as_deref()
        .and_then(glyph_git::parse_head)
    else {
        return Ok(BranchOutcome::Gone(name));
    };
    let line = glyph_git::delete_branch_args(&name, unmerged == Some(&tip));
    let stderr = match runner.write(root, &line, None) {
        Ok(_) => return Ok(BranchOutcome::Deleted { name, tip }),
        Err(RunError::Failed(stderr)) => stderr,
        Err(err) => return Err(err.into()),
    };
    if !glyph_git::delete_unmerged(&stderr) {
        return Ok(BranchOutcome::DeleteFailed(branch_error(&stderr)));
    }
    let out = runner.run(root, &glyph_git::lost_commits_args(&name), None, MAX_REFS)?;
    let lost = glyph_git::parse_lost_commits(&out)
        .ok_or_else(|| GitError::Failed("git rev-list gave unreadable output".to_owned()))?;
    Ok(BranchOutcome::Unmerged { name, tip, lost })
}

fn rename(runner: &Runner, root: &Path, from: String, to: String) -> BranchOutcome {
    match exists(runner, root, &from) {
        Ok(true) => {}
        Ok(false) => return BranchOutcome::Gone(from),
        Err(err) => return failed(&err),
    }
    if let Some(refused) = name_refused(runner, root, &to) {
        return refused;
    }
    match runner.write(root, &glyph_git::rename_branch_args(&from, &to), None) {
        Ok(_) => BranchOutcome::Renamed { from, to },
        Err(RunError::Failed(stderr)) => BranchOutcome::RenameFailed(branch_error(&stderr)),
        Err(err) => failed(&err.into()),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use glyph_core::Rope;
    use glyph_editor::RefEntry;

    use super::*;
    use crate::files::disk::{self, Disk};
    use crate::git::tests::{git, runner, write};
    use crate::test_dir::TestDir;

    /// A clone of a bare `origin` holding `main`, `feature/x` and the tag
    /// `v1`, with `a.txt` on each and `b.txt` only on `feature/x`.
    fn cloned(name: &str) -> (TestDir, PathBuf) {
        let dir = TestDir::new(name);
        let base = fs::canonicalize(dir.path()).unwrap_or_else(|err| panic!("{err}"));
        let origin = base.join("origin.git");
        fs::create_dir_all(&origin).unwrap_or_else(|err| panic!("{err}"));
        git(&origin, &["init", "-q", "--bare"]);
        let seed = base.join("seed");
        fs::create_dir_all(&seed).unwrap_or_else(|err| panic!("{err}"));
        git(&seed, &["init", "-q"]);
        write(&seed.join("a.txt"), "main\n");
        git(&seed, &["add", "a.txt"]);
        git(&seed, &["commit", "-qm", "first"]);
        git(&seed, &["tag", "-a", "v1", "-m", "v1"]);
        git(&seed, &["switch", "-q", "-c", "feature/x"]);
        write(&seed.join("a.txt"), "feature\n");
        write(&seed.join("b.txt"), "b\n");
        git(&seed, &["add", "a.txt", "b.txt"]);
        git(&seed, &["commit", "-qm", "feature"]);
        git(
            &seed,
            &["remote", "add", "origin", &origin.to_string_lossy()],
        );
        git(&seed, &["push", "-q", "--all", "origin"]);
        git(&seed, &["push", "-q", "--tags", "origin"]);
        git(
            &base,
            &[
                "clone",
                "-q",
                "-b",
                "main",
                &origin.to_string_lossy(),
                "mine",
            ],
        );
        (dir, base.join("mine"))
    }

    fn at(root: &Path) -> StatusAt {
        StatusAt {
            path: None,
            dir: root.to_path_buf(),
        }
    }

    fn to(kind: RefKind, name: &str) -> SwitchRef {
        SwitchRef::Ref {
            kind,
            name: name.to_owned(),
        }
    }

    fn branch(root: &Path) -> String {
        git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
            .trim_end()
            .to_owned()
    }

    fn names(outcome: &BranchOutcome) -> Vec<(RefKind, String, bool)> {
        match outcome {
            BranchOutcome::Refs { refs, .. } => refs
                .iter()
                .map(|r: &RefEntry| (r.kind, r.name.clone(), r.current))
                .collect(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_refs_are_read_for_the_picker() {
        let (_dir, root) = cloned("branch-refs");
        let busy = BusyRoots::default();
        let outcome = refs(&runner(), &busy, &at(&root), &[]);
        let mut found = names(&outcome);
        found.sort_by(|a, b| a.1.cmp(&b.1));
        assert_eq!(
            found,
            [
                (RefKind::Local, "main".to_owned(), true),
                (RefKind::Remote, "origin/feature/x".to_owned(), false),
                (RefKind::Remote, "origin/main".to_owned(), false),
                (RefKind::Tag, "v1".to_owned(), false),
            ]
        );
        let outside = TestDir::new("branch-outside");
        assert_eq!(
            refs(&runner(), &busy, &at(outside.path()), &[]),
            BranchOutcome::NotRepo
        );
    }

    #[test]
    fn a_remote_branch_is_tracked_then_switched_to_by_its_local_name() {
        let (_dir, root) = cloned("branch-remote");
        let (runner, busy) = (runner().untimed(), BusyRoots::default());
        assert_eq!(
            switch(
                &runner,
                &busy,
                &root,
                &to(RefKind::Remote, "origin/feature/x"),
                &[]
            ),
            BranchOutcome::Switched("feature/x".to_owned())
        );
        assert_eq!(branch(&root), "feature/x");
        assert_eq!(
            git(
                &root,
                &["rev-parse", "--abbrev-ref", "feature/x@{upstream}"]
            )
            .trim_end(),
            "origin/feature/x"
        );
        assert_eq!(
            fs::read_to_string(root.join("a.txt")).unwrap_or_default(),
            "feature\n"
        );
        assert_eq!(
            switch(&runner, &busy, &root, &to(RefKind::Local, "main"), &[]),
            BranchOutcome::Switched("main".to_owned())
        );
        assert_eq!(
            switch(
                &runner,
                &busy,
                &root,
                &to(RefKind::Remote, "origin/feature/x"),
                &[]
            ),
            BranchOutcome::Switched("feature/x".to_owned())
        );
        assert_eq!(branch(&root), "feature/x");
    }

    #[test]
    fn a_branch_named_like_an_option_is_switched_to() {
        let (_dir, root) = cloned("branch-dash");
        git(&root, &["update-ref", "refs/heads/-f", "HEAD"]);
        assert_eq!(
            switch(
                &runner().untimed(),
                &BusyRoots::default(),
                &root,
                &to(RefKind::Local, "-f"),
                &[]
            ),
            BranchOutcome::Switched("-f".to_owned())
        );
        assert_eq!(
            git(&root, &["symbolic-ref", "HEAD"]).trim_end(),
            "refs/heads/-f"
        );
    }

    #[test]
    fn a_tag_of_the_same_name_does_not_hide_the_current_branch() {
        let (_dir, root) = cloned("branch-tag");
        git(&root, &["tag", "main"]);
        let head = crate::git::read_head(&runner(), &root).unwrap_or_else(|err| panic!("{err:?}"));
        assert_eq!(head, Some(glyph_git::Head::Branch("main".to_owned())));
        assert_eq!(
            switch(
                &runner().untimed(),
                &BusyRoots::default(),
                &root,
                &to(RefKind::Local, "main"),
                &[]
            ),
            BranchOutcome::AlreadyOn("main".to_owned())
        );
    }

    #[test]
    fn a_tag_is_switched_to_detached() {
        let (_dir, root) = cloned("branch-tag");
        let (runner, busy) = (runner().untimed(), BusyRoots::default());
        assert_eq!(
            switch(&runner, &busy, &root, &to(RefKind::Tag, "v1"), &[]),
            BranchOutcome::Switched("v1".to_owned())
        );
        assert_eq!(branch(&root), "HEAD");
        assert_eq!(
            crate::git::read_head(&runner, &root)
                .ok()
                .flatten()
                .map(|head| head.label().len()),
            Some(9)
        );
    }

    #[test]
    fn a_commit_is_switched_to_detached() {
        let (_dir, root) = cloned("branch-commit");
        let (runner, busy) = (runner().untimed(), BusyRoots::default());
        let first = git(&root, &["rev-parse", "v1^{commit}"])
            .trim_end()
            .to_owned();
        let id = glyph_git::ObjectId::parse(&first).unwrap_or_else(|| panic!("{first}"));
        assert_eq!(
            switch(&runner, &busy, &root, &SwitchRef::Commit(id), &[]),
            BranchOutcome::Switched(first[..7].to_owned())
        );
        assert_eq!(branch(&root), "HEAD");
        assert_eq!(git(&root, &["rev-parse", "HEAD"]).trim_end(), first);
    }

    #[test]
    fn the_remote_of_the_current_branch_is_already_on_it() {
        let (_dir, root) = cloned("branch-already");
        let (runner, busy) = (runner().untimed(), BusyRoots::default());
        assert_eq!(
            switch(
                &runner,
                &busy,
                &root,
                &to(RefKind::Remote, "origin/main"),
                &[]
            ),
            BranchOutcome::AlreadyOn("main".to_owned())
        );
        assert_eq!(branch(&root), "main");
    }

    #[test]
    fn local_changes_in_the_way_block_the_switch() {
        let (_dir, root) = cloned("branch-blocked");
        let (runner, busy) = (runner().untimed(), BusyRoots::default());
        write(&root.join("a.txt"), "edited\n");
        assert_eq!(
            switch(
                &runner,
                &busy,
                &root,
                &to(RefKind::Remote, "origin/feature/x"),
                &[]
            ),
            BranchOutcome::Blocked
        );
        assert_eq!(branch(&root), "main");
    }

    #[test]
    fn unsaved_documents_and_a_running_sync_refuse() {
        let (_dir, root) = cloned("branch-refused");
        let (runner, busy) = (runner().untimed(), BusyRoots::default());
        let modified = [root.join("a.txt")];
        assert_eq!(
            refs(&runner, &busy, &at(&root), &modified),
            BranchOutcome::Unsaved
        );
        assert_eq!(
            switch(&runner, &busy, &root, &to(RefKind::Tag, "v1"), &modified),
            BranchOutcome::Unsaved
        );
        let elsewhere = [PathBuf::from("/elsewhere/a.txt")];
        assert!(matches!(
            refs(&runner, &busy, &at(&root), &elsewhere),
            BranchOutcome::Refs { .. }
        ));
        busy.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(root.clone(), glyph_git::SyncCommand::Pull);
        assert_eq!(
            switch(&runner, &busy, &root, &to(RefKind::Tag, "v1"), &[]),
            BranchOutcome::Busy(glyph_git::SyncCommand::Pull)
        );
        assert_eq!(
            create(&runner, &busy, &at(&root), "new"),
            BranchOutcome::Busy(glyph_git::SyncCommand::Pull)
        );
        assert_eq!(branch(&root), "main");
    }

    #[test]
    fn create_checks_the_name_and_keeps_local_changes() {
        let (_dir, root) = cloned("branch-create");
        let (runner, busy) = (runner().untimed(), BusyRoots::default());
        write(&root.join("a.txt"), "edited\n");
        for bad in ["a..b", "-x", "@{-1}", "a b", "x.lock"] {
            assert_eq!(
                create(&runner, &busy, &at(&root), bad),
                BranchOutcome::Invalid,
                "{bad}"
            );
        }
        assert_eq!(
            create(&runner, &busy, &at(&root), "main"),
            BranchOutcome::Exists("main".to_owned())
        );
        assert_eq!(
            create(&runner, &busy, &at(&root), "topic/new"),
            BranchOutcome::Created("topic/new".to_owned())
        );
        assert_eq!(branch(&root), "topic/new");
        assert_eq!(
            fs::read_to_string(root.join("a.txt")).unwrap_or_default(),
            "edited\n"
        );
    }

    fn delete_named(root: &Path, name: &str, unmerged: Option<ObjectId>) -> BranchOutcome {
        let change = BranchChange::Delete {
            name: name.to_owned(),
            unmerged,
        };
        change_branch(&runner().untimed(), &BusyRoots::default(), root, change)
    }

    fn rename_to(root: &Path, from: &str, to: &str) -> BranchOutcome {
        let change = BranchChange::Rename {
            from: from.to_owned(),
            to: to.to_owned(),
        };
        change_branch(&runner().untimed(), &BusyRoots::default(), root, change)
    }

    fn tip(root: &Path, name: &str) -> ObjectId {
        let out = git(root, &["rev-parse", name]);
        ObjectId::parse(out.trim_end()).unwrap_or_else(|| panic!("{out}"))
    }

    fn commit(root: &Path, text: &str) {
        write(&root.join("a.txt"), text);
        git(root, &["commit", "-qam", text]);
    }

    #[test]
    fn a_merged_branch_is_deleted_and_the_current_or_a_gone_one_refused() {
        let (_dir, root) = cloned("branch-delete");
        git(&root, &["branch", "old"]);
        let id = tip(&root, "old");
        assert_eq!(
            delete_named(&root, "old", None),
            BranchOutcome::Deleted {
                name: "old".to_owned(),
                tip: id,
            }
        );
        assert_eq!(
            delete_named(&root, "old", None),
            BranchOutcome::Gone("old".to_owned())
        );
        assert_eq!(delete_named(&root, "main", None), BranchOutcome::Current);
        assert_eq!(branch(&root), "main");
    }

    #[test]
    fn an_unmerged_branch_is_deleted_only_at_the_commit_confirmed() {
        let (_dir, root) = cloned("branch-unmerged");
        git(&root, &["switch", "-q", "-c", "topic"]);
        commit(&root, "one");
        commit(&root, "two");
        write(&root.join("a.txt"), "stashed");
        git(&root, &["stash", "-q"]);
        git(&root, &["switch", "-q", "main"]);
        let old = tip(&root, "topic");
        let unmerged = |tip: &ObjectId, lost| BranchOutcome::Unmerged {
            name: "topic".to_owned(),
            tip: tip.clone(),
            lost,
        };
        assert_eq!(delete_named(&root, "topic", None), unmerged(&old, 2));
        git(&root, &["branch", "keeps-one", "topic~1"]);
        assert_eq!(delete_named(&root, "topic", None), unmerged(&old, 1));
        git(&root, &["tag", "keeps-all", "topic"]);
        assert_eq!(delete_named(&root, "topic", None), unmerged(&old, 0));

        git(&root, &["switch", "-q", "topic"]);
        commit(&root, "three");
        git(&root, &["switch", "-q", "main"]);
        let new = tip(&root, "topic");
        assert_eq!(delete_named(&root, "topic", Some(old)), unmerged(&new, 1));
        assert_eq!(
            delete_named(&root, "topic", Some(new.clone())),
            BranchOutcome::Deleted {
                name: "topic".to_owned(),
                tip: new,
            }
        );
    }

    #[test]
    fn a_branch_of_another_worktree_is_kept() {
        let (dir, root) = cloned("branch-worktree");
        let other = dir.path().join("other");
        git(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "wt",
                &other.to_string_lossy(),
            ],
        );
        let outcome = delete_named(&root, "wt", None);
        assert!(
            matches!(&outcome, BranchOutcome::DeleteFailed(line) if line.contains("wt")),
            "{outcome:?}"
        );
        assert!(git(&root, &["branch", "--list", "wt"]).contains("wt"));
    }

    #[test]
    fn rename_takes_the_current_and_other_branches_and_checks_the_name() {
        let (_dir, root) = cloned("branch-rename");
        git(&root, &["branch", "old"]);
        let renamed = |from: &str, to: &str| BranchOutcome::Renamed {
            from: from.to_owned(),
            to: to.to_owned(),
        };
        assert_eq!(rename_to(&root, "old", "new/er"), renamed("old", "new/er"));
        for bad in ["a..b", "-x", "@{-1}", "a b"] {
            assert_eq!(
                rename_to(&root, "main", bad),
                BranchOutcome::Invalid,
                "{bad}"
            );
        }
        assert_eq!(
            rename_to(&root, "main", "new/er"),
            BranchOutcome::Exists("new/er".to_owned())
        );
        assert_eq!(
            rename_to(&root, "old", "x"),
            BranchOutcome::Gone("old".to_owned())
        );
        assert!(matches!(
            rename_to(&root, "main", "new/er/still"),
            BranchOutcome::RenameFailed(_)
        ));
        assert_eq!(rename_to(&root, "main", "trunk"), renamed("main", "trunk"));
        assert_eq!(branch(&root), "trunk");
        assert_eq!(
            git(&root, &["rev-parse", "--abbrev-ref", "trunk@{upstream}"]).trim_end(),
            "origin/main"
        );
    }

    #[test]
    fn a_running_sync_refuses_a_delete() {
        let (_dir, root) = cloned("branch-change-busy");
        let busy = BusyRoots::default();
        busy.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(root.clone(), glyph_git::SyncCommand::Pull);
        let change = BranchChange::Delete {
            name: "main".to_owned(),
            unmerged: None,
        };
        assert_eq!(
            change_branch(&runner(), &busy, &root, change),
            BranchOutcome::Busy(glyph_git::SyncCommand::Pull)
        );
    }

    #[test]
    fn the_files_of_the_other_branch_reload_and_gone_ones_show_deleted() {
        let (_dir, root) = cloned("branch-reload");
        let (runner, busy) = (runner().untimed(), BusyRoots::default());
        assert!(matches!(
            switch(
                &runner,
                &busy,
                &root,
                &to(RefKind::Remote, "origin/feature/x"),
                &[]
            ),
            BranchOutcome::Switched(_)
        ));
        let mut editor = Editor::with_builtin_commands();
        let open = |editor: &mut Editor, file: &str| {
            let path = root.join(file);
            let text = fs::read_to_string(&path).unwrap_or_default();
            editor.open_document(Rope::from_str(&text), Some(path))
        };
        let a = open(&mut editor, "a.txt");
        let b = open(&mut editor, "b.txt");
        assert_eq!(
            switch(&runner, &busy, &root, &to(RefKind::Local, "main"), &[]),
            BranchOutcome::Switched("main".to_owned())
        );
        let mut disk = Disk::default();
        // Opened without the disk: any stamp makes the check compare them.
        for id in [a, b] {
            disk.set_stamp(
                id,
                Some(crate::files::file::Stamp::of(
                    &fs::metadata(&root).unwrap_or_else(|err| panic!("{err}")),
                )),
            );
        }
        let checks = disk.checks(&editor);
        disk.checked(&mut editor, disk::check(checks));
        let text = |id| {
            editor
                .document(id)
                .map_or_default(|doc| doc.text().to_string())
        };
        assert_eq!(text(a), "main\n");
        assert_eq!(text(b), "b\n");
        let modified = |id| {
            editor
                .document(id)
                .is_ok_and(glyph_editor::Document::is_modified)
        };
        assert!(!modified(a));
        assert!(
            modified(b),
            "a document whose file is gone reads as modified"
        );
    }
}
