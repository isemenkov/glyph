use std::ops::Range;
use std::time::{Duration, Instant};

use glyph_core::{Assoc, ChangeSet, Rope};

use crate::command::{Command, Context, Scope};
use crate::document::DocumentId;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::lsp::inlays::{self, Affinity, Anchored, Inlay, InlayContent, InlaySource};
use crate::markup::{Markup, Role};
use crate::popup::Doc;
use crate::request::{LspRequest, Request};

pub(crate) const BUILTIN: [Command; 1] = [Command {
    name: "toggle_inlay_hints",
    doc: "Show the language server's type and parameter hints inside lines, or stop showing them.",
    run: toggle_inlay_hints,
    scope: Scope::Global,
}];

/// Lines above and below a view's screen whose hints are asked too.
const MARGIN: usize = 64;
/// Lines around the screen that must have hints; closer than `MARGIN`,
/// so scrolling asks before a line without them shows.
const NEAR: usize = 32;
/// How long after the last edit the language server is asked again.
pub(crate) const EDIT_DEBOUNCE: Duration = Duration::from_millis(300);
/// How long after lines without hints came near the screen the language
/// server is asked for them.
pub(crate) const SCROLL_DEBOUNCE: Duration = Duration::from_millis(80);

/// A hint of a language server, in chars of the text asked on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlayHint {
    pub pos: usize,
    /// `Before` for a hint on the text after it, as a parameter's name,
    /// `After` for one on the text before it, as a type.
    pub affinity: Affinity,
    /// The label with its padding.
    pub text: String,
    pub tooltips: Vec<Doc>,
}

impl Anchored for InlayHint {
    fn anchor(&self) -> (usize, Affinity) {
        (self.pos, self.affinity)
    }

    fn move_to(&mut self, pos: usize) {
        self.pos = pos;
    }
}

/// A request waiting for its answer.
#[derive(Debug, Clone)]
struct Ask {
    seq: u64,
    version: u64,
    lines: Range<usize>,
    /// The chars of `lines` in the text asked on.
    chars: Range<usize>,
    /// The changes since it was made.
    since: ChangeSet,
}

/// A document's hints, moved through edits until the server's next
/// answer for their lines, and how far asking for them is.
#[derive(Debug, Clone, Default)]
pub(crate) struct HintState {
    /// Sorted by position.
    hints: Vec<InlayHint>,
    /// The lines answered at `covered_at`, sorted and merged.
    covered: Vec<Range<usize>>,
    covered_at: u64,
    /// The version to ask at once its time comes.
    due: Option<(u64, Instant)>,
    /// The version asked last.
    asked: Option<u64>,
    asking: Option<Ask>,
}

impl HintState {
    pub(crate) fn edited(&mut self, changes: &ChangeSet) {
        inlays::move_anchored(&mut self.hints, changes);
        if let Some(ask) = &mut self.asking {
            match ask.since.compose(changes) {
                Ok(composed) => ask.since = composed,
                Err(_) => self.asking = None,
            }
        }
    }

    /// The first of the `wide` ranges around a `near` one that has lines
    /// not answered at `version`.
    fn missing(
        &self,
        version: u64,
        near: &[Range<usize>],
        wide: &[Range<usize>],
    ) -> Option<Range<usize>> {
        let covered = if self.covered_at == version {
            self.covered.as_slice()
        } else {
            &[]
        };
        let missing = near
            .iter()
            .find(|lines| !lines.is_empty() && !covered.iter().any(|c| contains(c, lines)))?;
        wide.iter().find(|lines| contains(lines, missing)).cloned()
    }

    /// Whether the request under way is for lines still near the screen
    /// and the text as it is.
    fn waits(&self, version: u64, near: &[Range<usize>]) -> bool {
        self.asking.as_ref().is_some_and(|ask| {
            ask.version == version
                && near
                    .iter()
                    .any(|lines| lines.start < ask.lines.end && ask.lines.start < lines.end)
        })
    }

    fn cover(&mut self, version: u64, lines: Range<usize>) {
        if self.covered_at != version {
            self.covered.clear();
            self.covered_at = version;
        }
        self.covered.push(lines);
        self.covered = merged(std::mem::take(&mut self.covered));
    }

    /// Replaces the hints on the lines `ask` was for with `found`, both
    /// moved through the edits made since.
    fn replace(&mut self, ask: &Ask, mut found: Vec<InlayHint>) {
        found.retain(|hint| ask.chars.contains(&hint.pos) && !hint.text.is_empty());
        found.sort_by_key(|hint| hint.pos);
        inlays::move_anchored(&mut found, &ask.since);
        let len = ask.since.len_before();
        let mut ends = [
            (ask.chars.start, Assoc::Before),
            (ask.chars.end.min(len), Assoc::Before),
        ];
        ask.since.map_positions(&mut ends);
        let end = if ask.chars.end > len {
            usize::MAX
        } else {
            ends[1].0
        };
        self.hints
            .retain(|hint| !(ends[0].0..end).contains(&hint.pos));
        self.hints.append(&mut found);
        self.hints.sort_by_key(|hint| hint.pos);
    }

    fn inlays(&self) -> Vec<Inlay> {
        self.hints
            .iter()
            .map(|hint| Inlay {
                pos: hint.pos,
                affinity: hint.affinity,
                content: InlayContent::Text {
                    text: hint.text.clone(),
                    role: Role::Text,
                },
            })
            .collect()
    }

    const fn holds(&self) -> bool {
        !self.hints.is_empty() || self.asked.is_some()
    }

    fn ask_again(&mut self) {
        self.covered.clear();
        self.due = None;
        self.asked = None;
        self.asking = None;
    }
}

const fn contains(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// `ranges` sorted, those that touch made one.
pub(crate) fn merged(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

/// The chars of `lines` of `rope`, the end of the text counted in when
/// they reach it.
fn chars_of(rope: &Rope, lines: &Range<usize>) -> Range<usize> {
    let count = rope.len_lines();
    let end = if lines.end < count {
        rope.line_to_char(lines.end)
    } else {
        rope.len_chars() + 1
    };
    rope.line_to_char(lines.start.min(count))..end
}

impl Editor {
    /// Whether the language servers' hints show: `[lsp] inlay-hints`
    /// unless `toggle_inlay_hints` changed it.
    #[must_use]
    pub fn inlay_hints(&self) -> bool {
        self.hints_toggled
            .unwrap_or_else(|| self.settings.inlay_hints())
    }

    /// Takes `[lsp] inlay-hints`; a new value ends what
    /// `toggle_inlay_hints` chose.
    pub fn set_inlay_hints(&mut self, on: bool) {
        if on != self.settings.inlay_hints() {
            self.hints_toggled = None;
        }
        self.settings.set_inlay_hints(on);
        self.clear_unshown_hints();
    }

    /// What `toggle_inlay_hints` chose over the setting, if anything.
    #[must_use]
    pub const fn inlay_hints_toggled(&self) -> Option<bool> {
        self.hints_toggled
    }

    pub fn set_inlay_hints_toggled(&mut self, toggled: Option<bool>) {
        self.hints_toggled = toggled;
        self.clear_unshown_hints();
    }

    /// Drops the hints of every document that is to show none.
    fn clear_unshown_hints(&mut self) {
        let on = self.inlay_hints();
        let ids: Vec<DocumentId> = self
            .documents
            .iter()
            .filter(|(_, doc)| {
                let served = doc
                    .features
                    .as_ref()
                    .is_some_and(|features| features.inlay_hints);
                doc.hints.holds() && !(on && served && doc.generated.is_none())
            })
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            if let Some(doc) = self.documents.get_mut(&id) {
                doc.hints = HintState::default();
            }
            self.show_hints(id);
        }
    }

    fn show_hints(&mut self, id: DocumentId) {
        let Some(doc) = self.documents.get(&id) else {
            return;
        };
        let inlays = doc.hints.inlays();
        if doc.inlays.of(InlaySource::Hints) != inlays.as_slice() {
            self.set_inlays(id, InlaySource::Hints, inlays).ok();
        }
    }

    /// Asks the language servers for the hints on the lines near each
    /// view's screen: at once for a document never asked, after
    /// `EDIT_DEBOUNCE` without an edit for an edited one, and within
    /// `SCROLL_DEBOUNCE` for lines scrolled to. One request per document
    /// is under way at a time.
    pub(crate) fn queue_inlay_hints(&mut self) {
        self.clear_unshown_hints();
        if !self.inlay_hints() {
            return;
        }
        let now = Instant::now();
        let ids: Vec<DocumentId> = self.documents.keys().copied().collect();
        for id in ids {
            let missing = self.missing_hints(id);
            let Some(doc) = self.documents.get_mut(&id) else {
                continue;
            };
            let hints = &mut doc.hints;
            let Some(lines) = missing else {
                hints.due = None;
                continue;
            };
            match hints.asked {
                None => self.ask_hints(id, lines),
                Some(asked) => {
                    if hints.due.is_none_or(|(version, _)| version != doc.version) {
                        let wait = if asked == doc.version {
                            SCROLL_DEBOUNCE
                        } else {
                            EDIT_DEBOUNCE
                        };
                        hints.due = Some((doc.version, now + wait));
                    }
                }
            }
        }
    }

    /// The lines of the document to ask hints for next.
    fn missing_hints(&self, id: DocumentId) -> Option<Range<usize>> {
        let doc = self.documents.get(&id)?;
        let served = doc
            .features
            .as_ref()
            .is_some_and(|features| features.inlay_hints);
        if !served || doc.generated.is_some() {
            return None;
        }
        let count = doc.rope.len_lines();
        let near = self.shown_lines(id, count, NEAR);
        if doc.hints.waits(doc.version, &near) {
            return None;
        }
        let wide = self.shown_lines(id, count, MARGIN);
        doc.hints.missing(doc.version, &near, &wide)
    }

    fn ask_hints(&mut self, document: DocumentId, lines: Range<usize>) {
        self.flush_changes(document);
        let seq = self.serials.next_hints();
        let Some(doc) = self.documents.get_mut(&document) else {
            return;
        };
        let text = doc.rope.clone();
        doc.hints.due = None;
        doc.hints.asked = Some(doc.version);
        doc.hints.asking = Some(Ask {
            seq,
            version: doc.version,
            chars: chars_of(&text, &lines),
            lines: lines.clone(),
            since: ChangeSet::identity(text.len_chars()),
        });
        self.requests.push(Request::Lsp(LspRequest::InlayHints {
            document,
            seq,
            lines,
            text,
        }));
    }

    /// When a document's hints are due.
    pub(crate) fn hints_deadline(&self) -> Option<Instant> {
        self.documents
            .values()
            .filter_map(|doc| doc.hints.due.map(|(_, at)| at))
            .min()
    }

    /// Asks for the hints due at `now`.
    pub(crate) fn hints_tick(&mut self, now: Instant) {
        let due: Vec<DocumentId> = self
            .documents
            .iter()
            .filter(|(_, doc)| doc.hints.due.is_some_and(|(_, at)| at <= now))
            .map(|(&id, _)| id)
            .collect();
        for id in due {
            match self.missing_hints(id) {
                Some(lines) => self.ask_hints(id, lines),
                None => {
                    if let Some(doc) = self.documents.get_mut(&id) {
                        doc.hints.due = None;
                    }
                }
            }
        }
    }

    /// The server asked for every document's hints again: they are asked
    /// at the next requests, the ones shown kept until then.
    pub fn refresh_inlay_hints(&mut self, document: DocumentId) {
        if let Some(doc) = self.documents.get_mut(&document) {
            doc.hints.ask_again();
        }
    }

    /// The answer to `LspRequest::InlayHints` `seq`, `None` when it
    /// failed, which keeps the hints shown and asks for these lines no
    /// more until an edit or a refresh. An answer to an older request is
    /// dropped.
    pub fn inlay_hints_result(
        &mut self,
        document: DocumentId,
        seq: u64,
        hints: Option<Vec<InlayHint>>,
    ) {
        let Some(doc) = self.documents.get_mut(&document) else {
            return;
        };
        let Some(ask) = doc.hints.asking.take_if(|ask| ask.seq == seq) else {
            return;
        };
        if ask.version == doc.version {
            doc.hints.cover(ask.version, ask.lines.clone());
        }
        if let Some(hints) = hints {
            doc.hints.replace(&ask, hints);
            self.show_hints(document);
        }
    }

    /// The tooltips of the hints on the line of the char `pos`, each
    /// under its hint.
    pub(crate) fn hint_tooltips(&self, document: DocumentId, pos: usize) -> Markup {
        let mut markup = Markup::default();
        let Some(doc) = self.documents.get(&document) else {
            return markup;
        };
        let line = doc.rope.char_to_line(pos.min(doc.rope.len_chars()));
        let chars = chars_of(&doc.rope, &(line..line + 1));
        for hint in &doc.hints.hints {
            if !chars.contains(&hint.pos) {
                continue;
            }
            let mut tooltips = hint
                .tooltips
                .iter()
                .map(|tooltip| tooltip.markup(&self.languages))
                .filter(|tooltip| !tooltip.is_empty())
                .peekable();
            if tooltips.peek().is_some() {
                markup.push_paragraph(vec![(hint.text.trim().to_owned(), Role::Dim)]);
            }
            for tooltip in tooltips {
                markup.append(tooltip);
            }
        }
        markup
    }
}

#[allow(clippy::unnecessary_wraps)]
fn toggle_inlay_hints(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let editor = ctx.editor_mut();
    let shown = !editor.inlay_hints();
    let toggled = (shown != editor.settings.inlay_hints()).then_some(shown);
    editor.set_inlay_hints_toggled(toggled);
    editor.set_message(if shown {
        "inlay hints shown"
    } else {
        "inlay hints hidden"
    });
    Ok(())
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use glyph_core::Edit;

    use super::*;

    fn hint(pos: usize, affinity: Affinity, text: &str) -> InlayHint {
        InlayHint {
            pos,
            affinity,
            text: text.to_owned(),
            tooltips: Vec::new(),
        }
    }

    fn ask(rope: &Rope, lines: Range<usize>, version: u64) -> Ask {
        Ask {
            seq: 1,
            version,
            chars: chars_of(rope, &lines),
            lines,
            since: ChangeSet::identity(rope.len_chars()),
        }
    }

    fn shown(state: &HintState) -> Vec<(usize, &str)> {
        state
            .hints
            .iter()
            .map(|hint| (hint.pos, hint.text.as_str()))
            .collect()
    }

    #[test]
    fn an_answer_replaces_only_the_hints_on_its_lines() {
        let rope = Rope::from_str("ab\ncd\nef");
        let mut state = HintState::default();
        state.replace(
            &ask(&rope, 0..3, 0),
            vec![
                hint(8, Affinity::After, "end"),
                hint(3, Affinity::Before, "c"),
                hint(1, Affinity::After, "b"),
                hint(2, Affinity::After, ""),
                hint(9, Affinity::After, "past"),
            ],
        );
        assert_eq!(shown(&state), [(1, "b"), (3, "c"), (8, "end")]);
        state.replace(
            &ask(&rope, 1..2, 0),
            vec![
                hint(4, Affinity::After, "d"),
                hint(6, Affinity::Before, "next line"),
                hint(2, Affinity::After, "line before"),
            ],
        );
        assert_eq!(shown(&state), [(1, "b"), (4, "d"), (8, "end")]);
        state.replace(&ask(&rope, 2..3, 0), Vec::new());
        assert_eq!(shown(&state), [(1, "b"), (4, "d")]);
    }

    #[test]
    fn a_late_answer_and_its_lines_move_through_the_edits() {
        let rope = Rope::from_str("ab\ncd\nef");
        let mut state = HintState::default();
        state.replace(
            &ask(&rope, 0..3, 0),
            vec![
                hint(1, Affinity::After, "b"),
                hint(4, Affinity::After, "d"),
                hint(7, Affinity::After, "f"),
            ],
        );
        state.asking = Some(ask(&rope, 1..2, 0));
        let changes = ChangeSet::from_edits(8, [Edit::insert(0, "x\n"), Edit::insert(3, "yy")])
            .unwrap_or_else(|err| panic!("{err}"));
        state.edited(&changes);
        assert_eq!(shown(&state), [(3, "b"), (8, "d"), (11, "f")]);
        let late = state.asking.take().unwrap_or_else(|| panic!("asked"));
        state.replace(&late, vec![hint(5, Affinity::After, "new")]);
        assert_eq!(shown(&state), [(3, "b"), (9, "new"), (11, "f")]);
    }

    #[test]
    fn an_unsorted_late_answer_lands_where_a_sorted_one_does() {
        let rope = Rope::from_str("ab\ncd\nef");
        let mut asked = ask(&rope, 0..3, 0);
        asked.since = ChangeSet::from_edits(8, [Edit::replace(3, 4, "xyz")])
            .unwrap_or_else(|err| panic!("{err}"));
        let sorted = vec![
            hint(1, Affinity::After, "b"),
            hint(3, Affinity::After, "c"),
            hint(5, Affinity::Before, "d"),
            hint(7, Affinity::After, "f"),
            hint(7, Affinity::Before, "e"),
        ];
        let unsorted = [3, 0, 2, 4, 1].map(|n: usize| sorted[n].clone()).to_vec();
        for answer in [sorted, unsorted] {
            let mut state = HintState::default();
            state.replace(&asked, answer);
            assert_eq!(shown(&state), [(1, "b"), (7, "d"), (9, "f"), (9, "e")]);
        }
    }

    #[test]
    fn lines_are_missing_until_covered_at_the_version() {
        let mut state = HintState::default();
        let near = [0..40, 100..150];
        let wide = [0..60, 80..170];
        assert_eq!(state.missing(0, &near, &wide), Some(0..60));
        state.cover(0, 0..60);
        assert_eq!(state.missing(0, &near, &wide), Some(80..170));
        state.cover(0, 80..170);
        assert_eq!(state.missing(0, &near, &wide), None);
        assert_eq!(state.missing(1, &near, &wide), Some(0..60));
        state.cover(0, 60..80);
        assert_eq!(state.covered, [0..170]);
        state.cover(1, 5..6);
        assert_eq!(state.covered, [5..6]);
        assert_eq!(state.missing(1, &[4..4], &wide), None);
    }

    #[test]
    fn a_request_is_waited_for_while_its_lines_are_near() {
        let rope = Rope::from_str(&"x\n".repeat(100));
        let mut state = HintState::default();
        assert!(!state.waits(0, &[0..10]));
        state.asking = Some(ask(&rope, 10..20, 3));
        assert!(state.waits(3, &[0..11]));
        assert!(state.waits(3, &[19..30]));
        assert!(!state.waits(3, &[0..10]));
        assert!(!state.waits(3, &[20..30]));
        assert!(!state.waits(4, &[10..20]));
    }

    #[test]
    fn touching_ranges_become_one() {
        assert_eq!(merged(vec![5..9, 0..3, 3..4, 6..7]), [0..4, 5..9]);
        assert_eq!(merged(Vec::new()), Vec::<Range<usize>>::new());
    }

    #[test]
    fn hints_after_a_last_line_break_are_not_on_the_line_before_it() {
        let rope = Rope::from_str("ab\n");
        let mut state = HintState::default();
        state.replace(
            &ask(&rope, 0..2, 0),
            vec![
                hint(1, Affinity::After, "b"),
                hint(3, Affinity::After, "end"),
            ],
        );
        let mut late = ask(&rope, 0..1, 0);
        late.since =
            ChangeSet::from_edits(3, [Edit::insert(3, "xy")]).unwrap_or_else(|err| panic!("{err}"));
        state.edited(&late.since);
        state.replace(&late, Vec::new());
        assert_eq!(shown(&state), [(5, "end")]);
    }

    #[test]
    fn hints_or_an_ask_alone_are_held() {
        assert!(!HintState::default().holds());
        let asked = HintState {
            asked: Some(0),
            ..HintState::default()
        };
        assert!(asked.holds());
        let there = HintState {
            hints: vec![hint(0, Affinity::After, "a")],
            ..HintState::default()
        };
        assert!(there.holds());
    }
}
