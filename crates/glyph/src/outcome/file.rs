use std::io;
use std::path::PathBuf;

use glyph_editor::{DocumentId, Place};

use crate::files::disk::{Checked, SaveDone};
use crate::files::file::Loaded;
use crate::files::file_op::FileOpDone;
use crate::files::follow::FileKey;
use crate::files::list_dir::DirListed;
use crate::files::preview::PreviewDone;
use crate::files::watch::Changed;

/// A document's file read again by `hex_toggle`.
#[derive(Debug)]
pub(crate) struct RereadDone {
    pub(crate) window: glyph_editor::WindowId,
    pub(crate) document: DocumentId,
    pub(crate) version: u64,
    pub(crate) path: PathBuf,
    /// `None` for a file over the dump's limit.
    pub(crate) result: io::Result<Option<Loaded>>,
}

/// What the file system jobs read, wrote or listed.
#[derive(Debug)]
pub(crate) enum FileOutcome {
    /// `project` is the root the document records once it opens.
    Opened {
        /// The window the open was asked in.
        window: glyph_editor::WindowId,
        /// The switch count when it was asked; an open asked in a project
        /// left since is dropped.
        epoch: u64,
        path: PathBuf,
        place: Place,
        result: io::Result<Loaded>,
        project: Option<PathBuf>,
    },
    Reread(RereadDone),
    Saved(SaveDone),
    Checked(Vec<Checked>),
    /// The watcher of the open files saw a change.
    Watched(Changed<FileKey>),
    /// The undo histories queued were written.
    UndoKept(io::Result<()>),
    DirListed(DirListed),
    /// A directory's entries for path completion, for `seq`.
    PathListed {
        seq: u64,
        entries: Vec<glyph_editor::DirEntry>,
    },
    Previewed(PreviewDone),
    /// A batch's operations with directory targets resolved.
    FileOpsResolved {
        op: u64,
        ops: Vec<glyph_editor::FileOp>,
    },
    FileOps(FileOpDone),
}
