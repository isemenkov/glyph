//! The boxes over each view of a conversation: the status of the agent, and
//! under it its tasks in the background.

use std::cell::RefCell;
use std::ops::Range;

use glyph_editor::{AgentStatusBar, AgentStatusRow, AgentTone, Editor, ViewId};
use glyph_render::{Layer, Quad, Rect, Rgba, TextRun, TextSystem};

use crate::code_block::CORNER;
use crate::component::{Component, Frame, Over, Size, clipped};
use crate::hit::{Hit, contains};
use crate::lines::{Lines, Shaped};
use crate::panes::Panes;
use crate::rounded::{Corners, RoundedBox, inset};
use crate::scrollbar;
use crate::theme::Theme;

const BORDER: f32 = 1.0;
/// Cells between the box's edge and its text, and right of the box.
const PADDING: f32 = 1.0;
/// Rows above each box, and above and below its text, as
/// `Editor::agent_status_box` and `agent_tasks_box` count them.
const GAP: f32 = 0.5;
const PADDING_ROWS: f32 = 0.25;
const BAR_HEIGHT: f32 = 1.0 / 3.0;
const DOT: f32 = 0.5;
/// How much of its color the free part of a bar has.
const TRACK: u8 = 0x40;

/// Rounded boxes in the top right corner of each conversation, which let
/// its text shine through: the frame, the dot and the bars are shapes, the
/// words text.
#[derive(Debug, Default)]
pub struct AgentStatusBox {
    /// Each box the last `lines` laid out, for the rest of its frame and
    /// the pointer.
    boxes: RefCell<Vec<Placed>>,
}

#[derive(Debug)]
struct Placed {
    view: ViewId,
    rows: Vec<AgentStatusRow>,
    cells: usize,
    /// The task each row is about, in the box with the tasks.
    tasks: Option<Vec<Option<u64>>>,
    at: Rect,
    /// The view's text area.
    clip: Rect,
    /// Its lines among those of the component, two for each row.
    lines: Range<usize>,
}

impl AgentStatusBox {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Placed {
    /// What lies under a point of the box at the height `y`.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn hit(&self, y: f32) -> Hit {
        let view = self.view;
        let Some(tasks) = &self.tasks else {
            return Hit::AgentStatus { view };
        };
        let line = self.at.height / 2.0f32.mul_add(PADDING_ROWS, tasks.len() as f32);
        let row = ((y - self.at.y) / line - PADDING_ROWS).max(0.0) as usize;
        let task = tasks.get(row).or(tasks.last()).copied().flatten();
        Hit::AgentTasks { view, task }
    }
}

/// Where a box of so many rows and cells goes, `above` rows below the top of
/// the view's text.
#[allow(clippy::cast_precision_loss)]
fn place(rows: usize, cells: usize, above: f32, text: Rect, frame: &Frame<'_>) -> Rect {
    let (cell, line) = (frame.cell_width, frame.line_height);
    let width = 2.0f32.mul_add(PADDING, cells as f32) * cell;
    let height = 2.0f32.mul_add(PADDING_ROWS, rows as f32) * line;
    let right = (text.x + text.width - PADDING * cell).min(scrollbar::bar_x(text));
    Rect::new(
        (right - width).round(),
        (GAP + above).mul_add(line, text.y).round(),
        width.round(),
        height.round(),
    )
}

/// The outline alone, so that what lies under the box shines through.
fn push_frame(quads: &mut Vec<Quad>, at: Rect, color: Rgba, clip: Rect) {
    let outline = RoundedBox::new(at, CORNER, Corners::ALL);
    let (right, bottom) = (at.x + at.width, at.y + at.height);
    let (wide, high) = (at.width - 2.0 * CORNER, at.height - 2.0 * CORNER);
    for part in [
        Rect::new(at.x + CORNER, at.y, wide, BORDER),
        Rect::new(at.x + CORNER, bottom - BORDER, wide, BORDER),
        Rect::new(at.x, at.y + CORNER, BORDER, high),
        Rect::new(right - BORDER, at.y + CORNER, BORDER, high),
        Rect::new(at.x, at.y, CORNER, CORNER),
        Rect::new(right - CORNER, at.y, CORNER, CORNER),
        Rect::new(at.x, bottom - CORNER, CORNER, CORNER),
        Rect::new(right - CORNER, bottom - CORNER, CORNER, CORNER),
    ] {
        if let Some(part) = clipped(part, clip) {
            outline.push(quads, part, color);
        }
    }
}

/// The part of `track` that `share` fills. One narrower than its rounded
/// ends keeps to the shape of the track.
#[allow(clippy::cast_possible_truncation)]
fn push_filled(quads: &mut Vec<Quad>, track: Rect, share: f64, color: Rgba) {
    let width = (track.width * share.clamp(0.0, 1.0) as f32).round();
    if width <= 0.0 {
        return;
    }
    let filled = Rect { width, ..track };
    let outline = if width < track.height { track } else { filled };
    RoundedBox::new(outline, track.height / 2.0, Corners::ALL).push(quads, filled, color);
}

fn color(theme: &Theme, tone: Option<AgentTone>) -> Rgba {
    tone.map_or(theme.foreground, |tone| {
        theme.agent_tone(tone, theme.foreground).0
    })
}

#[allow(clippy::cast_precision_loss)]
fn push_bar(quads: &mut Vec<Quad>, bar: AgentStatusBar, row: Rect, frame: &Frame<'_>) {
    let height = (row.height * BAR_HEIGHT).round().max(1.0);
    let track = Rect::new(
        (bar.cell as f32).mul_add(frame.cell_width, row.x).round(),
        (row.y + (row.height - height) / 2.0).round(),
        (bar.cells as f32 * frame.cell_width).round(),
        height,
    );
    let Rgba([red, green, blue, _]) = frame.theme.agent_muted;
    let free = Rgba::new(red, green, blue, TRACK);
    RoundedBox::new(track, height / 2.0, Corners::ALL).fill(quads, free);
    push_filled(quads, track, bar.share, color(frame.theme, Some(bar.tone)));
}

fn push_dot(quads: &mut Vec<Quad>, tone: AgentTone, row: Rect, frame: &Frame<'_>) {
    let size = (frame.line_height.min(2.0 * frame.cell_width) * DOT).round();
    let at = Rect::new(
        (row.x + (frame.cell_width - size) / 2.0).round(),
        (row.y + (row.height - size) / 2.0).round(),
        size,
        size,
    );
    RoundedBox::new(at, size / 2.0, Corners::ALL).fill(quads, color(frame.theme, Some(tone)));
}

fn push_row(
    shown: &AgentStatusRow,
    row: Rect,
    clip: Rect,
    frame: &Frame<'_>,
    shaped: &Shaped<'_>,
    layer: &mut Layer,
) {
    if let Some(tone) = shown.dot {
        push_dot(&mut layer.under, tone, row, frame);
    }
    if let Some(bar) = shown.bar {
        push_bar(&mut layer.under, bar, row, frame);
    }
    let first = shaped.lines().start;
    let right = shaped.get(1).map_or(0.0, |line| line.width());
    for (n, x, tone) in [
        (0, row.x, shown.left_tone),
        (1, row.x + row.width - right, shown.right_tone),
    ] {
        layer.text.push(TextRun {
            lines: first + n..first + n + 1,
            origin: (x, row.y),
            clip,
            color: color(frame.theme, tone),
        });
    }
}

impl Component for AgentStatusBox {
    fn size(&self, _editor: &Editor, _frame: &Frame<'_>) -> Size {
        Size::Overlay(Over::Panes)
    }

    #[allow(clippy::cast_precision_loss)]
    fn lines(&self, editor: &Editor, area: Rect, frame: &Frame<'_>, lines: &mut Lines) {
        let mut boxes = self.boxes.borrow_mut();
        boxes.clear();
        let start = lines.len();
        for pane in Panes::panes(editor, area, frame) {
            let status = editor.agent_status_box(pane.view);
            let status = status.map(|shown| (shown.rows, shown.cells, None));
            let tasks = editor.agent_tasks_box(pane.view);
            let tasks = tasks.map(|shown| (shown.rows, shown.cells, Some(shown.tasks)));
            let mut above = 0.0;
            for (rows, cells, tasks) in status.into_iter().chain(tasks) {
                let first = lines.len() - start;
                for row in &rows {
                    for text in [&row.left, &row.right] {
                        lines.push(lines.len() - start, text);
                    }
                }
                let at = place(rows.len(), cells, above, pane.text, frame);
                above += 2.0f32.mul_add(PADDING_ROWS, rows.len() as f32) + GAP;
                boxes.push(Placed {
                    view: pane.view,
                    at,
                    clip: pane.text,
                    lines: first..lines.len() - start,
                    rows,
                    cells,
                    tasks,
                });
            }
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn render(
        &self,
        _editor: &Editor,
        _area: Rect,
        frame: &Frame<'_>,
        shaped: &Shaped<'_>,
        layer: &mut Layer,
    ) {
        let start = shaped.lines().start;
        for placed in self.boxes.borrow().iter() {
            let Some(clip) = clipped(placed.at, placed.clip) else {
                continue;
            };
            push_frame(&mut layer.under, placed.at, frame.theme.border, clip);
            let inner = inset(placed.at, BORDER);
            if let Some(cut) = clipped(inner, clip) {
                RoundedBox::new(inner, CORNER - BORDER, Corners::ALL).push(
                    &mut layer.under,
                    cut,
                    frame.theme.agent_status_background,
                );
            }
            let first = start + placed.lines.start;
            for (n, row) in placed.rows.iter().enumerate() {
                let at = Rect::new(
                    PADDING.mul_add(frame.cell_width, placed.at.x),
                    (n as f32 + PADDING_ROWS)
                        .mul_add(frame.line_height, placed.at.y)
                        .round(),
                    placed.cells as f32 * frame.cell_width,
                    frame.line_height,
                );
                let lines = shaped.part(first + 2 * n..first + 2 * n + 2);
                push_row(row, at, clip, frame, &lines, layer);
            }
        }
    }

    fn hit(
        &self,
        _editor: &Editor,
        _area: Rect,
        _frame: &Frame<'_>,
        _text: &TextSystem,
        point: (f32, f32),
    ) -> Option<Hit> {
        self.boxes
            .borrow()
            .iter()
            .find(|placed| contains(placed.at, point) && contains(placed.clip, point))
            .map(|placed| placed.hit(point.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACK: Rect = Rect::new(10.0, 20.0, 100.0, 6.0);

    fn filled(share: f64) -> Vec<Quad> {
        let mut quads = Vec::new();
        push_filled(&mut quads, TRACK, share, Rgba::rgb(1, 2, 3));
        quads
    }

    fn end(quads: &[Quad]) -> f32 {
        let ends = quads.iter().map(|quad| quad.rect.x + quad.rect.width);
        ends.fold(0.0, f32::max)
    }

    #[test]
    fn a_bar_is_filled_to_the_pixel() {
        assert_eq!(filled(0.0), []);
        for (share, right) in [
            (0.01, 11.0),
            (0.5, 60.0),
            (0.645, 75.0),
            (1.0, 110.0),
            (1.4, 110.0),
        ] {
            let quads = filled(share);
            assert!((end(&quads) - right).abs() < 0.01, "{share}");
        }
    }

    #[test]
    fn a_share_too_small_for_round_ends_stays_in_the_track() {
        let quads = filled(0.02);
        assert_eq!(quads.len(), 2);
        for quad in &quads {
            assert!(quad.corner.is_some(), "{quad:?}");
            assert!(quad.rect.x >= TRACK.x && quad.rect.x + quad.rect.width <= 12.01);
        }
    }
}
