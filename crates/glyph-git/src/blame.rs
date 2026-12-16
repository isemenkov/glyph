use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;

use crate::ObjectId;

/// `git blame --porcelain` of `path`, relative to the work tree root,
/// with the text read from stdin in place of the work tree file, so lines
/// edited and not saved show as not committed.
#[must_use]
pub fn blame_args(path: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["blame", "--porcelain", "--contents", "-", "--"]
        .map(OsString::from)
        .to_vec();
    args.push(path.as_os_str().to_owned());
    args
}

/// The commit that last changed lines, as `blame_args` reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameCommit {
    /// All zeros for lines not committed yet.
    pub id: ObjectId,
    pub author: String,
    pub mail: String,
    /// Unix seconds.
    pub time: i64,
    /// The author's offset from UTC in minutes.
    pub zone: i32,
    pub summary: String,
    /// The file's path in that commit, relative to the root.
    pub filename: String,
    /// A root commit, or one past the range blamed.
    pub boundary: bool,
}

impl BlameCommit {
    /// False for the text from stdin that no commit holds.
    #[must_use]
    pub fn committed(&self) -> bool {
        self.id.as_str().bytes().any(|byte| byte != b'0')
    }
}

/// Each line's commit.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Blame {
    commits: Vec<BlameCommit>,
    /// An index into `commits` per line; `NONE` for a line git gave none.
    lines: Vec<u32>,
}

const NONE: u32 = u32::MAX;

impl Blame {
    /// The commit of line `line`, counted from 0.
    #[must_use]
    pub fn line(&self, line: usize) -> Option<&BlameCommit> {
        let at = *self.lines.get(line)?;
        self.commits.get(usize::try_from(at).ok()?)
    }

    /// Lines blamed.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.lines.len()
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

#[derive(Default)]
struct Fields {
    author: Option<String>,
    mail: Option<String>,
    time: Option<i64>,
    zone: Option<i32>,
    summary: Option<String>,
    filename: Option<String>,
    boundary: bool,
}

impl Fields {
    fn commit(self, id: ObjectId) -> Option<BlameCommit> {
        Some(BlameCommit {
            id,
            author: self.author?,
            mail: self.mail.unwrap_or_default(),
            time: self.time?,
            zone: self.zone.unwrap_or(0),
            summary: self.summary.unwrap_or_default(),
            filename: self.filename?,
            boundary: self.boundary,
        })
    }
}

/// `+0200` or `-0530` as minutes from UTC.
fn zone(text: &str) -> Option<i32> {
    let (sign, digits) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => return None,
    };
    if digits.len() != 4 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let hours: i32 = digits[..2].parse().ok()?;
    let minutes: i32 = digits[2..].parse().ok()?;
    Some(sign * (hours * 60 + minutes))
}

/// The lines of `blame_args`'s output; `None` when a header or a
/// commit's fields cannot be read. Each line is a header `<id> <orig>
/// <final> [<count>]`, the commit's fields the first time it is named,
/// then the line's text after a tab.
#[must_use]
pub fn parse_blame(out: &[u8]) -> Option<Blame> {
    let mut blame = Blame::default();
    let mut index: HashMap<ObjectId, u32> = HashMap::new();
    let mut rows = out.split(|&byte| byte == b'\n');
    while let Some(header) = rows.next() {
        if header.is_empty() {
            continue;
        }
        let header = std::str::from_utf8(header).ok()?;
        let mut parts = header.split(' ');
        let id = ObjectId::parse(parts.next()?)?;
        let _orig: usize = parts.next()?.parse().ok()?;
        let line: usize = parts.next()?.parse().ok()?;
        let line = line.checked_sub(1)?;
        let mut fields = Fields::default();
        loop {
            let row = rows.next()?;
            if row.first() == Some(&b'\t') {
                break;
            }
            let row = String::from_utf8_lossy(row);
            let (key, value) = row.split_once(' ').unwrap_or((&row, ""));
            match key {
                "author" => fields.author = Some(value.to_owned()),
                "author-mail" => {
                    fields.mail = Some(
                        value
                            .strip_prefix('<')
                            .and_then(|v| v.strip_suffix('>'))
                            .unwrap_or(value)
                            .to_owned(),
                    );
                }
                "author-time" => fields.time = Some(value.parse().ok()?),
                "author-tz" => fields.zone = zone(value),
                "summary" => fields.summary = Some(value.to_owned()),
                "filename" => fields.filename = Some(value.to_owned()),
                "boundary" => fields.boundary = true,
                _ => {}
            }
        }
        let at = if let Some(&at) = index.get(&id) {
            at
        } else {
            let at = u32::try_from(blame.commits.len()).ok()?;
            blame.commits.push(fields.commit(id.clone())?);
            index.insert(id, at);
            at
        };
        if blame.lines.len() <= line {
            blame.lines.resize(line + 1, NONE);
        }
        blame.lines[line] = at;
    }
    Some(blame)
}

/// Why `blame_args` gave no blame, from its stderr.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlameFailure {
    /// The path is in no commit and not staged: untracked or ignored.
    Untracked,
    /// `HEAD` names no commit yet.
    NoCommits,
    /// Another message, its first line.
    Other(String),
}

#[must_use]
pub fn blame_failure(stderr: &[u8]) -> BlameFailure {
    let text = String::from_utf8_lossy(stderr);
    let first = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("no message");
    let message = first.strip_prefix("fatal: ").unwrap_or(first);
    if message.starts_with("no such path") {
        BlameFailure::Untracked
    } else if message.starts_with("no such ref: HEAD") {
        BlameFailure::NoCommits
    } else {
        BlameFailure::Other(message.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "3a79530629e50203bae764a187fd5928edb76c4f";
    const B: &str = "7ddf7049b3965046339f7bd751a5d45ed5922402";
    const ZERO: &str = "0000000000000000000000000000000000000000";

    fn sample() -> String {
        format!(
            "{A} 1 1 1
author Ann A
author-mail <ann@example.com>
author-time 1797331085
author-tz +0200
committer Ann A
committer-mail <ann@example.com>
committer-time 1797331085
committer-tz +0200
summary First commit
boundary
filename f.txt
\tone
{B} 2 2 1
author Bo B
author-mail <bo@example.com>
author-time 1797331185
author-tz -0530
committer Bo B
committer-mail <bo@example.com>
committer-time 1797331185
committer-tz -0530
summary Second
previous {A} f.txt
filename f.txt
\tTWO
{ZERO} 3 3 1
author External file (--contents)
author-mail <external.file>
author-time 1797331285
author-tz +0000
committer External file (--contents)
committer-mail <external.file>
committer-time 1797331285
committer-tz +0000
summary Version of g.txt from standard input
previous {A} g.txt
filename g.txt
\tedited
{B} 4 4 2
\tfour
{B} 5 5
\tfive
"
        )
    }

    #[test]
    fn args_read_stdin_and_end_with_the_path() {
        let args = blame_args(Path::new("src/a b.rs"));
        assert_eq!(
            args,
            [
                "blame",
                "--porcelain",
                "--contents",
                "-",
                "--",
                "src/a b.rs"
            ]
            .map(OsString::from)
        );
    }

    #[test]
    fn every_line_gets_its_commit_named_once() {
        let blame = parse_blame(sample().as_bytes()).unwrap_or_else(|| panic!("unreadable"));
        assert_eq!(blame.len(), 5);
        let first = blame.line(0).unwrap_or_else(|| panic!("line 0"));
        assert_eq!(
            first,
            &BlameCommit {
                id: ObjectId::parse(A).unwrap_or_else(|| panic!()),
                author: "Ann A".into(),
                mail: "ann@example.com".into(),
                time: 1_797_331_085,
                zone: 120,
                summary: "First commit".into(),
                filename: "f.txt".into(),
                boundary: true,
            }
        );
        assert!(first.committed());
        let second = blame.line(1).unwrap_or_else(|| panic!("line 1"));
        assert_eq!((second.zone, second.boundary), (-330, false));
        assert_eq!(blame.line(3), Some(second));
        assert_eq!(blame.line(4), Some(second));
        assert_eq!(blame.line(5), None);
    }

    #[test]
    fn text_from_stdin_is_not_committed() {
        let blame = parse_blame(sample().as_bytes()).unwrap_or_else(|| panic!("unreadable"));
        let edited = blame.line(2).unwrap_or_else(|| panic!("line 2"));
        assert!(!edited.committed());
        assert_eq!(edited.filename, "g.txt");
    }

    #[test]
    fn a_renamed_file_keeps_each_commits_filename() {
        let blame = parse_blame(sample().as_bytes()).unwrap_or_else(|| panic!("unreadable"));
        let names: Vec<&str> = (0..5)
            .filter_map(|line| blame.line(line))
            .map(|commit| commit.filename.as_str())
            .collect();
        assert_eq!(names, ["f.txt", "f.txt", "g.txt", "f.txt", "f.txt"]);
    }

    #[test]
    fn empty_output_is_an_empty_blame() {
        assert_eq!(parse_blame(b""), Some(Blame::default()));
    }

    #[test]
    fn a_bad_header_or_missing_fields_are_unreadable() {
        assert_eq!(parse_blame(b"nothex 1 1 1\n\tx\n"), None);
        assert_eq!(parse_blame(format!("{A} 1 0 1\n\tx\n").as_bytes()), None);
        assert_eq!(
            parse_blame(format!("{A} 1 1 1\nauthor a\n\tx\n").as_bytes()),
            None
        );
    }

    #[test]
    fn a_cut_at_every_byte_never_panics() {
        let bytes = sample().into_bytes();
        for cut in 0..=bytes.len() {
            if let Some(blame) = parse_blame(&bytes[..cut]) {
                assert!(blame.len() <= 5, "{cut}");
            }
        }
    }

    #[test]
    fn zones_read_both_signs_and_refuse_others() {
        assert_eq!(zone("+0000"), Some(0));
        assert_eq!(zone("+0545"), Some(345));
        assert_eq!(zone("-1000"), Some(-600));
        assert_eq!(zone("0200"), None);
        assert_eq!(zone("+20"), None);
    }

    #[test]
    fn failures_are_told_apart() {
        assert_eq!(
            blame_failure(b"fatal: no such path 'u.txt' in HEAD\n"),
            BlameFailure::Untracked
        );
        assert_eq!(
            blame_failure(b"fatal: no such ref: HEAD\n"),
            BlameFailure::NoCommits
        );
        assert_eq!(
            blame_failure(b"\nfatal: something else\nmore\n"),
            BlameFailure::Other("something else".into())
        );
        assert_eq!(blame_failure(b""), BlameFailure::Other("no message".into()));
    }
}
