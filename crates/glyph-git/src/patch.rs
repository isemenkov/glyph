use std::ffi::OsString;

use crate::{ChangedFile, FileSide, ObjectId};

/// The lines of one file's diff kept at most; the rest are counted.
pub const SHOWN_LINES: usize = 2_000;

/// The diff of `file` in commit `id`. Of a rename or copy its two blobs
/// are compared: `git show` of the new path alone gives a whole new file.
#[must_use]
pub fn patch_args(id: &ObjectId, file: &ChangedFile) -> Vec<OsString> {
    let blob = |side: &Option<FileSide>| side.as_ref().and_then(|side| side.blob.clone());
    let common = ["--no-color", "--no-ext-diff", "--no-textconv"];
    let mut args: Vec<OsString> = Vec::new();
    if let (Some(_), Some(before), Some(new)) = (&file.old, blob(&file.before), blob(&file.new)) {
        args.push("diff".into());
        args.extend(common.map(OsString::from));
        args.extend([before.as_str().into(), new.as_str().into(), "--".into()]);
    } else {
        args.extend(["show", "--format=", "--no-show-signature", "--patch"].map(OsString::from));
        args.extend(common.map(OsString::from));
        args.extend(["--end-of-options".into(), id.as_str().into(), "--".into()]);
        args.push(file.path.clone().into());
    }
    args
}

/// A line of a diff, without its sign and line break.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchLine {
    /// A hunk's header, `@@ -1,2 +1,3 @@ fn main()`.
    Hunk(String),
    Context(String),
    Added(String),
    Deleted(String),
}

/// The diff of one file; no lines when its text did not change.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Patch {
    /// At most `SHOWN_LINES`.
    pub lines: Vec<PatchLine>,
    /// Lines past `SHOWN_LINES`.
    pub more: usize,
    pub added: u64,
    pub deleted: u64,
    pub binary: bool,
}

/// The hunks of `patch_args`' output, its headers left out.
#[must_use]
pub fn parse_patch(out: &[u8]) -> Patch {
    let mut patch = Patch::default();
    let (mut old, mut new) = (0_u64, 0_u64);
    let out = out.strip_suffix(b"\n").unwrap_or(out);
    for line in out.split(|&byte| byte == b'\n') {
        let read = if old == 0 && new == 0 {
            if line.starts_with(b"Binary files ") {
                patch.binary = true;
            }
            let text = text(line);
            let Some(counts) = hunk_counts(&text) else {
                continue;
            };
            (old, new) = counts;
            PatchLine::Hunk(text)
        } else {
            let (sign, rest) = line.split_first().unwrap_or((&b' ', &[]));
            match sign {
                b'+' => {
                    new = new.saturating_sub(1);
                    patch.added += 1;
                    PatchLine::Added(text(rest))
                }
                b'-' => {
                    old = old.saturating_sub(1);
                    patch.deleted += 1;
                    PatchLine::Deleted(text(rest))
                }
                b' ' => {
                    old = old.saturating_sub(1);
                    new = new.saturating_sub(1);
                    PatchLine::Context(text(rest))
                }
                _ => continue,
            }
        };
        if patch.lines.len() < SHOWN_LINES {
            patch.lines.push(read);
        } else {
            patch.more += 1;
        }
    }
    patch
}

fn text(line: &[u8]) -> String {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    String::from_utf8_lossy(line).into_owned()
}

/// The old and new lines of the hunk `@@ -a,b +c,d @@` starts.
fn hunk_counts(line: &str) -> Option<(u64, u64)> {
    let (old, rest) = line.strip_prefix("@@ -")?.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let count = |range: &str| match range.split_once(',') {
        Some((_, count)) => count.parse().ok(),
        None => Some(1),
    };
    Some((count(old)?, count(new)?))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::FileChange;

    const A: &str = "5abd101ad1b642c3e35bd7cb9c93649d01c4b65d";
    const B: &str = "f795d0424397ee90d281d1b83d0cf18828665e49";
    const C: &str = "0746594760bc3a6f99138a60d605690254c70435";

    fn id(hex: &str) -> ObjectId {
        ObjectId::parse(hex).unwrap_or_else(|| panic!("{hex}"))
    }

    #[test]
    fn a_rename_compares_blobs_and_others_name_the_path() {
        let mut file = ChangedFile {
            change: FileChange::Modified,
            path: PathBuf::from("b"),
            old: None,
            new: Some(FileSide { blob: Some(id(B)) }),
            before: Some(FileSide { blob: Some(id(A)) }),
            added: None,
            deleted: None,
        };
        let args = patch_args(&id(C), &file);
        assert_eq!(args[0], "show");
        assert!(args.ends_with(&["--end-of-options".into(), C.into(), "--".into(), "b".into()]));
        file.change = FileChange::Renamed;
        file.old = Some(PathBuf::from("a"));
        let args = patch_args(&id(C), &file);
        assert_eq!(args[0], "diff");
        assert!(args.ends_with(&[A.into(), B.into(), "--".into()]));
    }

    #[test]
    fn hunks_are_read_and_headers_left_out() {
        let out = b"diff --git a/x b/x\nindex 1..2 100644\n--- a/x\n+++ b/x\n@@ -1,3 +1,3 @@ fn a()\n one\n--- two\n+++ TWO\r\n \n@@ -9 +9,0 @@\n-nine\n\\ No newline at end of file\n";
        assert_eq!(
            parse_patch(out),
            Patch {
                lines: vec![
                    PatchLine::Hunk("@@ -1,3 +1,3 @@ fn a()".into()),
                    PatchLine::Context("one".into()),
                    PatchLine::Deleted("-- two".into()),
                    PatchLine::Added("++ TWO".into()),
                    PatchLine::Context(String::new()),
                    PatchLine::Hunk("@@ -9 +9,0 @@".into()),
                    PatchLine::Deleted("nine".into()),
                ],
                more: 0,
                added: 1,
                deleted: 2,
                binary: false,
            }
        );
    }

    #[test]
    fn a_binary_file_and_no_change_have_no_lines() {
        let binary = parse_patch(b"diff --git a/x b/x\nBinary files a/x and b/x differ\n");
        assert!(binary.binary && binary.lines.is_empty());
        assert_eq!(parse_patch(b""), Patch::default());
    }

    #[test]
    fn lines_past_the_limit_are_counted() {
        let count = SHOWN_LINES + 4;
        let out = format!("@@ -0,0 +1,{count} @@\n{}", "+x\n".repeat(count));
        let patch = parse_patch(out.as_bytes());
        assert_eq!(patch.lines.len(), SHOWN_LINES);
        assert_eq!(patch.more, 5);
        assert_eq!(patch.added, count as u64);
    }
}
