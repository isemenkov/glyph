use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;
use crate::git::tests::{git, repo_dir, runner, write};
use crate::test_dir::TestDir;

fn store(dir: &TestDir) -> Store {
    Store::new(Some(dir.path().join("states")), runner())
}

fn take(store: &Store, root: &Path) -> Snapshot {
    store.take(root).unwrap_or_else(|err| panic!("{err}"))
}

fn ask(root: &Path, from: &Snapshot) -> ReviewAsk {
    ReviewAsk {
        seq: 1,
        root: root.to_path_buf(),
        from: from.tree.clone(),
        to: None,
        reviewed: from.tree.clone(),
        edited: Vec::new(),
    }
}

fn review(store: &Store, ask: ReviewAsk) -> ReviewList {
    store.review(ask).unwrap_or_else(|err| panic!("{err}"))
}

/// The changes since `from`, as `M a.txt` and `R old -> new`.
fn since(store: &Store, root: &Path, from: &Snapshot) -> Vec<String> {
    names(&review(store, ask(root, from)))
}

fn names(list: &ReviewList) -> Vec<String> {
    list.files
        .iter()
        .map(|file| {
            let letter = file.change.letter();
            match &file.old {
                Some(old) => format!("{letter} {} -> {}", old.display(), file.path.display()),
                None => format!("{letter} {}", file.path.display()),
            }
        })
        .collect()
}

fn file(list: &ReviewList, path: &str) -> glyph_git::ChangedFile {
    list.files
        .iter()
        .find(|file| file.path == Path::new(path))
        .unwrap_or_else(|| panic!("{path} is not in {:?}", names(list)))
        .clone()
}

fn mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .unwrap_or_else(|err| panic!("{err}"));
}

/// Every file below `dir` with its bytes and time.
fn held(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    let mut held = BTreeMap::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).unwrap_or_else(|err| panic!("{err}")) {
            let path = entry.unwrap_or_else(|err| panic!("{err}")).path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let time = fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .unwrap_or_else(|err| panic!("{err}"));
            let bytes = fs::read(&path).unwrap_or_else(|err| panic!("{err}"));
            held.insert(path, (bytes, time));
        }
    }
    held
}

/// The files in the git dir of `root` that differ from `before`. git sets
/// the time of an object or a shared index it uses, so that `git gc` keeps
/// it; of those only the bytes count.
fn touched(root: &Path, before: &BTreeMap<PathBuf, (Vec<u8>, SystemTime)>) -> Vec<PathBuf> {
    let now = held(&root.join(".git"));
    let paths: BTreeSet<&PathBuf> = now.keys().chain(before.keys()).collect();
    paths
        .into_iter()
        .filter(|path| {
            let (now, before) = (now.get(*path), before.get(*path));
            let name = path.to_string_lossy();
            if name.contains("/.git/objects/") || name.contains("/.git/sharedindex.") {
                now.map(|(bytes, _)| bytes) != before.map(|(bytes, _)| bytes)
            } else {
                now != before
            }
        })
        .cloned()
        .collect()
}

fn text(rope: Option<glyph_core::Rope>) -> Option<String> {
    rope.map(|rope| rope.to_string())
}

#[test]
fn every_kind_of_change_is_listed_and_the_repository_stays_as_it_was() {
    let (dir, root) = repo_dir("snapshot-kinds");
    let lines = "a line\n".repeat(40);
    write(&root.join("moved.txt"), &lines);
    write(&root.join("gone.txt"), "gone\n");
    write(&root.join("run.sh"), "echo\n");
    write(&root.join(".gitignore"), "ignored\n");
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "second"]);
    write(&root.join("staged.txt"), "staged\n");
    git(&root, &["add", "staged.txt"]);
    write(&root.join("untracked.txt"), "one\n");
    let before = held(&root.join(".git"));
    let store = store(&dir);
    let from = take(&store, &root);
    write(&root.join("a.txt"), "one\n2\n");
    write(&root.join("new/b.txt"), "new\n");
    write(&root.join("untracked.txt"), "two\n");
    write(&root.join("ignored"), "x\n");
    fs::rename(root.join("moved.txt"), root.join("to.txt")).unwrap_or_else(|err| panic!("{err}"));
    fs::remove_file(root.join("gone.txt")).unwrap_or_else(|err| panic!("{err}"));
    mode(&root.join("run.sh"), 0o755);
    symlink("a.txt", root.join("link")).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        since(&store, &root, &from),
        [
            "M a.txt",
            "D gone.txt",
            "A link",
            "A new/b.txt",
            "M run.sh",
            "R moved.txt -> to.txt",
            "M untracked.txt",
        ]
    );
    assert_eq!(touched(&root, &before), Vec::<PathBuf>::new());
}

#[test]
fn a_commit_and_a_branch_switch_in_between_change_nothing() {
    let (dir, root) = repo_dir("snapshot-switch");
    let store = store(&dir);
    let from = take(&store, &root);
    write(&root.join("a.txt"), "one\n2\n");
    git(&root, &["commit", "-qam", "agent"]);
    assert_eq!(since(&store, &root, &from), ["M a.txt"]);
    git(&root, &["switch", "-qc", "other"]);
    write(&root.join("c.txt"), "c\n");
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "third"]);
    assert_eq!(since(&store, &root, &from), ["M a.txt", "A c.txt"]);
    git(&root, &["switch", "-q", "--detach", "main~1"]);
    assert_eq!(since(&store, &root, &from), Vec::<String>::new());
}

#[test]
fn marked_files_leave_the_review_and_later_edits_come_back() {
    let (dir, root) = repo_dir("snapshot-mark");
    write(
        &root.join("old.txt"),
        "a long enough line to be found again\n",
    );
    write(&root.join("b.txt"), "b\n");
    let store = store(&dir);
    let from = take(&store, &root);
    write(&root.join("a.txt"), "one\n2\n");
    write(&root.join("b.txt"), "b2\n");
    fs::rename(root.join("old.txt"), root.join("new.txt")).unwrap_or_else(|err| panic!("{err}"));
    let shown = review(&store, ask(&root, &from));
    write(&root.join("a.txt"), "one\n2\n3\n");
    let paths = ["a.txt", "new.txt", "old.txt"].map(PathBuf::from).to_vec();
    let marked = store
        .mark(&root, &from.tree, &[(shown.to.tree.clone(), paths)])
        .unwrap_or_else(|err| panic!("{err}"));
    let marked = Snapshot {
        tree: marked,
        ..from
    };
    let left = review(&store, ask(&root, &marked));
    assert_eq!(names(&left), ["M a.txt", "M b.txt"]);
    let edited = file(&left, "a.txt");
    assert_eq!((edited.added, edited.deleted), (Some(1), Some(0)));
}

#[test]
fn a_file_is_read_as_it_was_and_as_it_is() {
    let (dir, root) = repo_dir("snapshot-read");
    write(&root.join("u.txt"), "before\n");
    let store = store(&dir);
    let from = take(&store, &root);
    write(&root.join("u.txt"), "after\n");
    fs::remove_file(root.join("a.txt")).unwrap_or_else(|err| panic!("{err}"));
    let shown = review(&store, ask(&root, &from));
    let opened = |path: &str| {
        let file = glyph_editor::ReviewFile::new(&shown, file(&shown, path));
        store.read(&file)
    };
    let read = opened("u.txt").unwrap_or_else(|err| panic!("{err}"));
    let base = read.base.and_then(|base| base.head);
    assert_eq!(
        text(base.and_then(|side| side.text)).as_deref(),
        Some("before\n")
    );
    assert_eq!(text(read.text).as_deref(), Some("after\n"));
    let gone = opened("a.txt").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(text(gone.text).as_deref(), Some("one\ntwo\n"));

    let folder = fs::read_dir(dir.path().join("states"))
        .unwrap_or_else(|err| panic!("{err}"))
        .flatten()
        .find(|entry| entry.path().is_dir())
        .unwrap_or_else(|| panic!("no folder"));
    fs::remove_dir_all(folder.path().join("objects")).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        opened("u.txt"),
        Err("its saved text cannot be read".to_owned())
    );
    let lost = review(&store, ask(&root, &from));
    assert!(lost.lost);
    assert_eq!(names(&lost), ["D a.txt", "A u.txt"]);
}

#[test]
fn large_and_unreadable_files_are_named_and_not_listed() {
    let (dir, root) = repo_dir("snapshot-left-out");
    write(&root.join("grows"), "small\n");
    let store = store(&dir);
    let from = take(&store, &root);
    for name in ["grows", "[big]*"] {
        File::create(root.join(name))
            .and_then(|file| file.set_len(LARGE + 1))
            .unwrap_or_else(|err| panic!("{err}"));
    }
    git(&root, &["init", "-q", "inner"]);
    write(&root.join("secret"), "s\n");
    mode(&root.join("secret"), 0o000);
    write(&root.join("small"), "s\n");
    let list = review(&store, ask(&root, &from));
    assert_eq!(names(&list), ["A small"]);
    assert_eq!(list.to.large, ["[big]*", "grows"].map(PathBuf::from));
    assert_eq!(list.to.unread, ["inner", "secret"].map(PathBuf::from));
}

#[test]
fn a_merge_a_linked_worktree_and_no_commit_are_saved() {
    let (dir, root) = repo_dir("snapshot-states");
    let store = store(&dir);
    git(&root, &["switch", "-qc", "side"]);
    write(&root.join("a.txt"), "side\n");
    git(&root, &["commit", "-qam", "side"]);
    git(&root, &["switch", "-q", "main"]);
    write(&root.join("a.txt"), "main\n");
    git(&root, &["commit", "-qam", "main"]);
    let linked = root.with_file_name("linked");
    let name = linked.display().to_string();
    git(&root, &["worktree", "add", "-q", &name, "side"]);
    let from = take(&store, &linked);
    write(&linked.join("a.txt"), "again\n");
    assert_eq!(since(&store, &linked, &from), ["M a.txt"]);

    let from = take(&store, &root);
    #[expect(clippy::disallowed_methods, reason = "a merge that stops")]
    std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "merge", "side"])
        .current_dir(&root)
        .output()
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(since(&store, &root, &from), ["M a.txt"]);

    let empty = root.with_file_name("empty");
    fs::create_dir(&empty).unwrap_or_else(|err| panic!("{err}"));
    git(&empty, &["init", "-q"]);
    let from = take(&store, &empty);
    write(&empty.join("x"), "x\n");
    assert_eq!(since(&store, &empty, &from), ["A x"]);
    let mut lost = ask(&empty, &from);
    lost.from = ObjectId::parse(&"1".repeat(40)).unwrap_or_else(|| panic!("not an id"));
    let lost = review(&store, lost);
    assert!(lost.lost);
    assert_eq!(names(&lost), ["A x"]);
}

#[test]
fn a_filter_that_writes_and_a_split_index_leave_the_repository_alone() {
    let (dir, root) = repo_dir("snapshot-config");
    git(&root, &["config", "core.splitIndex", "true"]);
    write(&root.join("b.txt"), "b\n");
    git(&root, &["add", "b.txt"]);
    write(&root.join(".gitattributes"), "*.up filter=up\n");
    git(&root, &["config", "filter.up.clean", "tr a-z A-Z"]);
    git(&root, &["config", "filter.up.required", "true"]);
    write(&root.join("x.up"), "x\n");
    let before = held(&root.join(".git"));
    let store = store(&dir);
    let from = take(&store, &root);
    write(&root.join("x.up"), "y\n");
    assert_eq!(since(&store, &root, &from), ["M x.up"]);
    assert_eq!(touched(&root, &before), Vec::<PathBuf>::new());
    git(&root, &["config", "filter.up.clean", "false"]);
    write(&root.join("x.up"), "z\n");
    let failed = store.take(&root);
    assert!(failed.is_err(), "{failed:?}");
}

#[test]
fn changes_between_the_last_review_and_the_start_are_named() {
    let (dir, root) = repo_dir("snapshot-partly");
    write(&root.join("b.txt"), "b\n");
    let store = store(&dir);
    let reviewed = take(&store, &root);
    write(&root.join("a.txt"), "1\n");
    let from = take(&store, &root);
    write(&root.join("a.txt"), "2\n");
    write(&root.join("b.txt"), "2\n");
    let after = take(&store, &root);
    write(&root.join("late.txt"), "late\n");
    let list = review(
        &store,
        ReviewAsk {
            to: Some(after.clone()),
            reviewed: reviewed.tree,
            edited: vec![root.join("a.txt"), PathBuf::from("/elsewhere/x")],
            ..ask(&root, &from)
        },
    );
    assert_eq!(names(&list), ["M a.txt", "M b.txt"]);
    assert_eq!(list.to, after);
    assert_eq!(list.partly, BTreeSet::from([PathBuf::from("a.txt")]));
    assert_eq!(
        list.names,
        BTreeMap::from([(root.join("a.txt"), PathBuf::from("a.txt"))])
    );
}

#[test]
fn a_folder_goes_with_its_store_and_one_left_behind_with_the_next() {
    let (dir, root) = repo_dir("snapshot-folder");
    let states = dir.path().join("states");
    let folders = || -> Vec<PathBuf> {
        fs::read_dir(&states)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect()
    };
    write(&states.join("left/objects/x"), "x");
    let first = store(&dir);
    take(&first, &root);
    let deadline = Instant::now() + Duration::from_secs(20);
    while folders().len() > 1 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let kept = folders();
    assert_eq!(kept.len(), 1);
    assert!(!kept[0].ends_with("left"));
    let mode = fs::metadata(&kept[0]).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(mode.permissions().mode() & 0o777, 0o700);
    let second = store(&dir);
    take(&second, &root);
    assert_eq!(folders().len(), 2, "a folder in use stays");
    drop(first);
    drop(second);
    assert_eq!(folders(), Vec::<PathBuf>::new());
}

#[test]
fn a_folder_outside_a_repository_says_so() {
    let dir = TestDir::new("snapshot-none");
    assert_eq!(store(&dir).take(dir.path()), Err(NO_REPOSITORY.to_owned()));
    assert!(!dir.path().join("states").exists());
}

#[test]
fn a_folder_with_a_conversation_kept_stays_and_is_taken_by_one() {
    let dir = TestDir::new("snapshot-kept");
    let states = dir.path().join("states");
    let first = store(&dir);
    assert_eq!(first.keep(b"one"), Ok(()));
    let name = kept(&states)[0].0.clone();
    let second = store(&dir);
    assert!(
        second
            .reopen(&name)
            .is_err_and(|err| err.contains("open in another Glyph"))
    );
    drop(first);
    assert_eq!(second.reopen(&name), Ok(b"one".to_vec()));
    drop(second);
    assert_eq!(kept(&states), [(name.clone(), b"one".to_vec())]);
    assert!(store(&dir).reopen("../states").is_err());

    let record = File::options()
        .write(true)
        .open(states.join(&name).join(RECORD))
        .unwrap_or_else(|err| panic!("{err}"));
    let old = SystemTime::now() - KEPT - Duration::from_secs(60);
    record
        .set_modified(old)
        .unwrap_or_else(|err| panic!("{err}"));
    assert!(!is_kept(&states.join(name)));
}
