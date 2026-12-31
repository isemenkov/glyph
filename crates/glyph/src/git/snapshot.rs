//! The states of a project saved for a conversation: git trees in a folder
//! of Glyph's own, so that the repository is only read. The folder also
//! holds what is kept of the conversation, with which it outlives Glyph.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, FileTimes};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ::log::warn;
use glyph_editor::{CommitFile, CommitText, ObjectId, ReviewAsk, ReviewFile, ReviewList, Snapshot};
use glyph_git::{CHECK_ARGS, Check, Repo};

use super::commit_files::{read_commit_file, read_commit_files};
use super::{GitError, MAX_ANSWER, MAX_STDERR, RunError, Runner, discover_in, message, relative};
use crate::paths::create_private_dir;
use crate::session::write_atomic;
use crate::workers;

/// How long saving a state may take; a prompt waits for it.
const LIMIT: Duration = Duration::from_secs(10);
/// Untracked files past this are left out, a build's output more often
/// than text.
const LARGE: u64 = 10 * 1024 * 1024;
const LOCK: &str = "lock";
/// What is kept of the conversation; a folder without it goes.
const RECORD: &str = "conversation.json";
/// How long what is kept of a conversation nobody uses stays.
const KEPT: Duration = Duration::from_hours(30 * 24);
const NO_REPOSITORY: &str = "it is not in a git repository";

/// The folder of one conversation's states, deleted when dropped unless
/// something of the conversation is kept in it. Its lock is held as long,
/// which tells it from one no Glyph uses.
#[derive(Debug)]
struct Folder {
    path: PathBuf,
    /// Numbers the indexes of calls that run at once.
    indexes: AtomicU64,
    _lock: File,
}

impl Drop for Folder {
    fn drop(&mut self) {
        if self.path.join(RECORD).exists() {
            return;
        }
        if let Err(err) = fs::remove_dir_all(&self.path) {
            warn!("cannot delete {}: {err}", self.path.display());
        }
    }
}

impl Folder {
    /// A new folder in `parent`; the ones left there without an owner and
    /// with nothing kept, or nothing used for long, are deleted.
    fn new(parent: &Path) -> io::Result<Self> {
        create_private_dir(parent)?;
        let all = File::create(parent.join(LOCK))?;
        all.lock()?;
        let left = left_behind(parent);
        let folder = Self::create(parent);
        drop(all);
        if !left.is_empty() {
            let deleted = workers::detached(move || {
                for (path, _lock) in left {
                    fs::remove_dir_all(path).ok();
                }
            });
            if let Err(message) = deleted {
                warn!("{message}");
            }
        }
        folder
    }

    fn create(parent: &Path) -> io::Result<Self> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let path = parent.join(format!("{}-{}", now.as_nanos(), std::process::id()));
        create_private_dir(&path)?;
        let lock = File::create(path.join(LOCK))?;
        lock.try_lock()?;
        Ok(Self {
            path,
            indexes: AtomicU64::new(0),
            _lock: lock,
        })
    }
}

/// The folders in `parent` to delete, whose lock is free, with the lock.
fn left_behind(parent: &Path) -> Vec<(PathBuf, File)> {
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let path = entry.path();
            if is_kept(&path) {
                return None;
            }
            let lock = File::create(path.join(LOCK)).ok()?;
            lock.try_lock().ok()?;
            Some((path, lock))
        })
        .collect()
}

/// Whether what the folder keeps of a conversation is still wanted.
fn is_kept(folder: &Path) -> bool {
    match fs::metadata(folder.join(RECORD)).and_then(|meta| meta.modified()) {
        Ok(at) => at.elapsed().is_ok_and(|age| age < KEPT) || at > SystemTime::now(),
        Err(err) => err.kind() != io::ErrorKind::NotFound,
    }
}

/// What the folders in `parent` keep, each with the folder's name.
pub(crate) fn kept(parent: &Path) -> Vec<(String, Vec<u8>)> {
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let record = fs::read(entry.path().join(RECORD)).ok()?;
            Some((name, record))
        })
        .collect()
}

/// An index of the store, deleted when dropped.
struct Index(PathBuf);

impl Drop for Index {
    fn drop(&mut self) {
        fs::remove_file(&self.0).ok();
        let mut lock = self.0.clone().into_os_string();
        lock.push(".lock");
        fs::remove_file(lock).ok();
    }
}

/// The states of one conversation. The folder is made for the first one.
#[derive(Debug, Clone)]
pub(crate) struct Store {
    parent: Option<PathBuf>,
    runner: Runner,
    folder: Arc<Mutex<Option<Arc<Folder>>>>,
}

/// A call's place: the repository, the folder and a runner that writes
/// objects into it and reads those of both.
struct At {
    repo: Repo,
    folder: Arc<Folder>,
    runner: Runner,
    until: Instant,
}

impl At {
    fn runner(&self) -> Runner {
        self.runner
            .with_timeout(self.until.saturating_duration_since(Instant::now()))
    }

    /// An index file of its own and the runner that uses it.
    fn index(&self) -> (Index, Runner) {
        let number = self.folder.indexes.fetch_add(1, Ordering::Relaxed);
        let path = self.folder.path.join(format!("index-{number}"));
        let runner = self
            .runner
            .with_env([(glyph_git::INDEX_VAR, path.clone().into_os_string())]);
        (Index(path), runner)
    }

    fn left(&self, runner: &Runner) -> Runner {
        runner.with_timeout(self.until.saturating_duration_since(Instant::now()))
    }

    fn write_tree(&self, runner: &Runner) -> Result<ObjectId, String> {
        let out = self
            .left(runner)
            .run(
                &self.repo.root,
                glyph_git::WRITE_TREE_ARGS,
                None,
                MAX_ANSWER,
            )
            .map_err(failed)?;
        id(&out)
    }

    fn take(&self) -> Result<Snapshot, String> {
        let root = &self.repo.root;
        let (index, runner) = self.index();
        copy_index(&self.repo.git_dir.join("index"), &index.0)
            .map_err(|err| format!("cannot copy the index: {err}"))?;
        let out = self
            .left(&runner)
            .run(root, glyph_git::UNTRACKED_ARGS, None, MAX_ANSWER)
            .map_err(failed)?;
        if out.len() > MAX_ANSWER {
            return Err("it has too many untracked files".to_owned());
        }
        let large: Vec<PathBuf> = glyph_git::parse_untracked(&out)
            .into_iter()
            .filter(|path| {
                fs::symlink_metadata(root.join(path))
                    .is_ok_and(|meta| meta.is_file() && meta.len() > LARGE)
            })
            .collect();
        let added = self.left(&runner).run_input(
            glyph_git::GLOB_ENV,
            root,
            &glyph_git::add_args(&self.folder.path.join("lfs")),
            glyph_git::add_pathspecs(&large),
        );
        let unread = match added {
            Ok(_) => Vec::new(),
            Err(RunError::Failed(stderr)) if stderr.len() as u64 >= MAX_STDERR => {
                return Err("too many of its files cannot be read".to_owned());
            }
            Err(RunError::Failed(stderr)) => glyph_git::skipped(&stderr)?
                .into_iter()
                .map(PathBuf::from)
                .collect(),
            Err(err) => return Err(failed(err)),
        };
        Ok(Snapshot {
            tree: self.write_tree(&runner)?,
            large,
            unread,
        })
    }

    /// The tree of `HEAD`, the empty one before the first commit.
    fn head(&self) -> Result<ObjectId, String> {
        let root = &self.repo.root;
        let head = self
            .runner()
            .run(root, glyph_git::HEAD_TREE_ARGS, None, MAX_ANSWER);
        let out = match head {
            Err(RunError::Failed(_)) => self
                .runner()
                .run(
                    root,
                    glyph_git::EMPTY_TREE_ARGS,
                    Some(Vec::new()),
                    MAX_ANSWER,
                )
                .map_err(failed)?,
            other => other.map_err(failed)?,
        };
        id(&out)
    }

    fn differ(
        &self,
        from: &ObjectId,
        to: &ObjectId,
    ) -> Result<Vec<glyph_git::ChangedFile>, String> {
        read_commit_files(&self.runner(), &self.repo.root, to, Some(from))
    }
}

fn id(out: &[u8]) -> Result<ObjectId, String> {
    std::str::from_utf8(out)
        .ok()
        .and_then(|hex| ObjectId::parse(hex.trim_end()))
        .ok_or_else(|| "git gave unreadable output".to_owned())
}

fn failed(err: RunError) -> String {
    message(&GitError::from(err))
}

/// Copies the index with its time, by which git tells files that may have
/// changed right after it was written. The time is read first: an index
/// written meanwhile then only has more files compared.
fn copy_index(from: &Path, to: &Path) -> io::Result<()> {
    let modified = match fs::metadata(from) {
        Ok(meta) => meta.modified()?,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };
    fs::write(to, fs::read(from)?)?;
    File::options()
        .write(true)
        .open(to)?
        .set_times(FileTimes::new().set_modified(modified))
}

impl Store {
    /// `parent` is the folder of every conversation's states.
    pub(crate) fn new(parent: Option<PathBuf>, runner: Runner) -> Self {
        Self {
            parent,
            runner,
            folder: Arc::default(),
        }
    }

    /// Takes the folder `name` a conversation was kept in; what it keeps.
    pub(crate) fn reopen(&self, name: &str) -> Result<Vec<u8>, String> {
        let parent = self.parent.as_ref().ok_or("there is no state directory")?;
        if Path::new(name).file_name() != Some(name.as_ref()) {
            return Err("it is not the name of a folder".to_owned());
        }
        let path = parent.join(name);
        let open = || {
            let all = File::create(parent.join(LOCK))?;
            all.lock()?;
            let record = fs::read(path.join(RECORD))?;
            let lock = File::create(path.join(LOCK))?;
            Ok::<_, io::Error>((record, lock))
        };
        let (record, lock) = open().map_err(|err| format!("{}: {err}", path.display()))?;
        lock.try_lock()
            .map_err(|_| "this conversation is open in another Glyph".to_owned())?;
        *self.folder.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(Folder {
            path,
            indexes: AtomicU64::new(0),
            _lock: lock,
        }));
        Ok(record)
    }

    /// Keeps `record` of the conversation in its folder.
    pub(crate) fn keep(&self, record: &[u8]) -> Result<(), String> {
        let folder = self.folder()?;
        let file = folder.path.join(RECORD);
        write_atomic(&file, record).map_err(|err| format!("{}: {err}", file.display()))
    }

    fn folder(&self) -> Result<Arc<Folder>, String> {
        let mut folder = self.folder.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(folder) = &*folder {
            return Ok(Arc::clone(folder));
        }
        let parent = self.parent.as_ref().ok_or("there is no state directory")?;
        let new = Folder::new(parent)
            .map_err(|err| format!("cannot write to {}: {err}", parent.display()))?;
        Ok(Arc::clone(folder.insert(Arc::new(new))))
    }

    fn at(&self, root: &Path) -> Result<At, String> {
        let until = Instant::now() + LIMIT;
        let repo = discover_in(&self.runner, root)
            .map_err(|err| message(&err))?
            .ok_or(NO_REPOSITORY)?;
        let folder = self.folder()?;
        let objects = folder.path.join("objects");
        create_private_dir(&objects)
            .map_err(|err| format!("cannot write to {}: {err}", objects.display()))?;
        let others = glyph_git::alternate(&repo.common_dir.join("objects"));
        let runner = self.runner.with_env([
            (glyph_git::OBJECTS_VAR, objects.into_os_string()),
            (glyph_git::ALTERNATES_VAR, others),
        ]);
        Ok(At {
            repo,
            folder,
            runner,
            until,
        })
    }

    /// Saves the files of the repository holding `root` as they are.
    pub(crate) fn take(&self, root: &Path) -> Result<Snapshot, String> {
        self.at(root)?.take()
    }

    /// The files that differ between two states; from `HEAD` when the first
    /// one is lost.
    pub(crate) fn review(&self, ask: ReviewAsk) -> Result<ReviewList, String> {
        let at = self.at(&ask.root)?;
        let mut kept = None;
        if let Some(to) = ask.to
            && let Ok(files) = at.differ(&ask.from, &to.tree)
        {
            kept = Some((to, files));
        }
        let (from, lost, to, mut files) = if let Some((to, files)) = kept {
            (ask.from, false, to, files)
        } else {
            let to = at.take()?;
            match at.differ(&ask.from, &to.tree) {
                Ok(files) => (ask.from, false, to, files),
                Err(why) => {
                    warn!("the saved state cannot be compared: {why}");
                    let head = at.head()?;
                    let files = at.differ(&head, &to.tree)?;
                    (head, true, to, files)
                }
            }
        };
        files.retain(|file| {
            let left_out = |path: &PathBuf| file.path.starts_with(path);
            !to.large.iter().any(left_out) && !to.unread.iter().any(left_out)
        });
        let partly = if from == ask.reviewed {
            BTreeSet::new()
        } else {
            match at.differ(&ask.reviewed, &from) {
                Ok(before) => {
                    let touched: BTreeSet<PathBuf> = before
                        .into_iter()
                        .flat_map(|file| [Some(file.path), file.old])
                        .flatten()
                        .collect();
                    files
                        .iter()
                        .filter(|file| {
                            touched.contains(&file.path)
                                || file.old.as_ref().is_some_and(|old| touched.contains(old))
                        })
                        .map(|file| file.path.clone())
                        .collect()
                }
                Err(_) => files.iter().map(|file| file.path.clone()).collect(),
            }
        };
        let names: BTreeMap<PathBuf, PathBuf> = ask
            .edited
            .into_iter()
            .filter_map(|path| {
                let name = relative(&at.repo, &path)
                    .or_else(|| Some(path.strip_prefix(&at.repo.root).ok()?.to_path_buf()))?;
                Some((path, name))
            })
            .collect();
        Ok(ReviewList {
            root: at.repo.root,
            from,
            lost,
            to,
            files,
            partly,
            names,
        })
    }

    /// What `file` held at both ends of its review.
    pub(crate) fn read(&self, file: &ReviewFile) -> Result<CommitText, String> {
        let at = self.at(&file.root)?;
        let before = file
            .file
            .before
            .as_ref()
            .and_then(|side| side.blob.as_ref());
        if let Some(before) = before {
            let out = at
                .runner()
                .run(
                    &file.root,
                    CHECK_ARGS,
                    Some(glyph_git::oid_line(before)),
                    MAX_ANSWER,
                )
                .map_err(failed)?;
            let check = glyph_git::parse_check(&out, 1).unwrap_or_default();
            if matches!(check.first(), None | Some(Check::Missing)) {
                return Err("its saved text cannot be read".to_owned());
            }
        }
        read_commit_file(
            &at.runner(),
            &CommitFile {
                root: file.root.clone(),
                id: file.to.clone(),
                parent: Some(file.from.clone()),
                file: file.file.clone(),
            },
        )
    }

    /// Saves `tree` with the files of `files` as the states beside them
    /// hold them.
    pub(crate) fn mark(
        &self,
        root: &Path,
        tree: &ObjectId,
        files: &[(ObjectId, Vec<PathBuf>)],
    ) -> Result<ObjectId, String> {
        let at = self.at(root)?;
        let root = &at.repo.root;
        let (_index, runner) = at.index();
        at.left(&runner)
            .run(root, &glyph_git::read_tree_args(tree), None, MAX_ANSWER)
            .map_err(failed)?;
        for (from, paths) in files {
            let out = at
                .left(&runner)
                .run(
                    root,
                    &glyph_git::tree_entries_args(from, paths),
                    None,
                    MAX_ANSWER,
                )
                .map_err(failed)?;
            let entries =
                glyph_git::parse_tree_entries(&out).ok_or("git ls-tree gave unreadable output")?;
            at.left(&runner)
                .write(
                    root,
                    glyph_git::INDEX_INFO_ARGS,
                    Some(glyph_git::index_info(tree, paths, &entries)),
                )
                .map_err(failed)?;
        }
        at.write_tree(&runner)
    }
}

#[cfg(test)]
mod tests;
