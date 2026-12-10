use std::ops::RangeInclusive;
use std::path::PathBuf;

use crate::register::{ClipText, SelectionTarget};
use crate::window::WindowId;

/// Windows, the clipboard and the desktop around the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiRequest {
    /// Exit once running saves finish, unless `force` is false and a
    /// document is still modified then.
    Quit {
        force: bool,
    },
    /// Open an OS window for the editor window just made.
    NewWindow {
        window: WindowId,
    },
    /// Close the OS window of an editor window that is gone.
    CloseWindow {
        window: WindowId,
    },
    OpenLog,
    /// Report the session's frame and job timings, then start over.
    ProfileReport,
    /// Offer `text` to other apps as `target`.
    SetSelection {
        target: SelectionTarget,
        text: ClipText,
    },
    /// Read `target`'s text; the answer goes to `Editor::paste_result`
    /// with `seq`, and input waits until then.
    Paste {
        target: SelectionTarget,
        seq: u64,
    },
    /// Find how to show `path`: relative to its repository's root, else
    /// to the working directory when under it, else absolute; the answer
    /// goes to `Editor::location_result` with `lines`, 1-based.
    CopyLocation {
        path: PathBuf,
        lines: Vec<RangeInclusive<usize>>,
    },
    /// Open the `http` or `https` link `url` in the browser.
    OpenUrl {
        url: String,
    },
    /// Use the theme `name` until the next config reload.
    SetTheme {
        name: String,
    },
}
