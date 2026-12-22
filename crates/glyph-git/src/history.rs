use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::path::Path;

use crate::commit_files::{path, raw};
use crate::log::{FORMAT, order_arg, parse_record};
use crate::{ChangedFile, Commit, FileChange, ObjectId, Order};

const NUL: u8 = 0;

/// `git log --follow` of the file at `path`, relative to the root, from
/// `tip`: per commit its record as `log_args` prints it, then the file's
/// `--raw` record, NUL-terminated. Merges are left out.
#[must_use]
pub fn history_args(order: Order, tip: &str, path: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "log",
        "--follow",
        order_arg(order),
        "-z",
        "--no-show-signature",
        "--no-color",
        "--decorate=full",
        "--raw",
        "--no-abbrev",
        "--root",
        FORMAT,
        "--end-of-options",
        tip,
        "--",
    ]
    .map(OsString::from)
    .to_vec();
    args.push(path.into());
    args
}

/// A commit of a file's history and what it did to the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCommit {
    pub commit: Commit,
    /// Without line counts.
    pub file: ChangedFile,
}

/// The commits in `history_args`' output, in its order, and how many
/// records could not be read.
#[must_use]
pub fn parse_history(out: &[u8]) -> (Vec<FileCommit>, usize) {
    let mut parts = out.split(|&byte| byte == NUL).peekable();
    let mut commits = Vec::new();
    let mut skipped = 0;
    while let Some(record) = parts.next() {
        if record.is_empty() {
            continue;
        }
        let commit = parse_record(record);
        let mut file = None;
        while let Some(header) = parts.next_if(|part| raw_header(part).is_some()) {
            let read = raw_header(header).and_then(raw);
            let first = parts.next().and_then(path);
            let renamed = matches!(read, Some((FileChange::Renamed | FileChange::Copied, _, _)));
            let second = if renamed {
                parts.next().and_then(path)
            } else {
                None
            };
            let (Some((change, before, new)), Some(first)) = (read, first) else {
                continue;
            };
            let (path, old) = match second {
                Some(second) => (second, Some(first)),
                None if renamed => continue,
                None => (first, None),
            };
            file.get_or_insert(ChangedFile {
                change,
                path,
                old,
                new,
                before,
                added: None,
                deleted: None,
            });
        }
        match (commit, file) {
            (Some(commit), Some(file)) => commits.push(FileCommit { commit, file }),
            _ => skipped += 1,
        }
    }
    (commits, skipped)
}

fn raw_header(part: &[u8]) -> Option<&[u8]> {
    let part = part.strip_prefix(b"\n").unwrap_or(part);
    part.starts_with(b":").then_some(part)
}

/// `git rev-list` from `tip` of the commits touching any path the file
/// had in `commits` and the merges joining them, children first, each
/// with its nearest parents among them. `git log --follow` itself prints
/// the parents of the whole history, most of them not in its output.
#[must_use]
pub fn history_parents_args(tip: &str, commits: &[FileCommit]) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "rev-list",
        "--topo-order",
        "--simplify-merges",
        "--parents",
        "--end-of-options",
        tip,
        "--",
    ]
    .map(OsString::from)
    .to_vec();
    let paths: BTreeSet<&Path> = commits
        .iter()
        .flat_map(|commit| [Some(commit.file.path.as_path()), commit.file.old.as_deref()])
        .flatten()
        .collect();
    args.extend(paths.into_iter().map(OsString::from));
    args
}

/// `commits` for the graph: each with the nearest commits of the history
/// it comes from as its parents, read from `history_parents_args`'
/// output.
#[must_use]
pub fn link_history(commits: &[FileCommit], parents: &[u8]) -> Vec<Commit> {
    let lines: Vec<Vec<ObjectId>> = parents
        .split(|&byte| byte == b'\n')
        .filter_map(|line| {
            std::str::from_utf8(line)
                .ok()?
                .split_ascii_whitespace()
                .map(ObjectId::parse)
                .collect::<Option<Vec<_>>>()
        })
        .filter(|ids| !ids.is_empty())
        .collect();
    let places: HashMap<&ObjectId, usize> = lines
        .iter()
        .enumerate()
        .map(|(n, ids)| (&ids[0], n))
        .collect();
    let shown: HashSet<&ObjectId> = commits.iter().map(|commit| &commit.commit.id).collect();
    let mut nearer: Vec<Vec<usize>> = vec![Vec::new(); lines.len()];
    for n in (0..lines.len()).rev() {
        let mut nearest: Vec<usize> = Vec::new();
        for &parent in lines[n][1..].iter().filter_map(|id| places.get(id)) {
            let found = if shown.contains(&lines[parent][0]) {
                std::slice::from_ref(&parent)
            } else {
                &nearer[parent]
            };
            for &place in found {
                if !nearest.contains(&place) {
                    nearest.push(place);
                }
            }
        }
        nearer[n] = without_ancestors(&nearest, &nearer);
    }
    commits
        .iter()
        .map(|commit| Commit {
            parents: places.get(&commit.commit.id).map_or_default(|&n| {
                nearer[n]
                    .iter()
                    .map(|&parent| lines[parent][0].clone())
                    .collect()
            }),
            ..commit.commit.clone()
        })
        .collect()
}

/// `places` without those another of them comes from; an ancestor is
/// always at a later place.
fn without_ancestors(places: &[usize], links: &[Vec<usize>]) -> Vec<usize> {
    let Some(&last) = places.iter().max() else {
        return Vec::new();
    };
    if places.len() == 1 {
        return places.to_vec();
    }
    let mut reached: HashSet<usize> = HashSet::new();
    let mut waiting = places.to_vec();
    while let Some(place) = waiting.pop() {
        for &parent in &links[place] {
            if parent <= last && reached.insert(parent) {
                waiting.push(parent);
            }
        }
    }
    places
        .iter()
        .copied()
        .filter(|place| !reached.contains(place))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::FileSide;

    const A: &str = "5abd101ad1b642c3e35bd7cb9c93649d01c4b65d";
    const B: &str = "f795d0424397ee90d281d1b83d0cf18828665e49";
    const ZERO: &str = "0000000000000000000000000000000000000000";

    fn id(n: usize) -> ObjectId {
        ObjectId::parse(&format!("{n:040x}")).unwrap_or_else(|| panic!("{n}"))
    }

    fn side(hex: &str) -> FileSide {
        FileSide {
            blob: ObjectId::parse(hex),
        }
    }

    fn record(n: usize, subject: &str) -> String {
        format!(
            "{}\x1f{}\x1f\x1fAnn\x1f1794588137\x1f{subject}\0",
            id(n),
            id(n + 100)
        )
    }

    fn file(change: FileChange, path: &str, old: Option<&str>) -> ChangedFile {
        ChangedFile {
            change,
            path: PathBuf::from(path),
            old: old.map(PathBuf::from),
            new: Some(side(B)),
            before: (change != FileChange::Added).then(|| side(A)),
            added: None,
            deleted: None,
        }
    }

    fn commit(n: usize) -> FileCommit {
        FileCommit {
            commit: Commit {
                id: id(n),
                parents: vec![id(n + 100)],
                refs: Vec::new(),
                author: "Ann".into(),
                time: 0,
                subject: String::new(),
            },
            file: file(FileChange::Modified, "a", None),
        }
    }

    fn linked(shown: &[usize], graph: &[&[usize]]) -> Vec<Vec<usize>> {
        let commits: Vec<FileCommit> = shown.iter().map(|&n| commit(n)).collect();
        let lines: Vec<String> = graph
            .iter()
            .map(|ids| {
                let ids: Vec<String> = ids.iter().map(|&n| id(n).to_string()).collect();
                ids.join(" ")
            })
            .collect();
        link_history(&commits, lines.join("\n").as_bytes())
            .iter()
            .map(|commit| {
                commit
                    .parents
                    .iter()
                    .map(|parent| (0..200).find(|&n| id(n) == *parent).unwrap_or(usize::MAX))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn args_name_the_tip_and_every_path_of_the_file() {
        let args = history_args(Order::Date, "main", Path::new("d/a b.rs"));
        assert!(args.contains(&"--follow".into()) && args.contains(&"--date-order".into()));
        assert!(args.ends_with(&[
            "--end-of-options".into(),
            "main".into(),
            "--".into(),
            "d/a b.rs".into()
        ]));
        let mut renamed = commit(1);
        renamed.file = file(FileChange::Renamed, "b", Some("a"));
        let args = history_parents_args("HEAD", &[renamed, commit(2)]);
        assert!(args.ends_with(&["HEAD".into(), "--".into(), "a".into(), "b".into()]));
    }

    #[test]
    fn each_commit_comes_with_the_file_at_it() {
        let out = format!(
            "{}\n:100644 100644 {A} {B} M\0new.rs\0{}\n:100644 100644 {A} {B} R091\0old.rs\0new.rs\0{}\n:000000 100644 {ZERO} {B} A\0old.rs\0",
            record(1, "Edit"),
            record(2, ":odd"),
            record(3, "Add"),
        );
        let (commits, skipped) = parse_history(out.as_bytes());
        assert_eq!(skipped, 0);
        assert_eq!(
            commits.iter().map(|c| c.file.clone()).collect::<Vec<_>>(),
            [
                file(FileChange::Modified, "new.rs", None),
                file(FileChange::Renamed, "new.rs", Some("old.rs")),
                file(FileChange::Added, "old.rs", None),
            ]
        );
        assert_eq!(commits[1].commit.subject, ":odd");
        assert_eq!(commits[2].commit.parents, [id(103)]);
    }

    #[test]
    fn odd_records_are_counted_and_no_cut_panics() {
        let out = format!(
            "bad\0\n:100644 100644 {A} {B} M\0a\0{}{}\n:100644 100644 {A} {B} X\0a\0{}\n:100644 100644 {A} {B} M\0a\0",
            record(1, "No file"),
            record(2, "Odd file"),
            record(3, "Read"),
        );
        let (commits, skipped) = parse_history(out.as_bytes());
        assert_eq!(skipped, 3);
        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].commit.id, id(3));
        for cut in 0..out.len() {
            let (commits, _) = parse_history(&out.as_bytes()[..cut]);
            assert!(commits.len() <= 1);
        }
        assert_eq!(parse_history(b""), (Vec::new(), 0));
    }

    #[test]
    fn a_commit_links_past_those_not_shown() {
        assert_eq!(
            linked(&[1, 4], &[&[1, 2], &[2, 3], &[3, 4], &[4]]),
            [vec![4], vec![]]
        );
    }

    #[test]
    fn a_merge_not_shown_links_to_both_its_sides() {
        assert_eq!(
            linked(
                &[1, 3, 4, 5],
                &[&[1, 2], &[2, 3, 4], &[4, 5], &[3, 5], &[5]]
            ),
            [vec![3, 4], vec![5], vec![5], vec![]]
        );
    }

    #[test]
    fn a_link_another_one_leads_to_is_left_out() {
        assert_eq!(
            linked(&[1, 3, 5], &[&[1, 2], &[2, 5, 4], &[4, 3], &[3, 5], &[5]]),
            [vec![3], vec![5], vec![]]
        );
    }

    #[test]
    fn a_commit_without_a_line_has_no_parents() {
        assert_eq!(linked(&[1, 2], &[&[1, 9]]), [Vec::<usize>::new(), vec![]]);
    }
}
