//! The bytes a document's undo history is kept as between runs.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use glyph_core::{History, HistoryError, Limits, Revision, Rope};

/// Revisions last edited longer ago are not kept.
pub const UNDO_AGE: Duration = Duration::from_hours(90 * 24);
/// The largest file; the oldest revisions go until a history fits.
pub const UNDO_BYTES: usize = 16 * 1024 * 1024;

const MAGIC: &[u8] = b"glyph-undo 1\n";
/// The magic line, the text's length and hash, and the history's hash.
pub const UNDO_HEADER: usize = MAGIC.len() + 3 * size_of::<u64>();

/// The FNV-1a 64-bit hash of `parts` one after the other.
#[must_use]
pub fn fnv<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> u64 {
    parts
        .into_iter()
        .flatten()
        .fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

fn text_hash(text: &Rope) -> u64 {
    fnv(text.chunks().map(str::as_bytes))
}

/// A document's undo history to keep for the next run, with the text it
/// is at and the revision its file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoSnapshot {
    pub path: PathBuf,
    pub(crate) text: Rope,
    pub(crate) history: History,
    pub(crate) saved: Revision,
}

impl UndoSnapshot {
    /// The file's bytes, at most `UNDO_HEADER + UNDO_BYTES`: the history at
    /// the saved revision, so edits not saved are a step forward. `None`
    /// when no revision is left to keep.
    ///
    /// # Errors
    ///
    /// `HistoryError` when the history is not at the text.
    pub fn encode(&self, now: SystemTime) -> Result<Option<Vec<u8>>, HistoryError> {
        let (mut history, mut text) = (self.history.clone(), self.text.clone());
        history.jump_to(self.saved, &mut text)?;
        let limits = Limits {
            bytes: UNDO_BYTES,
            oldest: now.checked_sub(UNDO_AGE).unwrap_or(SystemTime::UNIX_EPOCH),
        };
        Ok(history.to_bytes(limits).map(|history| {
            let mut bytes = Vec::with_capacity(UNDO_HEADER + history.len());
            bytes.extend_from_slice(MAGIC);
            for number in [
                text.len_bytes() as u64,
                text_hash(&text),
                fnv([history.as_slice()]),
            ] {
                bytes.extend_from_slice(&number.to_le_bytes());
            }
            bytes.extend_from_slice(&history);
            bytes
        }))
    }
}

/// The history in the bytes of a file kept for `text`; `None` for another
/// text, another version of the format or damaged bytes.
#[must_use]
pub fn decode_undo(bytes: &[u8], text: &Rope) -> Option<History> {
    let ([len, text_is, history_is], history) = parts(bytes)?;
    if len != text.len_bytes() as u64 || text_is != text_hash(text) || history_is != fnv([history])
    {
        return None;
    }
    History::from_bytes(history)
        .ok()
        .filter(|history| history.len_chars() == text.len_chars())
}

fn parts(bytes: &[u8]) -> Option<([u64; 3], &[u8])> {
    let mut rest = bytes.strip_prefix(MAGIC)?;
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let (first, after) = rest.split_first_chunk()?;
        *number = u64::from_le_bytes(*first);
        rest = after;
    }
    Some((numbers, rest))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use glyph_core::{ChangeSet, Edit, EditTime, Selection, Transaction};

    use super::*;

    /// `ab` typed as two revisions, `saved` of them in the file.
    fn snapshot(saved: usize) -> UndoSnapshot {
        let mut text = Rope::new();
        let mut history = History::new(0);
        for (at, typed) in ["a", "b"].into_iter().enumerate() {
            let changes = ChangeSet::from_edits(at, [Edit::insert(at, typed)]).unwrap();
            let now = EditTime {
                instant: Instant::now(),
                clock: SystemTime::now(),
            };
            history.seal();
            history
                .apply(
                    &Transaction::new(changes),
                    &Selection::point(at),
                    &mut text,
                    now,
                )
                .unwrap();
        }
        UndoSnapshot {
            path: PathBuf::from("/a"),
            text,
            history,
            saved: Revision::new(saved),
        }
    }

    fn encoded(saved: usize) -> Vec<u8> {
        snapshot(saved).encode(SystemTime::now()).unwrap().unwrap()
    }

    #[test]
    fn the_hash_is_fnv_1a() {
        assert_eq!(fnv([]), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv([b"foobar".as_slice()]), 0x8594_4171_f739_67e8);
        assert_eq!(
            fnv([b"foo".as_slice(), b"bar"]),
            fnv([b"foobar".as_slice()])
        );
    }

    #[test]
    fn the_history_comes_back_at_the_saved_text() {
        let mut text = Rope::from_str("a");
        let mut history = decode_undo(&encoded(1), &text).unwrap();
        assert_eq!(history.current(), Revision::new(1));
        history.redo(&mut text).unwrap();
        assert_eq!(text, "ab");
    }

    #[test]
    fn another_text_has_no_history() {
        let bytes = encoded(2);
        for (text, matches) in [("ab", true), ("ac", false), ("abc", false), ("", false)] {
            let text = Rope::from_str(text);
            assert_eq!(decode_undo(&bytes, &text).is_some(), matches);
        }
    }

    #[test]
    fn damaged_bytes_have_no_history() {
        let (bytes, text) = (encoded(2), Rope::from_str("ab"));
        for len in 0..bytes.len() {
            assert_eq!(decode_undo(&bytes[..len], &text), None, "{len}");
        }
        for at in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[at] ^= 1;
            assert_eq!(decode_undo(&damaged, &text), None, "{at}");
        }
    }

    #[test]
    fn a_history_of_old_edits_is_not_kept() {
        let later = SystemTime::now() + UNDO_AGE;
        let kept = |now| snapshot(2).encode(now).unwrap().is_some();
        assert!(kept(later - Duration::from_mins(1)));
        assert!(!kept(later + Duration::from_mins(1)));
    }

    #[test]
    fn revisions_are_kept_90_days_and_the_header_has_37_bytes() {
        assert_eq!(UNDO_AGE.as_secs(), 7_776_000);
        assert_eq!(UNDO_HEADER, 37);
    }

    #[test]
    fn a_history_is_kept_up_to_16_mib() {
        assert_eq!(UNDO_BYTES, 16_777_216);
    }
}
