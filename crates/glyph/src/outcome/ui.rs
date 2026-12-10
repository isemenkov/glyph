use std::ops::RangeInclusive;

use glyph_render::{Image, TextSystem};

use super::Outcome;
use crate::activity::ActivityEvent;
use crate::clipboard::ClipboardEvent;

/// Fonts, the clipboard, pictures and the desktop around the window.
#[derive(Debug)]
pub(crate) enum UiOutcome {
    Fonts(Result<Box<TextSystem>, String>),
    Clipboard(ClipboardEvent),
    Logo(glyph_editor::WindowId, Result<Image, String>),
    /// The logo resized to a width and height in physical pixels.
    LogoResized(glyph_editor::WindowId, (u32, u32), Result<Image, String>),
    /// The theme `:theme` asked for, as its `seq`-th switch.
    ThemeRead {
        seq: u64,
        name: String,
        result: Result<Box<glyph_config::Theme>, Vec<String>>,
    },
    /// The path a location reference shows, for `lines`.
    Located {
        path: Result<String, String>,
        lines: Vec<RangeInclusive<usize>>,
    },
    /// Whether the browser opener started; `Err` is the message to show.
    LinkOpened(Result<(), String>),
    /// Work that shows started, went on or ended.
    Activity(ActivityEvent),
}

impl From<ClipboardEvent> for Outcome {
    fn from(event: ClipboardEvent) -> Self {
        Self::Ui(UiOutcome::Clipboard(event))
    }
}
