//! The row at the end of a conversation that says what the agent does now.

use std::time::Instant;

use unicode_width::UnicodeWidthStr;

use super::Conversation;
use super::box_text::{BAR, cut};
use crate::document::DocumentId;
use crate::editor::Editor;
use crate::lsp::diagnostic::Severity;
use crate::markup::{Role, RoleSpan};
use crate::rows::{BlockSource, Guide, RowGuide, VirtualRow};
use crate::view::ViewId;

const RUNS: Role = Role::Severity(Severity::Info);
/// The dot in even and in odd seconds, one cell each.
const DOTS: [&str; 2] = ["●", "○"];

/// An empty row and the one with the step, in a view `width` cells wide;
/// none while there is no step to tell.
fn rows_of(open: &Conversation, now: Option<Instant>, width: usize) -> Vec<VirtualRow> {
    let Some(doing) = open.turn_step(now) else {
        return Vec::new();
    };
    let dot = DOTS[usize::from(doing.time.as_secs() % 2 == 1)];
    let words = doing.words(usize::MAX);
    let words = if width == 0 {
        words
    } else {
        cut(
            &words,
            width.saturating_sub(BAR + 2 + doing.rest.width()).max(1),
        )
    };
    let before = format!("{:BAR$}{dot} {words}", "");
    let mut spans = vec![RoleSpan {
        bytes: BAR..BAR + dot.len(),
        role: RUNS,
    }];
    if !doing.rest.is_empty() {
        spans.push(RoleSpan {
            bytes: before.len()..before.len() + doing.rest.len(),
            role: Role::Dim,
        });
    }
    let step = VirtualRow {
        text: before + &doing.rest,
        spans,
        guides: vec![RowGuide {
            byte: 0,
            guide: Guide::Through,
            role: RUNS,
        }],
        ..VirtualRow::default()
    };
    vec![VirtualRow::default(), step]
}

impl Editor {
    /// Brings the row up to date in every view.
    pub(super) fn sync_step_rows(&mut self) {
        let views: Vec<ViewId> = self.views.keys().copied().collect();
        for view in views {
            self.sync_step_row(view);
        }
    }

    /// The same in the views of the conversation `document`.
    pub(super) fn sync_step_rows_of(&mut self, document: DocumentId) {
        let views = self.views.iter();
        let views: Vec<ViewId> = views
            .filter(|(_, view)| view.document == document)
            .map(|(&id, _)| id)
            .collect();
        for view in views {
            self.sync_step_row(view);
        }
    }

    /// The same in one view. One that goes along and showed the end still
    /// does when the row comes; no other scrolls.
    pub(crate) fn sync_step_row(&mut self, id: ViewId) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        let rows = self
            .agents
            .all()
            .find(|open| open.document == view.document)
            .map_or_default(|open| rows_of(open, self.agents.clock, view.width));
        let had = view.rows.of(BlockSource::AgentStep);
        if had.first().map_or(&[][..], |block| &block.rows) == rows.as_slice() {
            return;
        }
        let comes = had.is_empty();
        let follows = comes && self.goes_along(id) && self.end_shown(view);
        self.set_rows_after_text(id, BlockSource::AgentStep, rows);
        if follows {
            self.keep_at_end(id);
        }
    }
}
