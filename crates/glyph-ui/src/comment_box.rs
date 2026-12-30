//! The box a comment for the agent is written in, over the rows the pane
//! keeps free for it.

use std::cell::Cell;

use glyph_editor::{CommentBox as Shown, Editor};
use glyph_render::{ColorSpan, Face, Layer, Rect, Rgba, TextRun, TextSystem};

use crate::code_block::CORNER;
use crate::component::{Component, Frame, Over, Size, clipped, push_clipped};
use crate::hit::{Hit, contains};
use crate::lines::{Lines, Shaped};
use crate::rounded::{Corners, RoundedBox, inset};

const BORDER: f32 = 1.0;
const BAR_WIDTH: f32 = 2.0;
/// Cells between the box's edge and its text.
const PADDING: f32 = 2.0;

/// The title over the text and the keys under it, in one rounded box; a
/// bar caret where the text goes on.
#[derive(Debug, Default)]
pub struct CommentBox {
    /// What was drawn of it last, for the pointer.
    drawn: Cell<Option<Rect>>,
}

impl CommentBox {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            drawn: Cell::new(None),
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn rect(shown: &Shown, first: Rect, frame: &Frame<'_>) -> Rect {
        let width = (shown.cells as f32 + 2.0 * PADDING) * frame.cell_width;
        Rect::new(
            first.x,
            first.y,
            width.min(first.width),
            shown.height() as f32 * frame.line_height,
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn bar(shown: &Shown, first: Rect, frame: &Frame<'_>, shaped: &Shaped<'_>) -> Option<Rect> {
        let (row, char) = shown.caret;
        let x = shaped.get(row + 1)?.carets().x(char);
        Some(Rect::new(
            PADDING.mul_add(frame.cell_width, first.x) + x,
            (row as f32 + 1.0).mul_add(frame.line_height, first.y),
            BAR_WIDTH,
            frame.line_height,
        ))
    }
}

fn colored(lines: &mut Lines, index: usize, text: &str, color: Rgba) {
    let span = ColorSpan {
        bytes: 0..text.len(),
        color,
        face: Face::Regular,
    };
    lines.push_str_colored(index, text, (!text.is_empty()).then_some(span));
}

impl Component for CommentBox {
    fn size(&self, _editor: &Editor, _frame: &Frame<'_>) -> Size {
        Size::Overlay(Over::Workspace)
    }

    fn lines(&self, editor: &Editor, _area: Rect, frame: &Frame<'_>, lines: &mut Lines) {
        let Some(shown) = editor.comment_box() else {
            return;
        };
        let dim = frame.theme.status_inactive_foreground;
        colored(lines, 0, &shown.title, dim);
        for (n, row) in shown.rows.iter().enumerate() {
            lines.push(n + 1, row);
        }
        colored(lines, shown.rows.len() + 1, &shown.hint, dim);
    }

    fn render(
        &self,
        editor: &Editor,
        _area: Rect,
        frame: &Frame<'_>,
        shaped: &Shaped<'_>,
        layer: &mut Layer,
    ) {
        self.drawn.set(None);
        let (Some(shown), Some((first, clip))) = (editor.comment_box(), frame.places.comment)
        else {
            return;
        };
        let at = Self::rect(&shown, first, frame);
        self.drawn.set(clipped(at, clip));
        if let Some(cut) = clipped(at, clip) {
            RoundedBox::new(at, CORNER, Corners::ALL).push(
                &mut layer.under,
                cut,
                frame.theme.border,
            );
        }
        let inner = inset(at, BORDER);
        let Some(cut) = clipped(inner, clip) else {
            return;
        };
        RoundedBox::new(inner, CORNER - BORDER, Corners::ALL).push(
            &mut layer.under,
            cut,
            frame.theme.popup_background,
        );
        layer.text.push(TextRun {
            lines: shaped.lines(),
            origin: (PADDING.mul_add(frame.cell_width, at.x), at.y),
            clip: cut,
            color: frame.theme.foreground,
        });
        if frame.cursor_visible
            && let Some(bar) = Self::bar(&shown, first, frame, shaped)
        {
            push_clipped(&mut layer.over, bar, frame.theme.cursor, cut);
        }
    }

    fn caret(
        &self,
        editor: &Editor,
        _area: Rect,
        frame: &Frame<'_>,
        shaped: &Shaped<'_>,
    ) -> Option<Rect> {
        let shown = editor.comment_box()?;
        let (first, clip) = frame.places.comment?;
        clipped(Self::bar(&shown, first, frame, shaped)?, clip)
    }

    fn hit(
        &self,
        _editor: &Editor,
        _area: Rect,
        _frame: &Frame<'_>,
        _text: &TextSystem,
        point: (f32, f32),
    ) -> Option<Hit> {
        self.drawn
            .get()
            .filter(|&at| contains(at, point))
            .map(|_| Hit::Popup)
    }
}
