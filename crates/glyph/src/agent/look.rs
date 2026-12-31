//! What the disk holds of files a conversation is given.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use glyph_editor::{FileFacts, OnDisk};
use log::warn;

use crate::git::{RunError, Runner};

/// The bytes of a file a NUL makes it binary in.
const HEAD: u64 = 8 * 1024;
const CHECK_IGNORE_ARGS: [&str; 3] = ["check-ignore", "-z", "--stdin"];

/// The facts of `paths` for an agent that works in `root`.
pub(super) fn look(runner: &Runner, root: &Path, paths: Vec<PathBuf>) -> Vec<FileFacts> {
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let placed: Vec<PathBuf> = paths.iter().map(|path| placed(path)).collect();
    let ignored = ignored(runner, &root, &placed);
    paths
        .into_iter()
        .zip(placed)
        .map(|(path, placed)| {
            let real = fs::canonicalize(&path).unwrap_or_else(|_| placed.clone());
            FileFacts {
                on_disk: on_disk(&path),
                ignored: ignored.contains(&placed),
                outside: !real.starts_with(&root),
                real: (real != path).then_some(real),
                path,
            }
        })
        .collect()
}

/// The path with the links to its folder followed, but not its own: git
/// refuses a path beyond a link.
fn placed(path: &Path) -> PathBuf {
    path.parent()
        .and_then(|folder| fs::canonicalize(folder).ok())
        .zip(path.file_name())
        .map_or_else(|| path.to_path_buf(), |(folder, name)| folder.join(name))
}

/// Opens regular files only, so that a FIFO cannot block.
fn on_disk(path: &Path) -> OnDisk {
    let Ok(meta) = fs::metadata(path) else {
        return OnDisk::Missing;
    };
    if meta.is_dir() {
        return OnDisk::Folder;
    }
    if !meta.is_file() {
        return OnDisk::Other;
    }
    let mut head = Vec::new();
    let read = File::open(path).and_then(|file| file.take(HEAD).read_to_end(&mut head));
    if read.is_ok() && head.contains(&0) {
        OnDisk::Binary
    } else {
        OnDisk::Text
    }
}

/// Those of `paths` git ignores; none outside a repository.
fn ignored(runner: &Runner, root: &Path, paths: &[PathBuf]) -> BTreeSet<PathBuf> {
    let mut input = Vec::new();
    for path in paths
        .iter()
        .filter(|path| path.starts_with(root) && *path != root)
    {
        input.extend_from_slice(path.as_os_str().as_bytes());
        input.push(0);
    }
    if input.is_empty() {
        return BTreeSet::new();
    }
    // `check-ignore` refuses to run with literal pathspecs; an absolute
    // path is read as it is without them too.
    match runner.run_input(glyph_git::GLOB_ENV, root, &CHECK_IGNORE_ARGS, input) {
        Ok(out) => out
            .split(|&byte| byte == 0)
            .filter(|path| !path.is_empty())
            .map(|path| PathBuf::from(OsStr::from_bytes(path)))
            .collect(),
        Err(RunError::Failed(errors)) if errors.is_empty() => BTreeSet::new(),
        Err(err) => {
            warn!("cannot tell which files git ignores: {err:?}");
            BTreeSet::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::git::tests::git;
    use crate::lsp::Groups;
    use crate::test_dir::TestDir;

    fn write(path: &Path, bytes: &[u8]) {
        fs::write(path, bytes).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    }

    #[test]
    fn facts_of_every_kind_of_file() {
        let dir = TestDir::new("agent-look");
        let base = fs::canonicalize(dir.path()).unwrap_or_else(|err| panic!("{err}"));
        let root = base.join("project");
        fs::create_dir_all(root.join("src")).unwrap_or_else(|err| panic!("{err}"));
        git(&root, &["init", "-q"]);
        write(&root.join(".gitignore"), b"*.log\n");
        write(&root.join("src/a b\n.rs"), b"fn a() {}\n");
        write(&root.join("data"), b"a\0b");
        write(&root.join("out.log"), b"x");
        write(&root.join("[a]*.log"), b"x");
        write(&base.join("other"), b"x");
        symlink(base.join("other"), root.join("link")).unwrap_or_else(|err| panic!("{err}"));
        symlink(&root, base.join("way")).unwrap_or_else(|err| panic!("{err}"));
        let fact = |path: PathBuf, on_disk| FileFacts {
            path,
            on_disk,
            ignored: false,
            real: None,
            outside: false,
        };
        let expected = [
            fact(root.join("src/a b\n.rs"), OnDisk::Text),
            fact(root.join("src"), OnDisk::Folder),
            fact(root.join("data"), OnDisk::Binary),
            FileFacts {
                ignored: true,
                ..fact(root.join("out.log"), OnDisk::Text)
            },
            FileFacts {
                ignored: true,
                ..fact(root.join("[a]*.log"), OnDisk::Text)
            },
            FileFacts {
                ignored: true,
                real: Some(root.join("out.log")),
                ..fact(base.join("way/out.log"), OnDisk::Text)
            },
            FileFacts {
                outside: true,
                real: Some(base.join("other")),
                ..fact(root.join("link"), OnDisk::Text)
            },
            FileFacts {
                outside: true,
                ..fact(base.join("other"), OnDisk::Text)
            },
            fact(root.join("gone"), OnDisk::Missing),
            fact(root.clone(), OnDisk::Folder),
        ];
        let paths = expected.iter().map(|facts| facts.path.clone()).collect();
        let runner = Runner::new(Groups::default());
        assert_eq!(look(&runner, &root, paths), expected);
    }

    #[test]
    fn without_a_repository_nothing_is_ignored() {
        let dir = TestDir::new("agent-look-plain");
        let root = fs::canonicalize(dir.path()).unwrap_or_else(|err| panic!("{err}"));
        write(&root.join("a.log"), b"x");
        let runner = Runner::new(Groups::default());
        let facts = look(&runner, &root, vec![root.join("a.log")]);
        assert!(facts.iter().all(|facts| !facts.ignored && !facts.outside));
    }
}
