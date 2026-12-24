//! Repeating the last change with `.`: the editing command run from a
//! key, with what it was invoked with, and the text typed in the insert
//! it started.

use glyph_core::change::Assoc;
use glyph_core::grapheme::snap_to_grapheme_next;
use glyph_core::{ChangeSet, Edit, RopeSlice};

use crate::command::{Command, Context, Invocation, Scope};
use crate::commands;
use crate::cursor;
use crate::document::DocumentId;
use crate::edit::pairs;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::mode::Mode;

pub(crate) const BUILTIN: [Command; 1] = [Command {
    name: "repeat_last_change",
    doc: "Repeat the last change, with the text typed in the insert it started.",
    run: repeat_last_change,
    scope: Scope::Text,
}];

/// What `repeat_last_change` makes again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Change {
    name: &'static str,
    invocation: Invocation,
    /// The text produced in the insert the command started.
    insert: Option<String>,
}

/// A window's state of recording a change.
#[derive(Debug, Default)]
pub(crate) struct Recording {
    /// The insert a change from a key started, while it lasts.
    pub(crate) inserting: Option<Inserting>,
    /// Set by a command run that is not a change though it may edit.
    pub(crate) not_a_change: bool,
}

/// The insert a change started, followed until it ends. `from..to` is
/// where the text typed since the cursor last came back to it lies;
/// `earlier` holds what was typed before the cursor left.
#[derive(Debug)]
pub(crate) struct Inserting {
    name: &'static str,
    invocation: Invocation,
    /// Whether the command itself changed the text.
    changed: bool,
    document: DocumentId,
    from: usize,
    to: usize,
    earlier: String,
}

impl Inserting {
    fn map(&mut self, document: DocumentId, changes: &ChangeSet) {
        if self.document == document {
            self.from = changes.map_pos(self.from, Assoc::Before);
            self.to = changes.map_pos(self.to, Assoc::After);
        }
    }

    fn typed(&self, text: RopeSlice<'_>) -> String {
        let to = self.to.min(text.len_chars());
        let from = self.from.min(to);
        text.slice(from..to).to_string()
    }

    /// Starts the text over at `pos` when the cursor moved away from it,
    /// keeping what was typed.
    fn follow(&mut self, text: RopeSlice<'_>, pos: usize) {
        if pos < self.from || pos > self.to {
            let typed = self.typed(text);
            self.earlier.push_str(&typed);
            self.from = pos;
            self.to = pos;
        }
    }

    fn finish(self, text: RopeSlice<'_>) -> Option<Change> {
        let mut insert = self.earlier.clone();
        insert.push_str(&self.typed(text));
        (self.changed || !insert.is_empty()).then_some(Change {
            name: self.name,
            invocation: self.invocation,
            insert: Some(insert),
        })
    }
}

impl Editor {
    /// After `name` ran from a key: records it as the last change when it
    /// left `mode_before`, normal or select, on the same document and
    /// changed the text or started a paste; when it entered insert mode
    /// the change is recorded once the insert ends.
    pub(crate) fn note_change(
        &mut self,
        name: &'static str,
        invocation: Invocation,
        mode_before: Mode,
        before: (DocumentId, u64),
        pasting: bool,
    ) {
        let marked_not = std::mem::take(&mut self.window.recording.not_a_change);
        let after = (
            self.focused_view().document(),
            self.focused_document().version(),
        );
        if marked_not || mode_before == Mode::Insert || after.0 != before.0 {
            return;
        }
        let changed = after != before;
        if self.window.mode == Mode::Insert {
            let text = self.focused_document().text().slice(..);
            let pos = cursor::cursor_position(text, self.focused_view().selection().primary());
            self.window.recording.inserting = Some(Inserting {
                name,
                invocation,
                changed,
                document: after.0,
                from: pos,
                to: pos,
                earlier: String::new(),
            });
        } else if changed || pasting {
            self.histories.set_last_change(Change {
                name,
                invocation,
                insert: None,
            });
        }
    }

    /// Before input in insert mode: follows the cursor of the insert a
    /// change started.
    pub(crate) fn follow_inserting(&mut self) {
        if self.window.mode != Mode::Insert {
            return;
        }
        let view = self.focused_view();
        let document = view.document();
        let range = view.selection().primary();
        let Some(inserting) = self.window.recording.inserting.as_mut() else {
            return;
        };
        if inserting.document != document {
            return;
        }
        if let Some(doc) = self.documents.get(&document) {
            let text = doc.text().slice(..);
            inserting.follow(text, cursor::cursor_position(text, range));
        }
    }

    /// When insert mode ends: records the change that started it with the
    /// text typed, unless neither changed anything.
    pub(crate) fn finish_inserting(&mut self) {
        let Some(inserting) = self.window.recording.inserting.take() else {
            return;
        };
        let Some(doc) = self.documents.get(&inserting.document) else {
            return;
        };
        if let Some(change) = inserting.finish(doc.text().slice(..)) {
            self.histories.set_last_change(change);
        }
    }

    /// Moves the inserts being followed through `changes` to `document`.
    pub(crate) fn map_inserting(&mut self, document: DocumentId, changes: &ChangeSet) {
        for window in self.all_windows_mut() {
            if let Some(inserting) = &mut window.recording.inserting {
                inserting.map(document, changes);
            }
        }
    }
}

/// Runs the last change again at the selections, with the count given
/// in place of its own, then types its insert text at every cursor and
/// leaves insert mode; nothing before the first change.
fn repeat_last_change(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.not_a_change();
    let Some(mut change) = ctx.editor().histories.last_change().cloned() else {
        return Ok(());
    };
    let Some(command) = ctx.editor().registry().get(change.name).copied() else {
        return Ok(());
    };
    if let Some(count) = ctx.count_given() {
        change.invocation.count = Some(count);
        ctx.editor_mut().histories.set_last_change(change.clone());
    }
    let invocation = Invocation {
        now: ctx.now(),
        ..change.invocation
    };
    let editor = ctx.editor_mut();
    (command.run)(&mut Context::new(editor, Some(change.name), invocation))?;
    if editor.mode() != Mode::Insert {
        return Ok(());
    }
    if let Some(text) = change.insert.as_deref().filter(|text| !text.is_empty()) {
        type_unpaired(ctx, text)?;
    }
    let Some(normal) = ctx.editor().registry().get("normal_mode").copied() else {
        ctx.set_mode(Mode::Normal);
        return Ok(());
    };
    (normal.run)(&mut Context::new(
        ctx.editor_mut(),
        Some(normal.name),
        invocation,
    ))
}

/// `text` at every cursor as typed, with no pair closed for it.
fn type_unpaired(ctx: &mut Context<'_>, text: &str) -> Result<(), EditorError> {
    let len = text.chars().count();
    let tx = pairs::transaction(
        ctx.text().slice(..),
        ctx.selection(),
        |pos| (Edit::insert(pos, text), len),
        |_| None,
    )?;
    ctx.apply(&tx)?;
    let settled = commands::settle(
        ctx.text().slice(..),
        ctx.selection(),
        ctx.mode(),
        snap_to_grapheme_next,
    );
    if let Some(selection) = settled {
        ctx.set_selection(selection)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use glyph_core::Rope;

    use super::*;

    fn inserting(from: usize, to: usize) -> Inserting {
        Inserting {
            name: "change_selection",
            invocation: Invocation::new(std::time::Instant::now()),
            changed: false,
            document: DocumentId(1),
            from,
            to,
            earlier: String::new(),
        }
    }

    fn changes(len: usize, edit: Edit) -> ChangeSet {
        ChangeSet::from_edits(len, [edit]).unwrap_or_else(|err| panic!("{err}"))
    }

    #[test]
    fn text_typed_at_either_end_joins_it() {
        let mut ins = inserting(2, 2);
        ins.map(DocumentId(1), &changes(4, Edit::insert(2, "ab")));
        assert_eq!((ins.from, ins.to), (2, 4));
        ins.map(DocumentId(1), &changes(6, Edit::insert(2, "x")));
        ins.map(DocumentId(1), &changes(7, Edit::insert(5, "y")));
        assert_eq!((ins.from, ins.to), (2, 6));
        ins.map(DocumentId(2), &changes(9, Edit::insert(0, "z")));
        assert_eq!((ins.from, ins.to), (2, 6));
    }

    #[test]
    fn deleting_inside_shrinks_it() {
        let mut ins = inserting(1, 4);
        ins.map(DocumentId(1), &changes(6, Edit::delete(3, 4)));
        assert_eq!((ins.from, ins.to), (1, 3));
    }

    #[test]
    fn leaving_keeps_the_text_typed() {
        let text = Rope::from_str("abcdef");
        let mut ins = inserting(1, 3);
        ins.follow(text.slice(..), 3);
        assert_eq!((ins.from, ins.to), (1, 3));
        ins.follow(text.slice(..), 5);
        assert_eq!((ins.from, ins.to, ins.earlier.as_str()), (5, 5, "bc"));
        let change = ins.finish(text.slice(..));
        assert_eq!(change.and_then(|c| c.insert), Some("bc".to_owned()));
    }

    #[test]
    fn nothing_typed_and_nothing_changed_is_no_change() {
        let text = Rope::from_str("ab");
        assert_eq!(inserting(1, 1).finish(text.slice(..)), None);
        let mut changed = inserting(1, 1);
        changed.changed = true;
        let change = changed.finish(text.slice(..));
        assert_eq!(change.and_then(|c| c.insert), Some(String::new()));
    }

    #[test]
    fn a_cursor_at_the_start_of_the_text_follows_on_and_before_it_starts_over() {
        let text = Rope::from_str("abcdef");
        let mut ins = inserting(1, 3);
        ins.follow(text.slice(..), 1);
        assert_eq!((ins.from, ins.to, ins.earlier.as_str()), (1, 3, ""));
        ins.follow(text.slice(..), 0);
        assert_eq!((ins.from, ins.to, ins.earlier.as_str()), (0, 0, "bc"));
    }
}
