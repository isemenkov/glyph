//! Replace across files from the grep picker: `A-R` asks for the
//! replacement of the marked rows, else of every row shown; the changes
//! are listed for review, and `ret` applies the kept ones as one edit
//! across files, each document one undo step, nothing saved.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use glyph_core::position::{Encoding, LineCol};
use glyph_core::search::{self as core_search, Query, Skips};
use glyph_core::{Range, Rope};

use crate::editor::Editor;
use crate::grep::{GrepLine, GrepMatch, Located, cut_line};
use crate::lsp::workspace_edit::{FileEdit, LspEdit, WorkspaceEdit};
use crate::picker::{
    Cell, CellStyle, GrepOptions, Item, Items, Picker, PickerId, PickerKind, Target,
};
use crate::prompt::{Prompt, PromptKind};

/// Files past which the review warns that applying opens every one.
const MANY_FILES: usize = 100;

/// A replace across files on its way: matches waiting for the
/// replacement, then the changes under review.
#[derive(Debug, Default)]
pub(crate) struct ReplaceState {
    ask: Option<Ask>,
    review: Option<Review>,
}

/// The matches `A-R` took.
#[derive(Debug)]
struct Ask {
    root: PathBuf,
    pattern: String,
    options: GrepOptions,
    matches: Vec<Arc<Located>>,
}

/// The changes listed for review.
#[derive(Debug)]
struct Review {
    root: PathBuf,
    changes: Vec<Change>,
    /// Matches the pattern did not find again where grep found them.
    skipped: usize,
}

/// A match and the text that replaces it.
#[derive(Debug)]
struct Change {
    at: Arc<Located>,
    with: String,
}

/// The query grep searched with: the pattern literal unless `regex`,
/// smart case unless `case`, whole words when `word`.
fn grep_query(pattern: &str, options: GrepOptions) -> Result<Query, String> {
    let mut regex = if options.regex {
        pattern.to_owned()
    } else {
        core_search::escape(pattern)
    };
    if options.word {
        regex = format!(r"\b{{start-half}}(?:{regex})\b{{end-half}}");
    }
    if options.case {
        regex = format!("(?-i:{regex})");
    }
    Query::new(&regex).map_err(|err| err.to_string())
}

/// The text replacing the match grep found in `line`, its line, groups
/// filled in; `None` when the query does not match exactly there.
fn replaced(query: &Query, line: &Rope, found: &GrepMatch, with: &str) -> Option<String> {
    let range = Range::new(found.range.start, found.range.end);
    core_search::replacements(line.slice(..), query, range, with, &mut Skips::limited())
        .ok()?
        .into_iter()
        .find(|edit| edit.from == found.range.start && edit.to == found.range.end)
        .map(|edit| edit.text.unwrap_or_default())
}

/// `<changes> in <files> files`, then the matches skipped, then the
/// warning when applying opens many files.
fn review_note(review: &Review) -> String {
    let files = files_of(&review.changes).len();
    let noun = if files == 1 { "file" } else { "files" };
    let mut parts = vec![format!("{} in {files} {noun}", review.changes.len())];
    if review.skipped > 0 {
        parts.push(format!("{} skipped", review.skipped));
    }
    if files > MANY_FILES {
        parts.push("applying opens them all".to_owned());
    }
    parts.join(", ")
}

/// The files of `changes`, in the order they first come.
fn files_of(changes: &[Change]) -> Vec<&Path> {
    let mut files: Vec<&Path> = Vec::new();
    for change in changes {
        if !files.contains(&change.at.found.path.as_path()) {
            files.push(&change.at.found.path);
        }
    }
    files
}

/// The row of a change: its path relative to `root`, `<line>:<col>`, the
/// matched text, and the line as it becomes, the new text marked.
fn change_item(root: &Path, change: &Change) -> Item {
    let found = &change.at.found;
    let label = found
        .path
        .strip_prefix(root)
        .unwrap_or(&found.path)
        .to_string_lossy()
        .into_owned();
    let place = format!("{}:{}", found.line + 1, found.range.start + 1);
    let (text, hit) = cut_line(found, Some(&change.with));
    let cells = [
        Cell::file_icon(&label),
        Cell::matched(label),
        Cell::styled(place, CellStyle::Dim),
        Cell::styled(found.matched(), CellStyle::Deleted),
        Cell::matched(text).with_hits([hit]),
    ];
    Item::new(cells, Target::Match(Arc::clone(&change.at)))
}

impl Editor {
    /// `A-R` in the grep picker: the marked rows, else every row shown,
    /// wait for the replacement the prompt asks for. Refused while the
    /// rows are not those of the query yet.
    pub(crate) fn ask_replacement(&mut self) {
        let Some(picker) = &self.window.picker else {
            return;
        };
        let PickerKind::Grep {
            root,
            options,
            frozen,
        } = picker.kind().clone()
        else {
            return;
        };
        if picker.walking() || picker.search_due().is_some() {
            self.set_message("the search is still running");
            return;
        }
        let pattern = frozen.unwrap_or_else(|| picker.query().to_owned());
        let targets: Vec<&Target> = if picker.marked_count() > 0 {
            picker.marked_items().map(|item| &item.target).collect()
        } else {
            (0..picker.len())
                .filter_map(|n| picker.row(n))
                .map(|(item, _)| &item.target)
                .collect()
        };
        let matches: Vec<Arc<Located>> = targets
            .into_iter()
            .filter_map(|target| match target {
                Target::Match(at) => Some(Arc::clone(at)),
                _ => None,
            })
            .collect();
        if pattern.is_empty() || matches.is_empty() {
            self.set_message("nothing to replace");
            return;
        }
        let count = matches.len();
        let mut files: Vec<&Path> = matches.iter().map(|at| &*at.found.path).collect();
        files.sort_unstable();
        files.dedup();
        let noun = if files.len() == 1 { "file" } else { "files" };
        let label = format!("replace {count} in {} {noun} with: ", files.len());
        self.take_picker();
        self.pickers.replace.ask = Some(Ask {
            root,
            pattern,
            options,
            matches,
        });
        self.open_prompt(Prompt::new(PromptKind::ReplaceFiles, label));
    }

    /// The replacement prompt closed without an answer.
    pub(crate) fn forget_replacement(&mut self) {
        self.pickers.replace.ask = None;
    }

    /// `ret` in the replacement prompt: the changes listed for review,
    /// `$1` and `${name}` filled in from the groups of a regex; a literal
    /// search replaces with the text as typed.
    pub(crate) fn accept_replacement(&mut self, with: &str) {
        let Some(ask) = self.pickers.replace.ask.take() else {
            return;
        };
        let query = match grep_query(&ask.pattern, ask.options) {
            Ok(query) => query,
            Err(message) => {
                self.set_message(message);
                return;
            }
        };
        let template = if ask.options.regex {
            with.to_owned()
        } else {
            with.replace('$', "$$")
        };
        let mut changes = Vec::new();
        let mut skipped = 0;
        let mut last: Option<(Arc<GrepLine>, Rope)> = None;
        for at in ask.matches {
            let found = &at.found;
            let (_, line) = match last.take() {
                Some(kept) if Arc::ptr_eq(&kept.0, &found.line_text) => last.insert(kept),
                _ => last.insert((
                    Arc::clone(&found.line_text),
                    Rope::from_str(found.line_text.text()),
                )),
            };
            match replaced(&query, line, found, &template) {
                Some(new) if new == found.matched() => {}
                Some(new) => changes.push(Change { at, with: new }),
                None => skipped += 1,
            }
        }
        if changes.is_empty() {
            self.set_message(if skipped > 0 {
                format!("nothing to replace: {skipped} matches not found again")
            } else {
                "nothing to replace: the text stays the same".to_owned()
            });
            return;
        }
        self.pickers.replace.review = Some(Review {
            root: ask.root,
            changes,
            skipped,
        });
        let kind = PickerKind::Replace {
            pattern: ask.pattern,
            with: with.to_owned(),
        };
        self.open_review(kind);
    }

    /// `space .` on the review: opened again as `kind` while its changes
    /// wait, else `nothing to resume`.
    pub(crate) fn resume_review(&mut self, kind: PickerKind) -> Option<PickerId> {
        if self.pickers.replace.review.is_none() {
            self.set_message("nothing to resume");
            return None;
        }
        self.open_review(kind)
            .then(|| self.window.picker.as_ref().map(Picker::id))
            .flatten()
    }

    /// The review picker of the changes kept, opened as `kind`.
    pub(crate) fn open_review(&mut self, kind: PickerKind) -> bool {
        let Some(items) = self.review_items() else {
            return false;
        };
        if self.open_picker(kind, items, false).is_none() {
            return false;
        }
        self.note_review();
        true
    }

    /// The rows of the changes under review.
    pub(crate) fn review_items(&self) -> Option<Items> {
        let review = self.pickers.replace.review.as_ref()?;
        Some(
            review
                .changes
                .iter()
                .map(|change| change_item(&review.root, change))
                .collect(),
        )
    }

    fn note_review(&mut self) {
        let note = self.pickers.replace.review.as_ref().map(review_note);
        if let Some(picker) = &mut self.window.picker
            && let PickerKind::Replace { .. } = picker.kind()
        {
            picker.set_note(note);
        }
    }

    /// `A-d` in the review: the changes of `targets` dropped; the review
    /// closes once none is left.
    pub(crate) fn drop_changes(&mut self, targets: &[Target]) {
        let Some(review) = &mut self.pickers.replace.review else {
            return;
        };
        review.changes.retain(|change| {
            !targets
                .iter()
                .any(|target| matches!(target, Target::Match(at) if *at == change.at))
        });
        if review.changes.is_empty() {
            self.pickers.replace.review = None;
            self.close_picker();
            self.set_message("nothing left to replace");
            return;
        }
        self.note_review();
    }

    /// `ret` in the review: every change kept applied as one edit across
    /// files, the files not open opened in the background. A match whose
    /// line changed since the search is skipped.
    pub(crate) fn apply_review(&mut self) {
        if self.edit_pending() {
            self.set_message("another edit is being applied");
            return;
        }
        let Some(review) = self.pickers.replace.review.take() else {
            return;
        };
        self.close_picker();
        let mut files: Vec<FileEdit> = Vec::new();
        let mut lines: Vec<Vec<Arc<GrepLine>>> = Vec::new();
        for change in review.changes {
            let found = &change.at.found;
            let at = |col| LineCol {
                line: found.line,
                col,
            };
            let edit = LspEdit {
                start: at(found.range.start),
                end: at(found.range.end),
                text: change.with,
            };
            if let Some(n) = files.iter().position(|file| file.path == found.path) {
                files[n].edits.push(edit);
                lines[n].push(Arc::clone(&found.line_text));
            } else {
                files.push(FileEdit {
                    path: found.path.clone(),
                    edits: vec![edit],
                });
                lines.push(vec![Arc::clone(&found.line_text)]);
            }
        }
        let edit = WorkspaceEdit {
            token: None,
            encoding: Encoding::Utf32,
            files,
        };
        self.begin_replace(edit, lines);
    }
}

#[cfg(test)]
mod tests {
    use glyph_core::Selection;

    use super::*;
    use crate::document::DocumentId;
    use crate::edit::jump::{Spot, Where};

    fn found(text: &str, range: std::ops::Range<usize>) -> GrepMatch {
        GrepMatch {
            path: PathBuf::from("/w/a.rs"),
            line: 0,
            line_text: Arc::new(GrepLine::new(text.to_owned())),
            bytes: range.clone(),
            range,
            start: None,
        }
    }

    fn options(regex: bool, case: bool, word: bool) -> GrepOptions {
        GrepOptions { regex, case, word }
    }

    fn replace(
        pattern: &str,
        options: GrepOptions,
        found: &GrepMatch,
        with: &str,
    ) -> Option<String> {
        let query = grep_query(pattern, options).unwrap_or_else(|err| panic!("{err}"));
        replaced(&query, &Rope::from_str(found.line_text.text()), found, with)
    }

    #[test]
    fn literal_patterns_match_their_text_and_smart_case() {
        let plain = options(false, false, false);
        assert_eq!(
            replace("a.b", plain, &found("x a.b y", 2..5), "c"),
            Some("c".to_owned())
        );
        assert_eq!(replace("a.b", plain, &found("x axb y", 2..5), "c"), None);
        assert_eq!(
            replace("rank", plain, &found("Rank", 0..4), "x"),
            Some("x".to_owned())
        );
        assert_eq!(replace("Rank", plain, &found("rank", 0..4), "x"), None);
        let case = options(false, true, false);
        assert_eq!(replace("rank", case, &found("Rank", 0..4), "x"), None);
    }

    #[test]
    fn whole_words_and_groups() {
        let word = options(false, false, true);
        assert_eq!(replace("ab", word, &found("abc ab", 0..2), "x"), None);
        assert_eq!(
            replace("ab", word, &found("abc ab", 4..6), "x"),
            Some("x".to_owned())
        );
        let regex = options(true, false, false);
        assert_eq!(
            replace(
                r"(?<name>\w+)\((\d)\)",
                regex,
                &found("call f(1);", 5..9),
                "${name}[$2]"
            ),
            Some("f[1]".to_owned())
        );
    }

    #[test]
    fn a_match_of_another_length_is_not_replaced() {
        let regex = options(true, false, false);
        assert_eq!(replace("a+", regex, &found("aab", 0..3), "x"), None);
        assert_eq!(replace("a+", regex, &found("baa", 0..3), "x"), None);
        let digits = found("a1 b2", 3..5);
        assert_eq!(
            replace(r"[a-z](\d)", regex, &digits, "<$1>"),
            Some("<2>".to_owned())
        );
    }

    #[test]
    fn a_replacement_given_up_is_not_asked_for_later() {
        let reviewed = |given_up: bool| {
            let mut editor = Editor::with_builtin_commands();
            editor.pickers.replace.ask = Some(Ask {
                root: PathBuf::from("/w"),
                pattern: "rank".to_owned(),
                options: options(false, false, false),
                matches: vec![Arc::new(Located {
                    found: found("rank", 0..4),
                    spot: Spot {
                        at: Where::Open(DocumentId(1)),
                        selection: Selection::single(0, 4),
                    },
                })],
            });
            if given_up {
                editor.forget_replacement();
            }
            editor.accept_replacement("score");
            editor.picker().is_some()
        };
        assert!(reviewed(false));
        assert!(!reviewed(true));
    }
}
