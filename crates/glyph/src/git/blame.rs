//! The blame job: `git blame --porcelain` of a document's file with its
//! text as it is on stdin.

use std::path::Path;
use std::time::Duration;

use glyph_core::Rope;
use glyph_editor::{BlameRead, Repo};
use glyph_git::BlameFailure;

use crate::git::{RunError, Runner, relative};

/// How long one blame may take: a long file with a long history takes
/// seconds.
pub(crate) const BLAME_TIMEOUT: Duration = Duration::from_secs(60);
/// Output allowed per byte of text, past a fixed part: each line comes
/// back with a header of about 50 bytes.
const ANSWER_PER_BYTE: usize = 4;
const ANSWER_BASE: usize = 16 * 1024 * 1024;

/// The blame of the file at `path` in `repo` with `text`, after a byte
/// order mark with `bom`, as its content; a failure as the status bar
/// says it.
pub(crate) fn read_blame(
    runner: &Runner,
    repo: &Repo,
    path: &Path,
    text: &Rope,
    bom: bool,
) -> Result<BlameRead, String> {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let Some(inside) = relative(repo, path) else {
        return Err(format!("{name} is not in a git repository"));
    };
    let mut input = Vec::with_capacity(text.len_bytes() + 3);
    if bom {
        input.extend_from_slice("\u{feff}".as_bytes());
    }
    for chunk in text.chunks() {
        input.extend_from_slice(chunk.as_bytes());
    }
    let limit = input.len().saturating_mul(ANSWER_PER_BYTE) + ANSWER_BASE;
    let args = glyph_git::blame_args(&inside);
    let out = match runner.run(&repo.root, &args, Some(input), limit) {
        Ok(out) => out,
        Err(RunError::Failed(stderr)) => {
            return Err(match glyph_git::blame_failure(&stderr) {
                BlameFailure::Untracked => format!("{name} is not tracked by git"),
                BlameFailure::NoCommits => "no commits yet".to_owned(),
                BlameFailure::Other(line) => format!("git blame failed: {line}"),
            });
        }
        Err(RunError::Missing) => return Err("git not found".to_owned()),
        Err(RunError::Other(message)) => return Err(format!("git blame failed: {message}")),
    };
    if out.len() > limit {
        return Err(format!("{name} is too large to blame"));
    }
    let blame = glyph_git::parse_blame(&out)
        .ok_or_else(|| "git blame gave unreadable output".to_owned())?;
    Ok(BlameRead {
        blame,
        path: inside.to_string_lossy().into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::discover;
    use crate::git::tests::{git, repo_dir, runner, write};

    fn found(path: &Path) -> Repo {
        discover(&runner(), path)
            .unwrap_or_else(|err| panic!("{err:?}"))
            .unwrap_or_else(|| panic!("no repository"))
    }

    #[test]
    fn committed_and_edited_lines_are_told_apart() {
        let (_dir, root) = repo_dir("blame");
        let path = root.join("a.txt");
        let repo = found(&path);
        let text = Rope::from_str("one\nchanged\nthree\n");
        let read =
            read_blame(&runner(), &repo, &path, &text, false).unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(read.path, "a.txt");
        let first = read.blame.line(0).unwrap_or_else(|| panic!("line 0"));
        assert!(first.committed());
        assert_eq!(first.summary, "first");
        for line in [1, 2] {
            let edited = read
                .blame
                .line(line)
                .unwrap_or_else(|| panic!("line {line}"));
            assert!(!edited.committed(), "{line}");
        }
        assert_eq!(read.blame.line(3), None);
    }

    #[test]
    fn an_untracked_file_says_so() {
        let (_dir, root) = repo_dir("blame-untracked");
        let path = root.join("new.txt");
        write(&path, "new\n");
        let repo = found(&path);
        let result = read_blame(&runner(), &repo, &path, &Rope::from_str("new\n"), false);
        assert_eq!(result, Err("new.txt is not tracked by git".to_owned()));
    }

    #[test]
    fn a_byte_order_mark_goes_before_the_text() {
        let (_dir, root) = repo_dir("blame-bom");
        let path = root.join("b.txt");
        write(&path, "\u{feff}one\n");
        git(&root, &["add", "b.txt"]);
        git(&root, &["commit", "-qm", "With a mark"]);
        let repo = found(&path);
        let read = read_blame(&runner(), &repo, &path, &Rope::from_str("one\n"), true)
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(
            read.blame
                .line(0)
                .is_some_and(glyph_git::BlameCommit::committed)
        );
    }
}
