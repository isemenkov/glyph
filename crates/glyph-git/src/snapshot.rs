//! Taking the state of a work tree as a git tree, in an index and an
//! object folder of Glyph's own, so that nothing in the repository
//! changes.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use crate::ObjectId;
use crate::commit_files::path;

/// The variables a snapshot's calls set: the index, the folder new
/// objects go to and the folders others are read from.
pub const INDEX_VAR: &str = "GIT_INDEX_FILE";
pub const OBJECTS_VAR: &str = "GIT_OBJECT_DIRECTORY";
pub const ALTERNATES_VAR: &str = "GIT_ALTERNATE_OBJECT_DIRECTORIES";

/// Set for every call that writes the index: the shared part of a split
/// one would go into the git dir.
const WHOLE_INDEX: &str = "core.splitIndex=false";

/// The untracked files that are not ignored, NUL terminated.
pub const UNTRACKED_ARGS: &[&str] = &["ls-files", "--others", "--exclude-standard", "-z"];

/// Writes the index as a tree and prints its id. Objects are not looked
/// for, which would fetch them in a partial clone.
pub const WRITE_TREE_ARGS: &[&str] = &["-c", WHOLE_INDEX, "write-tree", "--missing-ok"];

/// The tree of `HEAD`; fails without a commit.
pub const HEAD_TREE_ARGS: &[&str] = &["rev-parse", "--verify", "--quiet", "HEAD^{tree}"];

/// Writes the tree without files, stdin empty, and prints its id.
pub const EMPTY_TREE_ARGS: &[&str] = &["hash-object", "-t", "tree", "-w", "--stdin"];

/// Sets the entries `index_info` gives.
pub const INDEX_INFO_ARGS: &[&str] = &[
    "-c",
    WHOLE_INDEX,
    "update-index",
    "-z",
    "--replace",
    "--index-info",
];

/// Puts every file of the work tree in the index but those stdin leaves
/// out (`add_pathspecs`). Files that cannot be read are skipped, with exit
/// status 1. The filter of Git LFS would write into the git dir without
/// `lfs` as its folder.
#[must_use]
pub fn add_args(lfs: &Path) -> Vec<OsString> {
    let mut storage = OsString::from("lfs.storage=");
    storage.push(lfs);
    [
        OsStr::new("-c"),
        OsStr::new(WHOLE_INDEX),
        OsStr::new("-c"),
        OsStr::new("advice.addEmbeddedRepo=false"),
        OsStr::new("-c"),
        &storage,
        OsStr::new("add"),
        OsStr::new("--all"),
        OsStr::new("--sparse"),
        OsStr::new("--ignore-errors"),
        OsStr::new("--pathspec-from-file=-"),
        OsStr::new("--pathspec-file-nul"),
    ]
    .map(OsStr::to_os_string)
    .to_vec()
}

/// The pathspecs of everything but `left_out`, for a call at the root
/// without `GIT_LITERAL_PATHSPECS`.
#[must_use]
pub fn add_pathspecs(left_out: &[PathBuf]) -> Vec<u8> {
    let mut specs = b".\0".to_vec();
    for path in left_out {
        specs.extend_from_slice(b":(top,exclude,literal)");
        specs.extend_from_slice(path.as_os_str().as_bytes());
        specs.push(0);
    }
    specs
}

/// The files a failed `add_args` call skipped, as git writes them.
///
/// # Errors
///
/// Why it stopped, when it did not only skip files.
pub fn skipped(stderr: &[u8]) -> Result<Vec<String>, String> {
    let text = String::from_utf8_lossy(stderr);
    if let Some(reason) = text.lines().find_map(|line| line.strip_prefix("fatal: ")) {
        return Err(reason.to_owned());
    }
    let mut skipped: Vec<String> = text
        .lines()
        .filter_map(|line| {
            let line = line.strip_prefix("error: ")?;
            let name = line
                .strip_prefix("unable to index file '")
                .and_then(|line| line.strip_suffix('\''))
                .or_else(|| {
                    // All that git 2.47 says of such a repository.
                    line.strip_prefix('\'')?
                        .strip_suffix("' does not have a commit checked out")
                })?;
            Some(name.trim_end_matches('/').to_owned())
        })
        .collect();
    skipped.dedup();
    if skipped.is_empty() {
        let first = text.lines().map(str::trim).find(|line| !line.is_empty());
        return Err(first.unwrap_or("no message").to_owned());
    }
    Ok(skipped)
}

/// The paths of NUL terminated output; one ending in `/` is a repository
/// of its own.
#[must_use]
pub fn parse_untracked(out: &[u8]) -> Vec<PathBuf> {
    out.split(|&byte| byte == 0).filter_map(path).collect()
}

/// `objects` as the value of `ALTERNATES_VAR`, quoted since `:` parts
/// folders.
#[must_use]
pub fn alternate(objects: &Path) -> OsString {
    let mut value = vec![b'"'];
    for &byte in objects.as_os_str().as_bytes() {
        if matches!(byte, b'"' | b'\\') {
            value.push(b'\\');
        }
        value.push(byte);
    }
    value.push(b'"');
    OsString::from_vec(value)
}

/// Fills the index with `tree`.
#[must_use]
pub fn read_tree_args(tree: &ObjectId) -> [String; 4] {
    ["-c", WHOLE_INDEX, "read-tree", tree.as_str()].map(str::to_owned)
}

/// The entries of `paths` in `tree`, for a call at the root with
/// `GIT_LITERAL_PATHSPECS`.
#[must_use]
pub fn tree_entries_args(tree: &ObjectId, paths: &[PathBuf]) -> Vec<OsString> {
    let mut args = ["ls-tree", "-z", "--full-tree"]
        .map(OsString::from)
        .to_vec();
    args.push(OsString::from(tree.as_str()));
    args.push(OsString::from("--"));
    args.extend(paths.iter().map(|path| path.as_os_str().to_os_string()));
    args
}

/// A file of a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    pub mode: String,
    pub oid: ObjectId,
    pub path: PathBuf,
}

/// The files and submodules in `tree_entries_args`' output; `None` when it
/// holds anything else than entries.
#[must_use]
pub fn parse_tree_entries(out: &[u8]) -> Option<Vec<TreeEntry>> {
    let mut entries = Vec::new();
    for record in out.split(|&byte| byte == 0).filter(|part| !part.is_empty()) {
        let tab = record.iter().position(|&byte| byte == b'\t')?;
        let head = std::str::from_utf8(&record[..tab]).ok()?;
        let mut fields = head.split(' ');
        let (mode, kind, oid) = (fields.next()?, fields.next()?, fields.next()?);
        if fields.next().is_some() {
            return None;
        }
        if kind == "tree" {
            continue;
        }
        entries.push(TreeEntry {
            mode: mode.to_owned(),
            oid: ObjectId::parse(oid)?,
            path: path(&record[tab + 1..])?,
        });
    }
    Some(entries)
}

/// The stdin of `INDEX_INFO_ARGS` that makes each of `paths` as `entries`
/// has it, gone when it has none; `tree`, any id of the repository, gives
/// the length of one.
#[must_use]
pub fn index_info(tree: &ObjectId, paths: &[PathBuf], entries: &[TreeEntry]) -> Vec<u8> {
    let none = "0".repeat(tree.as_str().len());
    let mut info = Vec::new();
    let mut line = |mode: &str, oid: &str, path: &Path| {
        info.extend_from_slice(format!("{mode} {oid} 0\t").as_bytes());
        info.extend_from_slice(path.as_os_str().as_bytes());
        info.push(0);
    };
    for path in paths {
        if !entries.iter().any(|entry| entry.path == *path) {
            line("0", &none, path);
        }
    }
    for entry in entries {
        line(&entry.mode, entry.oid.as_str(), &entry.path);
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "5abd101ad1b642c3e35bd7cb9c93649d01c4b65d";

    fn id() -> ObjectId {
        ObjectId::parse(A).unwrap_or_else(|| panic!("{A}"))
    }

    #[test]
    fn adding_writes_nothing_into_the_repository() {
        let args = add_args(Path::new("/s/lfs"));
        for set in ["core.splitIndex=false", "lfs.storage=/s/lfs"] {
            let at = args.iter().position(|arg| arg == set);
            assert!(at.is_some_and(|at| args[at - 1] == "-c"), "{set}");
        }
        assert!(args.iter().any(|arg| arg == "--ignore-errors"));
        assert!(args.iter().any(|arg| arg == "--sparse"));
    }

    #[test]
    fn left_out_files_are_excluded_as_they_are_named() {
        assert_eq!(add_pathspecs(&[]), b".\0");
        assert_eq!(
            add_pathspecs(&[PathBuf::from("a [x]*"), PathBuf::from("b\nc")]),
            b".\0:(top,exclude,literal)a [x]*\0:(top,exclude,literal)b\nc\0"
        );
    }

    #[test]
    fn skipped_files_are_told_from_a_stop() {
        let one = b"error: open(\"s\"): Permission denied\nerror: unable to index file 's'\n\
            error: 'in/' does not have a commit checked out\nerror: unable to index file 'in/'\n";
        assert_eq!(skipped(one), Ok(vec!["s".to_owned(), "in".to_owned()]));
        let old = b"error: 'in/' does not have a commit checked out\n";
        assert_eq!(skipped(old), Ok(vec!["in".to_owned()]));
        let stopped = b"error: external filter 'false' failed\n\
            error: unable to index file 'y'\nfatal: x.f: clean filter 'up' failed\n";
        assert_eq!(
            skipped(stopped),
            Err("x.f: clean filter 'up' failed".to_owned())
        );
        assert_eq!(skipped(b"\n odd \n"), Err("odd".to_owned()));
        assert_eq!(skipped(b""), Err("no message".to_owned()));
    }

    #[test]
    fn untracked_paths_are_split_at_nul() {
        assert_eq!(
            parse_untracked(b"a b\0d/e\nf\0"),
            [PathBuf::from("a b"), PathBuf::from("d/e\nf")]
        );
        assert_eq!(parse_untracked(b""), Vec::<PathBuf>::new());
    }

    #[test]
    fn the_borrowed_folder_is_quoted() {
        assert_eq!(alternate(Path::new("/a:b/o")), "\"/a:b/o\"");
        assert_eq!(alternate(Path::new("/a\"\\b")), "\"/a\\\"\\\\b\"");
    }

    #[test]
    fn entries_of_a_tree_go_to_the_index() {
        let out = format!("100755 blob {A}\ta b\0040000 tree {A}\td\0160000 commit {A}\tsub\0");
        let entries = parse_tree_entries(out.as_bytes()).unwrap_or_else(|| panic!("{out}"));
        let entry = |mode: &str, path: &str| TreeEntry {
            mode: mode.to_owned(),
            oid: id(),
            path: PathBuf::from(path),
        };
        assert_eq!(entries, [entry("100755", "a b"), entry("160000", "sub")]);
        let paths = ["a b", "gone", "sub"].map(PathBuf::from);
        let zero = "0".repeat(40);
        assert_eq!(
            String::from_utf8_lossy(&index_info(&id(), &paths, &entries)),
            format!("0 {zero} 0\tgone\0100755 {A} 0\ta b\0160000 {A} 0\tsub\0")
        );
        for bad in ["100644 blob", "100644 blob x\ta\0", "1 blob 2 3\ta\0"] {
            assert_eq!(parse_tree_entries(bad.as_bytes()), None, "{bad}");
        }
        assert_eq!(parse_tree_entries(b""), Some(Vec::new()));
    }

    #[test]
    fn calls_name_the_tree() {
        assert_eq!(
            read_tree_args(&id()),
            ["-c", "core.splitIndex=false", "read-tree", A]
        );
        assert_eq!(
            tree_entries_args(&id(), &[PathBuf::from("-x")]),
            ["ls-tree", "-z", "--full-tree", A, "--", "-x"]
        );
    }
}
