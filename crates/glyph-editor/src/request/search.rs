use std::path::PathBuf;

use glyph_core::Rope;

use crate::document::DocumentId;
use crate::picker::{GrepOptions, Items, Narrow, PickerId, PickerKind};

/// Matches, words, file lists and rankings, worked out off the UI
/// thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchRequest {
    /// Every match of `pattern` in `text`, the document's text at
    /// `version`, at most `HIT_CAP`; the answer goes to
    /// `Editor::search_result` with `generation`.
    FindAll {
        document: DocumentId,
        version: u64,
        generation: u64,
        pattern: String,
        text: Rope,
    },
    /// The match a `/` or `?` prompt goes to with `pattern` from the char
    /// `from` of `text`, `backward` for `?`, scanning at most `bound`
    /// bytes; the answer goes to `Editor::prompt_result` with
    /// `generation`. Wanted while `Editor::prompt_searches` lists
    /// `generation`.
    FindPrompt {
        generation: u64,
        pattern: String,
        text: Rope,
        from: usize,
        backward: bool,
        bound: usize,
    },
    /// The words of `text`, the document's text at `version`; the answer
    /// goes to `Editor::words_result`.
    IndexWords {
        document: DocumentId,
        version: u64,
        text: Rope,
    },
    /// The files under `root` for the file picker, as paths relative to
    /// it; the answers go to `Editor::picker_items` and
    /// `Editor::picker_error` with `picker`.
    ListFiles { picker: PickerId, root: PathBuf },
    /// The lines matching `pattern` with `options` in the files under
    /// `root` the file picker lists, at most `GREP_CAP` matches; the
    /// files of `documents` searched in their text, not on disk; binary
    /// files skipped. Stops the search running. The answers go to
    /// `Editor::grep_result` with `picker` and `search`.
    Grep {
        picker: PickerId,
        search: u64,
        root: PathBuf,
        pattern: String,
        options: GrepOptions,
        documents: Vec<(PathBuf, Rope)>,
    },
    /// Stop the search running for `picker`.
    CancelGrep { picker: PickerId },
    /// `picker::rank_after` of `items` for `query` after `narrow`, the
    /// ranking shown; the answer goes to `Editor::picker_ranked` with
    /// `picker` and `generation`.
    RankPicker {
        picker: PickerId,
        generation: u64,
        query: String,
        kind: PickerKind,
        items: Items,
        narrow: Option<Narrow>,
    },
}
