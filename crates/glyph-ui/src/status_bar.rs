use glyph_core::Range;
use glyph_editor::remote::RemoteStatus;
use glyph_editor::{
    Diagnostic, Editor, Focus, Hits, INSERT_REGISTER, Mode, Prompt, Severity, ViewId,
    cursor_position, grapheme_column,
};
use glyph_render::{Layer, Rect, TextRun};

use crate::component::{Component, Frame, Size, is_empty, push_clipped};
use crate::icons::Icon;
use crate::lines::{Lines, Shaped};

const PADDING: (f32, f32) = (8.0, 2.0);
/// The mark of a language server in trouble, with icons off.
const SERVER_MARK: &str = "LSP!";

/// How the host of a remote Glyph is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostState {
    /// Connected or connecting.
    Up,
    /// It does not answer.
    Silent,
    Down,
}

/// One view's status line, the row at the bottom of its pane. For the
/// focused view: mode, the project's name (none for no project), file,
/// the modified and read-only icons (`[+]` and
/// `[RO]` with icons off) and the repository's branch
/// (`(1a2b3c4)` detached, `(no commits)` unborn) and the operation
/// stopped there (`MERGING`, `REBASING 2/5`, `CHERRY-PICKING`,
/// `REVERTING`) in `conflict` on the left; on the right a mark in
/// `diagnostic-error` while a language server of the file is in trouble
/// or has an error not seen yet, error and warning counts (`E2 W1`),
/// `recording @` while a macro is recorded into that register, pending
/// keys (with a prompt's `C-r` waiting for a register name), the search hit count (`3/12` on a hit, `12` off one, `100000+`
/// when capped, `…` while stale), the primary range and the range count
/// (`2/5`) when there is more than one range, cursor position, the
/// language's name, encoding and line ending, after the host
/// of a remote Glyph (`connecting to <host>…`, `<host> disconnected` in
/// `diagnostic-error`, or `<host> is not answering  12s` in
/// `diagnostic-warning`), dimmed. The commit
/// message document shows as `commit`, the prompt to an agent as what the
/// agent is and does, how much of its limits and context is used, and the
/// price and tokens (the first to go where there is no room; alone while a
/// box over the conversation says the rest), with its keys in place of the language, encoding and
/// line ending. A conversation with an agent that waits for the user
/// elsewhere stands before the right text, cut to the room there is, and
/// takes that of the language, encoding and line ending. A view waiting
/// for the file of a restored session shows as that file. For another
/// view only the file with its marks and the cursor position, dimmed.
#[derive(Debug, Clone, Copy)]
pub struct StatusBar {
    view: ViewId,
}

impl StatusBar {
    #[must_use]
    pub const fn new(view: ViewId) -> Self {
        Self { view }
    }

    /// The height of a status line.
    #[must_use]
    pub fn height(line_height: f32) -> f32 {
        line_height + 2.0 * PADDING.1
    }

    /// The left and the right text, marks as icons with `icons`; empty
    /// for a view that does not exist.
    #[must_use]
    pub fn texts(editor: &Editor, id: ViewId, icons: bool) -> (String, String) {
        Self::texts_with(editor, id, icons, usize::MAX)
    }

    /// As `texts`, with at most the first `usage` parts about the limits,
    /// the context and the price of an agent.
    fn texts_with(editor: &Editor, id: ViewId, icons: bool, usage: usize) -> (String, String) {
        let Some((view, document)) = editor
            .view(id)
            .ok()
            .and_then(|view| Some((view, editor.document(view.document()).ok()?)))
        else {
            return (String::new(), String::new());
        };
        let agent = editor.agent_status(view.document());
        let file = match (&agent, editor.git_message_name(view.document())) {
            (Some(agent), _) => std::iter::once(&agent.text)
                .filter(|text| !text.is_empty())
                .chain(agent.usage.iter().take(usage))
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" · "),
            (None, Some(name)) => name.to_owned(),
            (None, None) => editor.waiting_name(id).unwrap_or_else(|| document.name()),
        };
        let text = document.text().slice(..);
        let selection = view.selection();
        let pos = cursor_position(text, selection.primary());
        let line = text.char_to_line(pos) + 1;
        let column = grapheme_column(text, pos) + 1;
        let mut marks = String::new();
        for (icon, shown) in [
            (Icon::Modified, document.is_modified()),
            (Icon::ReadOnly, document.read_only().is_some()),
        ] {
            if shown {
                marks.push(' ');
                marks.push_str(icon.show(icons));
            }
        }
        if editor.focused_on() != Focus::View(id) {
            return (format!("{file}{marks}"), format!("{line}:{column}"));
        }
        let mode = match editor.mode() {
            Mode::Normal => "NOR",
            Mode::Select => "SEL",
            Mode::Insert => "INS",
        };
        let ending = document.line_ending().name();
        let encoding = document.encoding().name();
        let pending = editor.pending();
        let mut parts = Vec::with_capacity(8);
        if let Some(counts) = counts(document.diagnostics()) {
            parts.push(counts);
        }
        if let Some(register) = editor.recording_macro() {
            parts.push(format!("recording {register}"));
        }
        if !pending.is_empty() {
            parts.push(pending.to_string());
        }
        if editor.prompt().is_some_and(Prompt::naming_register) {
            parts.push(INSERT_REGISTER.to_string());
        }
        if let Some(hits) = editor.search_hits() {
            parts.push(hit_count(hits, selection.primary()));
        }
        if selection.len() > 1 {
            parts.push(format!(
                "{}/{}",
                selection.primary_index() + 1,
                selection.len()
            ));
        }
        parts.push(format!("{line}:{column}"));
        if let Some(agent) = &agent {
            if !agent.hints.is_empty() {
                parts.push(agent.hints.clone());
            }
        } else if editor.agent_waiting().is_none() {
            if let Some(language) = document.language() {
                parts.push(language.to_owned());
            }
            parts.push(encoding.to_owned());
            parts.push(ending.to_owned());
        }
        let branch = editor
            .git_head_label(view.document())
            .map_or_default(|label| format!("  {label}"));
        let project = editor
            .project_name()
            .map_or_default(|name| format!("{name}  "));
        (
            format!("{mode}  {project}{file}{marks}{branch}"),
            parts.join("  "),
        )
    }

    /// The operation stopped in the focused view's repository, drawn
    /// after the left text; `None` for another view.
    #[must_use]
    pub fn operation(editor: &Editor, id: ViewId) -> Option<String> {
        if editor.focused_on() != Focus::View(id) {
            return None;
        }
        editor.git_operation_label(editor.view(id).ok()?.document())
    }

    /// The mark of the focused view's language servers, drawn before the
    /// right text; `None` for another view.
    #[must_use]
    pub fn server_mark(editor: &Editor, id: ViewId, icons: bool) -> Option<&'static str> {
        let trouble = editor.focused_on() == Focus::View(id)
            && editor.server_trouble(editor.view(id).ok()?.document());
        trouble.then(|| {
            if icons {
                Icon::Error.show(true)
            } else {
                SERVER_MARK
            }
        })
    }

    /// The conversations with an agent that wait for the user elsewhere,
    /// drawn between the left text and the rest; `None` for a view without
    /// the focus.
    #[must_use]
    pub fn waiting(editor: &Editor, id: ViewId) -> Option<String> {
        (editor.focused_on() == Focus::View(id))
            .then(|| editor.agent_waiting())
            .flatten()
    }

    /// The host segment of a remote Glyph's focused view, and how the
    /// host is.
    #[must_use]
    pub fn remote(editor: &Editor, id: ViewId) -> Option<(String, HostState)> {
        if editor.focused_on() != Focus::View(id) {
            return None;
        }
        let remote = editor.remote()?;
        if let Some((silent, seconds)) = editor.activities().silent() {
            return Some((format!("{silent}  {seconds}s"), HostState::Silent));
        }
        Some(match remote.status {
            RemoteStatus::Connected => (remote.host.clone(), HostState::Up),
            RemoteStatus::Connecting => (format!("connecting to {}…", remote.host), HostState::Up),
            RemoteStatus::Down => (format!("{} disconnected", remote.host), HostState::Down),
        })
    }
}

/// `E2 W1`, a count left out at zero; `None` without either.
fn counts(diagnostics: &[Diagnostic]) -> Option<String> {
    let count = |severity| {
        diagnostics
            .iter()
            .filter(|d| d.severity == severity)
            .count()
    };
    let parts: Vec<String> = [
        ("E", count(Severity::Error)),
        ("W", count(Severity::Warning)),
    ]
    .into_iter()
    .filter(|&(_, n)| n > 0)
    .map(|(letter, n)| format!("{letter}{n}"))
    .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// `right` without the last of the `hints` at its end that are wider than
/// `room` cells.
fn fitting<'a>(right: &'a str, hints: &str, room: usize) -> &'a str {
    let Some(before) = right.strip_suffix(hints).filter(|_| !hints.is_empty()) else {
        return right;
    };
    let mut shown = right;
    while shown.chars().count() > room && shown.len() > before.len() {
        let hints = &shown[before.len()..];
        shown = match hints.rfind(" · ") {
            Some(end) => &shown[..before.len() + end],
            None => before.trim_end(),
        };
    }
    shown
}

fn hit_count(hits: &Hits, primary: Range) -> String {
    if hits.provisional() {
        return "…".to_owned();
    }
    let total = if hits.capped() {
        format!("{}+", hits.ranges().len())
    } else {
        hits.ranges().len().to_string()
    };
    match hits.index_of(primary) {
        Some(idx) => format!("{}/{total}", idx + 1),
        None => total,
    }
}

impl Component for StatusBar {
    fn size(&self, _editor: &Editor, frame: &Frame<'_>) -> Size {
        Size::Height(Self::height(frame.line_height))
    }

    fn lines(&self, editor: &Editor, area: Rect, frame: &Frame<'_>, lines: &mut Lines) {
        if is_empty(area) {
            return;
        }
        let (hints, usage) = editor
            .view(self.view)
            .ok()
            .and_then(|view| editor.agent_status(view.document()))
            .map_or_default(|agent| (agent.hints, agent.usage.len()));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let cells = ((area.width - 2.0 * PADDING.0) / frame.cell_width).max(0.0) as usize;
        let waiting = Self::waiting(editor, self.view);
        let taken = waiting
            .as_ref()
            .map_or(0, |waiting| waiting.chars().count() + 4);
        let icons = frame.options.icons;
        let (left, right) = (1..=usage)
            .rev()
            .map(|usage| Self::texts_with(editor, self.view, icons, usage))
            .find(|(left, right)| left.chars().count() + right.chars().count() + taken < cells)
            .unwrap_or_else(|| Self::texts_with(editor, self.view, icons, 0));
        let room = cells.saturating_sub(left.chars().count() + 1);
        lines.push(0, &left);
        lines.push(1, fitting(&right, &hints, room));
        if let Some(operation) = Self::operation(editor, self.view) {
            lines.push(2, &operation);
        }
        if let Some((remote, _)) = Self::remote(editor, self.view) {
            lines.push(3, &remote);
        }
        if let Some(mark) = Self::server_mark(editor, self.view, frame.options.icons) {
            lines.push(4, mark);
        }
        if let Some(waiting) = waiting {
            lines.push(5, &waiting);
        }
    }

    fn render(
        &self,
        editor: &Editor,
        area: Rect,
        frame: &Frame<'_>,
        shaped: &Shaped<'_>,
        layer: &mut Layer,
    ) {
        if is_empty(area) {
            return;
        }
        push_clipped(&mut layer.under, area, frame.theme.status_background, area);
        let Some(right) = shaped.get(1) else {
            return;
        };
        let first = shaped.lines().start;
        let y = area.y + PADDING.1;
        let color = if editor.focused_on() == Focus::View(self.view) {
            frame.theme.status_foreground
        } else {
            frame.theme.status_inactive_foreground
        };
        layer.text.push(TextRun {
            lines: first..first + 1,
            origin: (area.x + PADDING.0, y),
            clip: area,
            color,
        });
        layer.text.push(TextRun {
            lines: first + 1..first + 2,
            origin: (area.x + area.width - PADDING.0 - right.width(), y),
            clip: area,
            color,
        });
        let gap = 2.0 * frame.cell_width;
        let operation = Self::operation(editor, self.view).is_some();
        if let (Some(left), true, Some(_)) = (shaped.get(0), operation, shaped.get(2)) {
            layer.text.push(TextRun {
                lines: first + 2..first + 3,
                origin: (area.x + PADDING.0 + left.width() + gap, y),
                clip: area,
                color: frame.theme.conflict,
            });
        }
        let at = 2 + usize::from(operation);
        let remote = Self::remote(editor, self.view);
        let mark_at = at + usize::from(remote.is_some());
        let mut x = area.x + area.width - PADDING.0 - right.width();
        let marked = Self::server_mark(editor, self.view, frame.options.icons).is_some();
        if marked && let Some(mark) = shaped.get(mark_at) {
            x -= gap + mark.width();
            layer.text.push(TextRun {
                lines: first + mark_at..first + mark_at + 1,
                origin: (x, y),
                clip: area,
                color: frame.theme.error,
            });
        }
        if let (Some(host), Some((_, host_state))) = (shaped.get(at), remote) {
            let at = first + at;
            x -= gap + host.width();
            layer.text.push(TextRun {
                lines: at..at + 1,
                origin: (x, y),
                clip: area,
                color: match host_state {
                    HostState::Up => frame.theme.status_inactive_foreground,
                    HostState::Silent => frame.theme.warning,
                    HostState::Down => frame.theme.error,
                },
            });
        }
        let waiting_at = mark_at + usize::from(marked);
        if Self::waiting(editor, self.view).is_some()
            && let (Some(left), Some(waiting)) = (shaped.get(0), shaped.get(waiting_at))
        {
            let mut from = area.x + PADDING.0 + left.width() + gap;
            if let Some(operation) = shaped.get(2).filter(|_| operation) {
                from += operation.width() + gap;
            }
            let room = Rect {
                x: from,
                width: x - gap - from,
                ..area
            };
            if room.width > 0.0 {
                layer.text.push(TextRun {
                    lines: first + waiting_at..first + waiting_at + 1,
                    origin: (from.max(x - gap - waiting.width()), y),
                    clip: room,
                    color: frame.theme.warning,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fitting;

    #[test]
    fn hints_that_do_not_fit_are_left_out_from_the_last() {
        let hints = "a accept · s send 2 · d diff";
        let right = format!("1:1  {hints}");
        for (room, shown) in [
            (33, right.as_str()),
            (32, "1:1  a accept · s send 2"),
            (13, "1:1  a accept"),
            (12, "1:1"),
            (0, "1:1"),
        ] {
            assert_eq!(fitting(&right, hints, room), shown, "{room}");
        }
        assert_eq!(fitting("1:1  rust", "", 2), "1:1  rust");
    }
}
