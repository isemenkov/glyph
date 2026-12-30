//! Saving the state of a work tree of 20 000 files with git as it is saved
//! before a prompt: the first time, which stores every untracked file, and
//! again with nothing changed.

#![allow(clippy::expect_used)]

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use divan::Bencher;
use glyph_git::{ALTERNATES_VAR, GLOB_ENV, INDEX_VAR, OBJECTS_VAR, WRITE_TREE_ARGS};

const FILES: usize = 20_000;

struct Tree {
    dir: PathBuf,
}

impl Tree {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("glyph-snapshot-{}", std::process::id()));
        for n in 0..FILES {
            let folder = dir.join(format!("r/{}", n / 100));
            if n % 100 == 0 {
                fs::create_dir_all(&folder).expect("a folder in the temp dir");
            }
            fs::write(
                folder.join(format!("{n}.rs")),
                "let x = 1;\n".repeat(n % 300),
            )
            .expect("a file in the temp dir");
        }
        let tree = Self { dir };
        tree.git(&["init", "-q"], None, &[]);
        tree
    }

    fn git(&self, args: &[impl AsRef<OsStr>], stdin: Option<&[u8]>, env: &[(&str, OsString)]) {
        #[expect(
            clippy::disallowed_methods,
            reason = "git from PATH in the bench's folder"
        )]
        let mut child = Command::new("git")
            .args(args)
            .current_dir(self.dir.join("r"))
            .envs(GLOB_ENV.iter().copied())
            .envs(env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("git");
        let mut input = child.stdin.take().expect("a pipe");
        input.write_all(stdin.unwrap_or_default()).expect("input");
        drop(input);
        assert!(child.wait().expect("git ends").success());
    }

    fn save(&self, store: &Path) {
        let objects = store.join("objects");
        fs::create_dir_all(&objects).expect("a folder in the temp dir");
        let env = [
            (INDEX_VAR, store.join("index").into_os_string()),
            (OBJECTS_VAR, objects.into_os_string()),
            (
                ALTERNATES_VAR,
                glyph_git::alternate(&self.dir.join("r/.git/objects")),
            ),
        ];
        let add = glyph_git::add_args(&store.join("lfs"));
        self.git(&add, Some(&glyph_git::add_pathspecs(&[])), &env);
        self.git(WRITE_TREE_ARGS, None, &env);
    }
}

static TREE: LazyLock<Tree> = LazyLock::new(Tree::new);

fn main() {
    divan::main();
    fs::remove_dir_all(&TREE.dir).ok();
}

#[divan::bench(sample_count = 5, sample_size = 1)]
fn first(bencher: Bencher<'_, '_>) {
    let store = TREE.dir.join("first");
    bencher
        .with_inputs(|| fs::remove_dir_all(&store).ok())
        .bench_values(|_| TREE.save(&store));
}

#[divan::bench(sample_count = 10, sample_size = 1)]
fn again(bencher: Bencher<'_, '_>) {
    let store = TREE.dir.join("again");
    TREE.save(&store);
    bencher.bench(|| TREE.save(&store));
}
