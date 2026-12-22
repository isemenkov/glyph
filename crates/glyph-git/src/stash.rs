use crate::ObjectId;

/// Set for the calls that write a stash or the work tree from one: git
/// runs its own pathspecs, which literal ones would break, and Git LFS
/// files come back with their content.
pub const STASH_ENV: &[(&str, &str)] = &[("GIT_TERMINAL_PROMPT", "0"), ("LC_ALL", "C")];

/// The newest stash's commit; exits 1 without a stash.
pub const STASH_TOP_ARGS: &[&str] = &["rev-parse", "--verify", "--quiet", "refs/stash"];

/// Each stash's commit, time and reflog message, newest first, every
/// field ended by a NUL.
pub const STASH_LIST_ARGS: &[&str] = &[
    "stash",
    "list",
    "--no-show-signature",
    "-z",
    "--format=%H%x00%ct%x00%gs",
];

/// One stash, as `git stash list` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stash {
    /// The `n` of `stash@{n}`, 0 the newest.
    pub index: usize,
    pub id: ObjectId,
    /// The branch it was made on; `None` on a detached `HEAD` or when its
    /// message is not one `git stash push` writes.
    pub branch: Option<String>,
    /// The message given, or the commit it was made at.
    pub message: String,
    /// Unix seconds.
    pub time: i64,
}

/// What is done with a stash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StashStep {
    Apply,
    /// Apply it, then drop it unless that left conflicts.
    Pop,
    Drop,
}

/// `git stash push`; an empty `message` leaves git's own.
#[must_use]
pub fn stash_push_args(message: &str, untracked: bool) -> Vec<String> {
    let mut args = vec!["stash".to_owned(), "push".to_owned()];
    args.push(if untracked {
        "--include-untracked".to_owned()
    } else {
        "--no-include-untracked".to_owned()
    });
    if !message.is_empty() {
        args.extend(["-m".to_owned(), message.to_owned()]);
    }
    args
}

/// `step` on `stash`, its index read just before: only an apply takes a
/// commit.
#[must_use]
pub fn stash_step_args(step: StashStep, stash: &Stash) -> [String; 3] {
    let (name, which) = match step {
        StashStep::Apply => ("apply", stash.id.to_string()),
        StashStep::Pop => ("pop", format!("stash@{{{}}}", stash.index)),
        StashStep::Drop => ("drop", format!("stash@{{{}}}", stash.index)),
    };
    ["stash".to_owned(), name.to_owned(), which]
}

/// The files a stash changed, untracked ones too, then their diffs.
#[must_use]
pub fn stash_show_args(id: &ObjectId) -> Vec<String> {
    [
        "stash",
        "show",
        "--include-untracked",
        "--stat",
        "-p",
        "--no-color",
        "--no-ext-diff",
        "-M",
        id.as_str(),
    ]
    .map(String::from)
    .to_vec()
}

/// The stashes in the output of `STASH_LIST_ARGS`; `None` when a record
/// is cut or has no commit or time.
#[must_use]
pub fn parse_stashes(out: &[u8]) -> Option<Vec<Stash>> {
    if out.is_empty() {
        return Some(Vec::new());
    }
    let out = out.strip_suffix(b"\0").unwrap_or(out);
    let fields: Vec<&[u8]> = out.split(|&byte| byte == 0).collect();
    let (records, []) = fields.as_chunks::<3>() else {
        return None;
    };
    records
        .iter()
        .enumerate()
        .map(|(index, [id, time, message])| {
            let (branch, message) = split_message(&String::from_utf8_lossy(message));
            Some(Stash {
                index,
                id: ObjectId::parse(std::str::from_utf8(id).ok()?)?,
                branch,
                message,
                time: std::str::from_utf8(time).ok()?.parse().ok()?,
            })
        })
        .collect()
}

/// `On main: message` and `WIP on main: 1a2b3c4 subject` split into the
/// branch and the rest; any other message is kept whole.
fn split_message(text: &str) -> (Option<String>, String) {
    let split = text
        .strip_prefix("WIP on ")
        .or_else(|| text.strip_prefix("On "))
        .and_then(|rest| rest.split_once(": "));
    match split {
        Some(("(no branch)", message)) => (None, message.to_owned()),
        Some((branch, message)) => (Some(branch.to_owned()), message.to_owned()),
        None => (None, text.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "5abd101ad1b642c3e35bd7cb9c93649d01c4b65d";
    const B: &str = "f795d0424397ee90d281d1b83d0cf18828665e49";

    fn stash(index: usize, id: &str, branch: Option<&str>, message: &str, time: i64) -> Stash {
        Stash {
            index,
            id: ObjectId::parse(id).unwrap_or_else(|| panic!("{id}")),
            branch: branch.map(str::to_owned),
            message: message.to_owned(),
            time,
        }
    }

    #[test]
    fn push_lines() {
        assert_eq!(
            stash_push_args("", true).join(" "),
            "stash push --include-untracked"
        );
        assert_eq!(
            stash_push_args("-x: half done", false),
            [
                "stash",
                "push",
                "--no-include-untracked",
                "-m",
                "-x: half done"
            ]
        );
    }

    #[test]
    fn only_an_apply_goes_by_the_commit() {
        let stash = stash(2, A, None, "x", 1);
        let line = |step| stash_step_args(step, &stash).join(" ");
        assert_eq!(line(StashStep::Apply), format!("stash apply {A}"));
        assert_eq!(line(StashStep::Pop), "stash pop stash@{2}");
        assert_eq!(line(StashStep::Drop), "stash drop stash@{2}");
    }

    #[test]
    fn the_list_is_read_newest_first() {
        let out =
            format!("{A}\x0020\x00On feature/x: fix: it\0{B}\x0010\x00WIP on main: 1a2b3c4 b\0");
        assert_eq!(
            parse_stashes(out.as_bytes()),
            Some(vec![
                stash(0, A, Some("feature/x"), "fix: it", 20),
                stash(1, B, Some("main"), "1a2b3c4 b", 10),
            ])
        );
        assert_eq!(parse_stashes(b""), Some(Vec::new()));
    }

    #[test]
    fn a_message_not_of_push_is_kept_whole() {
        assert_eq!(split_message("On (no branch): x"), (None, "x".to_owned()));
        assert_eq!(split_message("On the way"), (None, "On the way".to_owned()));
        assert_eq!(
            split_message("made by hand"),
            (None, "made by hand".to_owned())
        );
        let empty = format!("{A}\x0020\x00\0");
        assert_eq!(
            parse_stashes(empty.as_bytes()),
            Some(vec![stash(0, A, None, "", 20)])
        );
    }

    #[test]
    fn a_cut_or_odd_record_is_no_list() {
        for out in [
            format!("{A}\x0020"),
            "nothash\x0020\0x\0".to_owned(),
            format!("{A}\0soon\0x\0"),
        ] {
            assert_eq!(parse_stashes(out.as_bytes()), None, "{out:?}");
        }
    }
}
