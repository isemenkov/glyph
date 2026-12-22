use std::path::PathBuf;

use glyph_core::{Revision, Rope};
use glyph_git::ObjectId;
use glyph_syntax::Grammar;

use super::Place;
use crate::document::DocumentId;
use crate::file_ops::FileOp;
use crate::picker::PickerId;
use crate::undo_file::UndoSnapshot;

/// Reading, writing, listing and previewing files, local or remote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileRequest {
    /// `path` as typed: absolute, relative to the working directory or
    /// starting with `~/`; the text goes to `Editor::open_file` with
    /// `place`.
    Open { path: PathBuf, place: Place },
    /// The file of the document at `version`, read again as its hex dump
    /// with `hex`, else as text; the text goes to `Editor::replace_file`.
    Reread {
        document: DocumentId,
        version: u64,
        path: PathBuf,
        hex: bool,
    },
    /// `version` and `revision` are the document's version and history
    /// revision `text` was taken at; the history is sealed then, so later
    /// edits start a new revision. `force` writes over a file changed on
    /// disk. `rename` saves to `path` as typed, which the document takes on
    /// success; an existing file there is kept unless `force`.
    Save {
        document: DocumentId,
        version: u64,
        revision: Revision,
        path: PathBuf,
        text: Rope,
        force: bool,
        rename: bool,
    },
    /// The undo history of a closed document, kept for when its file is
    /// opened again.
    KeepUndo(Box<UndoSnapshot>),
    /// The entries of `dir`, which a path before the cursor names, at
    /// most `PATH_ENTRIES`; the answer goes to `Editor::path_dir_result`
    /// with `seq`, empty when the directory cannot be read.
    ListPathDir { seq: u64, dir: PathBuf },
    /// The entries of `dir` for the explorer `explorer`, sorted with
    /// `explorer::sort_entries`, hidden and ignored ones left out unless
    /// `hidden`; the answers go to `Editor::explorer_listed` and
    /// `Editor::explorer_list_failed` with `explorer` and `generation`.
    ListDir {
        explorer: PickerId,
        generation: u64,
        dir: PathBuf,
        hidden: bool,
    },
    /// The entries of the directory `path` for the explorer's preview,
    /// one name per line; the answer goes to `Editor::preview_result` as
    /// `PreviewFile::Listing`.
    PreviewDir {
        picker: PickerId,
        generation: u64,
        path: PathBuf,
        hidden: bool,
    },
    /// The operations of batch `op` with each target that is a directory
    /// taken as the place in it under the source's name; the answer goes
    /// to `Editor::file_ops_resolved`.
    ResolveFileOps { op: u64, ops: Vec<FileOp> },
    /// Carry out batch `op` in order, stopping at the first error, never
    /// writing over an entry; the outcome goes to `Editor::file_ops_done`
    /// and the matching language servers hear of what was done.
    FileOp { op: u64, ops: Vec<FileOp> },
    /// The closed file at `path` for the preview of `picker`'s selected
    /// row; the text goes to `Editor::preview_result` with `picker` and
    /// `generation` and, when `wants_colors` says so, its parse with
    /// `grammar` then to `Editor::preview_colors`.
    Preview {
        picker: PickerId,
        generation: u64,
        path: PathBuf,
        grammar: Option<Grammar>,
    },
    /// The diff of `path` in the repository at `root` for the preview of
    /// `picker`'s selected row, `old` the path before a rename: staged
    /// when `staged`, else of the work tree. The text goes to
    /// `Editor::preview_result` with `picker` and `generation`.
    PreviewDiff {
        picker: PickerId,
        generation: u64,
        root: PathBuf,
        path: PathBuf,
        old: Option<PathBuf>,
        staged: bool,
    },
    /// The file `path` (absolute) of the repository at `root` as the
    /// object `blob` holds it, `None` for a submodule, for the preview of
    /// `picker`'s selected row; the text goes to `Editor::preview_result`
    /// with `picker` and `generation`, then its parse with `grammar` to
    /// `Editor::preview_colors`.
    PreviewCommit {
        picker: PickerId,
        generation: u64,
        root: PathBuf,
        path: PathBuf,
        blob: Option<ObjectId>,
        grammar: Option<Grammar>,
    },
    /// The files and changes of the stash of commit `id` of the
    /// repository at `root`, for the preview of `picker`'s selected row;
    /// the text goes to `Editor::preview_result` with `picker`,
    /// `generation` and `root` as its path.
    PreviewStash {
        picker: PickerId,
        generation: u64,
        root: PathBuf,
        id: ObjectId,
    },
    /// The parse with `grammar` of `text`, the kept preview of `path`
    /// whose earlier parse was stopped; the answer goes to
    /// `Editor::preview_colors` with `picker` and `generation`.
    PreviewColors {
        picker: PickerId,
        generation: u64,
        path: PathBuf,
        grammar: Grammar,
        text: Rope,
    },
}
