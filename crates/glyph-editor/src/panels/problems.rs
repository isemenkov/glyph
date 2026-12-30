//! The Problems panel's groups: the diagnostics of the open documents.

use std::path::Path;
use std::sync::Arc;

use glyph_core::grapheme::next_grapheme_boundary;
use glyph_core::{RopeSlice, Selection};

use crate::cursor;
use crate::document::{Document, DocumentId};
use crate::edit::jump::{Spot, Where};
use crate::editor::Editor;
use crate::lsp::diagnostic::Severity;
use crate::panels::panel::{Entry, Group, severity_counts};

impl Editor {
    /// One group per open document with diagnostics, in tab order; in a
    /// group by severity, then position. A document's group is built
    /// again only when its diagnostics or its path changed.
    pub(crate) fn problem_groups(&mut self) -> Vec<Arc<Group>> {
        let tabs = self.tabs();
        let mut cache = std::mem::take(self.caches.problems_mut());
        let mut groups = Vec::new();
        for id in tabs {
            let Some(doc) = self.documents.get(&id) else {
                continue;
            };
            if doc.diagnostics.is_empty() {
                continue;
            }
            let path = doc.path().map(Path::to_path_buf);
            let group = match cache.remove(&id) {
                Some((stamp, built, group)) if stamp == doc.diagnostics_stamp && built == path => {
                    group
                }
                _ => Arc::new(self.problem_group(id, doc)),
            };
            groups.push(Arc::clone(&group));
            self.caches
                .problems_mut()
                .insert(id, (doc.diagnostics_stamp, path, group));
        }
        groups
    }

    fn problem_group(&self, id: DocumentId, doc: &Document) -> Group {
        let mut order: Vec<usize> = (0..doc.diagnostics.len()).collect();
        order.sort_by_key(|&n| {
            let item = &doc.diagnostics[n];
            (item.severity, item.start, item.end)
        });
        let text = doc.rope.slice(..);
        let entries: Vec<Entry> = order
            .into_iter()
            .map(|n| {
                let item = &doc.diagnostics[n];
                let end = if item.end > item.start {
                    item.end
                } else {
                    next_grapheme_boundary(text, item.start)
                };
                let line = cursor::line_of(text, item.start);
                let column = column_in_line(text, line, item.start);
                let origin: Vec<&str> = [item.source.as_deref(), item.code.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect();
                Entry {
                    key: format!("{}:{}:{}", item.start, item.end, item.message),
                    label: item.message.lines().next().unwrap_or_default().to_owned(),
                    detail: origin.join(" "),
                    right: format!("{}:{}", line + 1, column + 1),
                    severity: Some(item.severity),
                    spot: Some(Spot {
                        at: Where::Open(id),
                        selection: Selection::single(item.start, end.max(item.start)),
                    }),
                }
            })
            .collect();
        let count = |severity| {
            entries
                .iter()
                .filter(|entry| entry.severity == Some(severity))
                .count()
        };
        let right = severity_counts(count(Severity::Error), count(Severity::Warning));
        let (label, detail) = self.file_label(doc);
        Group {
            key: group_key(id, doc.path()),
            label,
            detail,
            right,
            entries,
        }
    }

    /// A group's file name and its parent directory relative to the
    /// working directory.
    pub(crate) fn file_label(&self, doc: &Document) -> (String, String) {
        match doc.path() {
            Some(path) => path_label(self, path),
            None => (doc.name(), String::new()),
        }
    }
}

pub(crate) fn path_label(editor: &Editor, path: &Path) -> (String, String) {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let parent = path
        .parent()
        .map_or_default(|parent| editor.relative(parent));
    (name, parent)
}

/// The grapheme column of `pos` on `line`; counted in chars when the
/// line up to it is ASCII, where every char is one grapheme.
pub(crate) fn column_in_line(text: RopeSlice<'_>, line: usize, pos: usize) -> usize {
    let start = text.line_to_char(line);
    let pos = pos.clamp(start, text.len_chars());
    if text.char_to_byte(pos) - text.char_to_byte(start) == pos - start {
        return pos - start;
    }
    cursor::grapheme_column(text, pos)
}

pub(crate) fn group_key(id: DocumentId, path: Option<&Path>) -> String {
    path.map_or_else(|| format!("#{id}"), |path| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use glyph_core::{Range, Rope};

    use super::*;
    use crate::lsp::diagnostic::Diagnostic;

    fn diagnostic(start: usize, end: usize) -> Diagnostic {
        Diagnostic {
            start,
            end,
            severity: Severity::Error,
            message: "bad".to_owned(),
            source: None,
            code: None,
            docs: None,
            server: 0,
        }
    }

    #[test]
    fn a_group_is_built_again_only_after_its_diagnostics_or_path_changed() {
        let mut editor = Editor::with_builtin_commands();
        let doc = editor.open_document(Rope::from_str("one\ntwo\n"), Some("/t/a".into()));
        let set = |editor: &mut Editor| {
            assert_eq!(editor.set_diagnostics(doc, vec![diagnostic(0, 3)]), Ok(()));
        };
        let group = |editor: &mut Editor| {
            let groups = editor.problem_groups();
            assert_eq!(groups.len(), 1);
            Arc::clone(&groups[0])
        };
        set(&mut editor);
        let first = group(&mut editor);
        assert!(Arc::ptr_eq(&first, &group(&mut editor)));
        set(&mut editor);
        let second = group(&mut editor);
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(editor.set_path(doc, "/t/b".into()), Ok(()));
        let third = group(&mut editor);
        assert!(!Arc::ptr_eq(&second, &third));
        assert_eq!(third.label, "b");
        assert!(Arc::ptr_eq(&third, &group(&mut editor)));
    }

    #[test]
    fn a_diagnostic_covers_its_text_and_an_empty_one_a_grapheme() {
        let mut editor = Editor::with_builtin_commands();
        let doc = editor.open_document(Rope::from_str("ae\u{301}b"), Some("/t/a".into()));
        let items = vec![diagnostic(0, 4), diagnostic(1, 1), diagnostic(3, 4)];
        assert_eq!(editor.set_diagnostics(doc, items), Ok(()));
        let groups = editor.problem_groups();
        let ranges: Vec<Range> = groups[0]
            .entries
            .iter()
            .filter_map(|entry| Some(entry.spot.as_ref()?.selection.primary()))
            .collect();
        assert_eq!(
            ranges,
            [Range::new(0, 4), Range::new(1, 3), Range::new(3, 4)]
        );
    }

    #[test]
    fn a_column_counts_a_letter_with_its_mark_once() {
        let text = Rope::from_str("x\ne\u{301}ab\n");
        assert_eq!(column_in_line(text.slice(..), 1, 4), 1);
        assert_eq!(column_in_line(text.slice(..), 1, 5), 2);
        let wide = Rope::from_str("x\n日e\u{301}\u{302}a\n");
        assert_eq!(column_in_line(wide.slice(..), 1, 6), 2);
    }
}
