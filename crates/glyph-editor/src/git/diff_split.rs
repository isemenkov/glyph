//! A document beside its base: a read-only view of the base text left of
//! the document's view, filler rows keeping equal lines side by side, and
//! the two scrolled together.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use glyph_core::{ChangeSet, Edit, History, Rope, Selection};

use crate::command::{Command, Context, Scope};
use crate::cursor;
use crate::document::{Document, DocumentId, FileText, ReadOnly};
use crate::edit::jump;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::git::diff::{ChangesBase, DiffMark, Hunk, Stage};
use crate::layout::Axis;
use crate::markup::Role;
use crate::rows::{Block, BlockSource, RowMap, Top, ViewRows, VirtualRow};
use crate::view::{View, ViewId};

pub(crate) const BUILTIN: [Command; 1] = [Command {
    name: "git_diff_split",
    doc: "Show the file's base text beside it, aligned and scrolled together, or close it again.",
    run: git_diff_split,
    scope: Scope::Text,
}];

/// Which text of a side-by-side diff a view shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PairSide {
    Base,
    Current,
}

impl PairSide {
    const fn other(self) -> Self {
        match self {
            Self::Base => Self::Current,
            Self::Current => Self::Base,
        }
    }

    /// The side's lines of `hunk`.
    const fn lines(self, hunk: &Hunk) -> &Range<usize> {
        match self {
            Self::Base => &hunk.base,
            Self::Current => &hunk.current,
        }
    }
}

/// A view's part in a side-by-side diff.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Paired {
    pub(crate) side: PairSide,
    /// The width both views wrap at, the narrower one's, so that equal
    /// lines take equal rows.
    pub(crate) width: f32,
}

/// Changed lines a view draws on a background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownChange<'a> {
    pub lines: Range<usize>,
    /// The changed words of each of `lines`, when they are known.
    pub words: Option<&'a [Vec<Range<usize>>]>,
    pub line_mark: DiffMark,
    pub word_mark: DiffMark,
    pub staged: bool,
}

/// `count` filler rows above `line`.
type Filler = (usize, usize);

/// What the fillers of a pair were placed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AlignKey {
    changes: u64,
    versions: [u64; 2],
    blocks: [u64; 2],
    inlays: u64,
    wrap: Option<(u32, u64)>,
}

#[derive(Debug, Clone)]
struct Pair {
    base_view: ViewId,
    view: ViewId,
    base_document: DocumentId,
    document: DocumentId,
    base: ChangesBase,
    /// The base generation the base document's text is of.
    generation: u64,
    aligned: Option<AlignKey>,
    base_fillers: Vec<Filler>,
    fillers: Vec<Filler>,
    /// The side the other one follows.
    lead: PairSide,
    /// The lines of the base view's and the view's cursor after the last
    /// sync.
    cursors: Option<(usize, usize)>,
}

impl Pair {
    const fn view_of(&self, side: PairSide) -> ViewId {
        match side {
            PairSide::Base => self.base_view,
            PairSide::Current => self.view,
        }
    }

    fn side_of(&self, view: ViewId) -> Option<PairSide> {
        if view == self.base_view {
            Some(PairSide::Base)
        } else if view == self.view {
            Some(PairSide::Current)
        } else {
            None
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct DiffSplits {
    pairs: Vec<Pair>,
    /// The views that get their document's base beside them once its
    /// changes are known.
    wanted: BTreeMap<ViewId, (DocumentId, ChangesBase)>,
    /// The view scrolled without focus since the last sync.
    scrolled: Option<ViewId>,
}

impl DiffSplits {
    /// Drops the diffs that wait for changes, as when leaving the
    /// project; the open ones end with their views.
    pub(crate) fn leave(&mut self) {
        self.wanted.clear();
    }

    fn of(&self, view: ViewId) -> Option<&Pair> {
        self.pairs.iter().find(|pair| pair.side_of(view).is_some())
    }
}

fn filler_blocks(fillers: &[Filler]) -> Vec<Block> {
    let row = VirtualRow {
        background: Some(Role::Diff {
            mark: DiffMark::Filler,
            staged: false,
        }),
        ..VirtualRow::default()
    };
    fillers
        .iter()
        .map(|&(line, count)| Block {
            line,
            rows: vec![row.clone(); count].into(),
        })
        .collect()
}

/// Walks the lines of both sides and places fillers so that lines that
/// pair start on one row.
struct Aligner<'a> {
    base: &'a ViewRows<'a>,
    current: &'a ViewRows<'a>,
    /// The rows of each side since the last pair of lines.
    rows: (usize, usize),
    base_fillers: Vec<Filler>,
    fillers: Vec<Filler>,
}

impl Aligner<'_> {
    /// Makes base line `a` and line `b` start on one row.
    fn pair(&mut self, a: usize, b: usize) {
        let base = self.rows.0 + self.base.map().block_len(a, self.base.lines());
        let current = self.rows.1 + self.current.map().block_len(b, self.current.lines());
        if base < current {
            self.base_fillers.push((a, current - base));
        } else if current < base {
            self.fillers.push((b, base - current));
        }
        self.rows = (0, 0);
    }

    fn take(&mut self, a: usize, b: usize) {
        self.rows.0 += self.base.parts(a);
        self.rows.1 += self.current.parts(b);
    }

    /// Unchanged lines from `a` and from `b` to `end`; only those in
    /// sorted `uneven` can take other rows than their pair.
    fn equal(&mut self, a: usize, b: usize, end: usize, uneven: &[usize]) {
        if b >= end {
            return;
        }
        self.pair(a, b);
        let mut paired = b;
        let first = uneven.partition_point(|&line| line < b);
        for &line in uneven[first..].iter().take_while(|&&line| line < end) {
            if line > paired {
                self.pair(a + line - b, line);
            }
            self.take(a + line - b, line);
            if line + 1 < end {
                self.pair(a + line + 1 - b, line + 1);
                paired = line + 1;
            }
        }
    }

    /// Lines that differ: they pair one to one from the top, the longer
    /// side's rest pairs with nothing.
    fn changed(&mut self, base: Range<usize>, current: Range<usize>) {
        let paired = base.len().min(current.len());
        for (a, b) in base.clone().zip(current.clone()) {
            self.pair(a, b);
            self.take(a, b);
        }
        for a in base.start + paired..base.end {
            self.rows.0 += self.base.map().block_len(a, self.base.lines()) + self.base.parts(a);
        }
        for b in current.start + paired..current.end {
            self.rows.1 +=
                self.current.map().block_len(b, self.current.lines()) + self.current.parts(b);
        }
    }
}

/// The filler rows of the base and of the current text, whose rows
/// without them are `base` and `current`; sorted `uneven` are the current
/// lines outside `hunks` that may take other rows than their pair.
fn fillers(
    hunks: &[Hunk],
    base: &ViewRows<'_>,
    current: &ViewRows<'_>,
    uneven: &[usize],
) -> (Vec<Filler>, Vec<Filler>) {
    let mut out = Aligner {
        base,
        current,
        rows: (0, 0),
        base_fillers: Vec::new(),
        fillers: Vec::new(),
    };
    let (mut a, mut b) = (0, 0);
    for hunk in hunks {
        let cut = |lines: &Range<usize>, from: usize, count: usize| {
            let start = lines.start.clamp(from, count);
            start..lines.end.clamp(start, count)
        };
        let old = cut(&hunk.base, a, base.lines());
        let new = cut(&hunk.current, b, current.lines());
        let same = (old.start - a).min(new.start - b);
        out.equal(a, b, b + same, uneven);
        (a, b) = (old.end, new.end);
        out.changed(old, new);
    }
    let same = (base.lines() - a).min(current.lines() - b);
    out.equal(a, b, b + same, uneven);
    out.changed(a + same..base.lines(), b + same..current.lines());
    out.pair(base.lines(), current.lines());
    (out.base_fillers, out.fillers)
}

/// The last line of `side` at or above `line` that pairs with one of the
/// other side's `others` lines, and that line; `None` when none does.
fn paired_line(
    hunks: &[Hunk],
    side: PairSide,
    line: usize,
    others: usize,
) -> Option<(usize, usize)> {
    let mut line = line;
    loop {
        let next = hunks.partition_point(|hunk| side.lines(hunk).end <= line);
        if let Some(hunk) = hunks.get(next)
            && side.lines(hunk).start <= line
        {
            let (own, other) = (side.lines(hunk), side.other().lines(hunk));
            if let Some(last) = other.len().checked_sub(1) {
                let n = (line - own.start).min(last);
                return Some((own.start + n, other.start + n));
            }
            line = own.start.checked_sub(1)?;
            continue;
        }
        let Some(last) = next.checked_sub(1).map(|last| &hunks[last]) else {
            let n = line.min(others.checked_sub(1)?);
            return Some((n, n));
        };
        let (own, other) = (side.lines(last), side.other().lines(last));
        if let Some(rest) = others.checked_sub(other.end + 1) {
            let n = (line - own.end).min(rest);
            return Some((own.end + n, other.end + n));
        }
        if let Some(n) = own.len().min(other.len()).checked_sub(1) {
            return Some((own.start + n, other.start + n));
        }
        line = own.start.checked_sub(1)?;
    }
}

/// The row of the other side beside the row `top` of `side`.
fn beside(hunks: &[Hunk], side: PairSide, top: Top, from: &ViewRows<'_>, to: &ViewRows<'_>) -> Top {
    let top = from.clamp(top);
    let line = top.line.min(from.lines().saturating_sub(1));
    let (own, other) = paired_line(hunks, side, line, to.lines())
        .map_or((from.first(), to.first()), |(own, other)| {
            (from.line_row(own, 0), to.line_row(other, 0))
        });
    if top < own {
        return to.backward(other, own.skip - top.skip);
    }
    let rows = from.distance(own, top, usize::MAX).unwrap_or_default();
    to.forward(other, rows)
}

/// The text `doc` is compared with; `None` without changes, and against
/// the index when it holds no text of the file. A file not at `HEAD`, or
/// not there when a review starts, is compared with an empty text.
fn base_text(doc: &Document, base: ChangesBase) -> Option<Rope> {
    let compared = doc.git.against(base);
    compared.changes.as_ref()?;
    let texts = compared.base.as_ref()?;
    match base {
        ChangesBase::Head | ChangesBase::Review => {
            Some(texts.head_text().cloned().unwrap_or_default())
        }
        ChangesBase::Index => texts.index_text().map(|(text, _)| text.clone()),
    }
}

/// The edit between the first and the last difference of two texts.
fn replacement(old: &Rope, new: &Rope) -> Option<ChangeSet> {
    let start = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let most = old.len_chars().min(new.len_chars()) - start;
    let tail = old
        .chars_at(old.len_chars())
        .reversed()
        .zip(new.chars_at(new.len_chars()).reversed())
        .take(most)
        .take_while(|(a, b)| a == b)
        .count();
    let text = new.slice(start..new.len_chars() - tail).to_string();
    ChangeSet::from_edits(
        old.len_chars(),
        [Edit::replace(start, old.len_chars() - tail, text)],
    )
    .ok()
}

impl Editor {
    /// Closes the side-by-side diff `view` is in, or else opens its
    /// document's base left of it: the base its inline changes show
    /// against, `HEAD` without them. The focus stays. True when it opened;
    /// `None` for a document without changes known.
    ///
    /// # Errors
    ///
    /// `UnknownView`; `NoRoom` when a half of the view would be too
    /// narrow.
    pub fn toggle_diff_split(&mut self, view: ViewId) -> Result<Option<bool>, EditorError> {
        let v = self.view(view)?;
        if self.git.splits.of(view).is_some() {
            self.close_diff_split(view);
            return Ok(Some(false));
        }
        let base = v.changes_base().unwrap_or(ChangesBase::Head);
        let opened = self.open_diff_split(view, base)?;
        Ok(opened.then_some(true))
    }

    /// Opens `view`'s document's `base` left of it. False for a document
    /// without changes known.
    fn open_diff_split(&mut self, view: ViewId, base: ChangesBase) -> Result<bool, EditorError> {
        let v = self.view(view)?;
        let document = v.document();
        let (height, width) = (v.height, v.width);
        let doc = self.document(document)?;
        let Some(text) = base_text(doc, base) else {
            return Ok(false);
        };
        self.room(view, Axis::Vertical)?;
        let file = doc.commit_file.as_ref().map_or_else(
            || self.document_name(doc),
            |at| at.path.display().to_string(),
        );
        let version = match base {
            ChangesBase::Head if doc.commit_file.is_some() => "parent",
            ChangesBase::Head => "HEAD",
            ChangesBase::Index => "index",
            ChangesBase::Review => doc.git.review_name,
        };
        let name = format!("{file} @ {version}");
        let generation = doc.git.against(base).generation;
        let base_document = self.open_document(text, None);
        if let Some(doc) = self.documents.get_mut(&base_document) {
            doc.read_only = Some(ReadOnly::Generated);
            doc.generated = Some(name);
            doc.base_of = Some(document);
        }
        self.pick_language(base_document);
        let base_view = self.insert_view_before(
            view,
            View {
                height,
                width,
                ..View::new(base_document)
            },
        );
        for (id, side) in [(base_view, PairSide::Base), (view, PairSide::Current)] {
            if let Some(v) = self.views.get_mut(&id) {
                v.paired = Some(Paired { side, width: 0.0 });
            }
        }
        self.git.splits.pairs.push(Pair {
            base_view,
            view,
            base_document,
            document,
            base,
            generation,
            aligned: None,
            base_fillers: Vec::new(),
            fillers: Vec::new(),
            lead: PairSide::Current,
            cursors: None,
        });
        self.sync_change_blocks();
        self.align_diff_splits();
        Ok(true)
    }

    /// Opens `view`'s document's `base` beside it now, or once its changes
    /// are known.
    pub(crate) fn want_diff_split(&mut self, view: ViewId, base: ChangesBase) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let document = v.document();
        if let Some(pair) = self.git.splits.of(view) {
            if pair.base == base {
                return;
            }
            self.close_diff_split(view);
        }
        self.git.splits.wanted.insert(view, (document, base));
        self.settle_diff_splits();
    }

    /// The view of the document in the side-by-side diff whose base view
    /// is `view`.
    pub(crate) fn beside_base(&self, view: ViewId) -> Option<ViewId> {
        let pair = self.git.splits.of(view)?;
        (pair.base_view == view).then_some(pair.view)
    }

    /// The view of the document and the base of the side-by-side diff
    /// `view` is in.
    pub(crate) fn diff_split_of(&self, view: ViewId) -> Option<(ViewId, ChangesBase)> {
        self.git.splits.of(view).map(|pair| (pair.view, pair.base))
    }

    /// The base text shown beside the view of the document.
    pub(crate) fn base_beside(&self, view: ViewId) -> Option<DocumentId> {
        let pair = self.git.splits.of(view)?;
        (pair.view == view).then_some(pair.base_document)
    }

    /// Ends the side-by-side diff `view` is in, if any.
    pub(crate) fn close_diff_split(&mut self, view: ViewId) {
        if let Some(n) = self
            .git
            .splits
            .pairs
            .iter()
            .position(|pair| pair.side_of(view).is_some())
        {
            self.end_pair(n);
        }
    }

    /// Ends the side-by-side diff whose base is `document`. False without
    /// one.
    pub(crate) fn close_diff_base(&mut self, document: DocumentId) -> bool {
        let found = self
            .git
            .splits
            .pairs
            .iter()
            .position(|pair| pair.base_document == document);
        if let Some(n) = found {
            self.end_pair(n);
        }
        found.is_some()
    }

    /// Ends pair `n`: its base view closes, or shows the document when it
    /// is the window's only one left.
    fn end_pair(&mut self, n: usize) {
        let pair = self.git.splits.pairs.remove(n);
        for (view, document) in [
            (pair.base_view, pair.base_document),
            (pair.view, pair.document),
        ] {
            if let Some(v) = self.views.get_mut(&view)
                && v.document == document
            {
                v.paired = None;
                let _ = self.set_blocks(view, BlockSource::DiffSplit, Vec::new());
            }
        }
        let base_shown = self
            .views
            .get(&pair.base_view)
            .is_some_and(|v| v.document == pair.base_document);
        if base_shown && let Some(window) = self.window_of_view(pair.base_view) {
            self.in_window(window, |editor| editor.close_base_view(&pair));
        }
        self.drop_unshown_bases();
        self.sync_change_blocks();
    }

    fn close_base_view(&mut self, pair: &Pair) {
        if self.window_view_count() > 1 {
            if self.window.focused == pair.base_view && self.window.layout.contains(pair.view) {
                let _ = self.focus(pair.view);
                self.settle_view(pair.view);
            }
            self.remove_view(pair.base_view);
        } else if self.documents.contains_key(&pair.document) {
            let landing = self.landing(pair.base_view, pair.document);
            self.put(pair.base_view, pair.document, landing);
            self.settle_view(pair.base_view);
            self.scroll_to_cursor(pair.base_view);
        } else {
            let _ = self.close_buffer_of(pair.base_document, true);
        }
    }

    /// Removes the base documents no view shows any more.
    fn drop_unshown_bases(&mut self) {
        let unshown: Vec<DocumentId> = self
            .documents
            .iter()
            .filter(|&(id, doc)| {
                doc.base_of.is_some() && !self.views.values().any(|view| view.document == *id)
            })
            .map(|(&id, _)| id)
            .collect();
        for id in unshown {
            self.remove_document(id);
        }
    }

    /// Opens the side-by-side diffs whose changes came, ends those with a
    /// view closed or on another document, or without a base any more, and
    /// gives the others the text of a base that changed.
    pub(crate) fn settle_diff_splits(&mut self) {
        self.open_wanted_splits();
        while let Some(n) = self
            .git
            .splits
            .pairs
            .iter()
            .position(|pair| !self.pair_holds(pair))
        {
            self.end_pair(n);
        }
        self.drop_unshown_bases();
        for n in 0..self.git.splits.pairs.len() {
            self.refresh_base(n);
        }
    }

    fn open_wanted_splits(&mut self) {
        if self.git.splits.wanted.is_empty() {
            return;
        }
        for (view, (document, base)) in std::mem::take(&mut self.git.splits.wanted) {
            let gone = self
                .views
                .get(&view)
                .is_none_or(|v| v.document != document || v.paired.is_some());
            if gone {
                continue;
            }
            let known = self
                .documents
                .get(&document)
                .is_some_and(|doc| doc.changes_against(base).is_some());
            if !known {
                self.git.splits.wanted.insert(view, (document, base));
                continue;
            }
            let Some(window) = self.window_of_view(view) else {
                continue;
            };
            self.in_window(window, |editor| {
                if !matches!(editor.open_diff_split(view, base), Ok(true)) {
                    if let Some(v) = editor.views.get_mut(&view) {
                        v.changes_shown.insert(document, base);
                    }
                    editor.sync_change_blocks();
                }
            });
        }
    }

    fn pair_holds(&self, pair: &Pair) -> bool {
        let shows = |view: ViewId, document: DocumentId| {
            self.views
                .get(&view)
                .is_some_and(|v| v.document == document)
        };
        shows(pair.base_view, pair.base_document)
            && shows(pair.view, pair.document)
            && self
                .documents
                .get(&pair.document)
                .is_some_and(|doc| base_text(doc, pair.base).is_some())
    }

    /// Gives pair `n`'s base document the base text of the changes shown,
    /// once they are of a newer base.
    fn refresh_base(&mut self, n: usize) {
        let pair = &self.git.splits.pairs[n];
        let (base_document, base, generation) = (pair.base_document, pair.base, pair.generation);
        let Some(doc) = self.documents.get(&pair.document) else {
            return;
        };
        let compared = doc.git.against(base);
        let current = compared.generation;
        if generation == current || compared.changes_generation != current {
            return;
        }
        let Some(text) = base_text(doc, base) else {
            return;
        };
        self.git.splits.pairs[n].generation = current;
        let Some(old) = self.documents.get(&base_document) else {
            return;
        };
        if old.rope == text {
            return;
        }
        let version = old.version;
        let file = FileText {
            read_only: Some(ReadOnly::Generated),
            ..FileText::new(text)
        };
        if let Some(changes) = replacement(&old.rope, &file.text) {
            let _ = self.reload(base_document, version, &changes, &file);
        }
        if let Some(doc) = self.documents.get_mut(&base_document) {
            doc.history = History::new(doc.rope.len_chars());
            doc.saved = Some(doc.history.current());
        }
    }

    /// Places the filler rows of every side-by-side diff again when its
    /// texts, changes, rows or widths moved, and scrolls the view that
    /// follows to the row beside the other's first one.
    pub(crate) fn align_diff_splits(&mut self) {
        for n in 0..self.git.splits.pairs.len() {
            if !self.pair_holds(&self.git.splits.pairs[n]) {
                continue;
            }
            self.pair_widths(n);
            self.place_fillers(n);
            self.follow_lead(n);
        }
        self.git.splits.scrolled = None;
    }

    /// Makes both views of pair `n` wrap at the narrower one's width.
    fn pair_widths(&mut self, n: usize) {
        let pair = &self.git.splits.pairs[n];
        let ids = [pair.base_view, pair.view];
        let width = ids
            .iter()
            .filter_map(|id| self.views.get(id))
            .map(|v| v.text_width)
            .fold(f32::INFINITY, f32::min);
        for id in ids {
            if let Some(paired) = self.views.get_mut(&id).and_then(|v| v.paired.as_mut()) {
                paired.width = width;
            }
        }
    }

    fn align_key(&self, pair: &Pair) -> Option<AlignKey> {
        let (base, view) = (
            self.views.get(&pair.base_view)?,
            self.views.get(&pair.view)?,
        );
        let base_doc = self.documents.get(&pair.base_document)?;
        let doc = self.documents.get(&pair.document)?;
        Some(AlignKey {
            changes: doc.git.against(pair.base).changes_serial,
            versions: [base_doc.version, doc.version],
            blocks: [base.rows.generation(), view.rows.generation()],
            inlays: doc.inlays.generation(),
            wrap: self
                .wrap_of(view)
                .map(|wrap| (wrap.width.to_bits(), wrap.generation)),
        })
    }

    fn place_fillers(&mut self, n: usize) {
        let pair = &self.git.splits.pairs[n];
        let key = self.align_key(pair);
        if key.is_none() || key == pair.aligned {
            return;
        }
        let Some((base_fillers, fillers)) = self.fillers_of(pair) else {
            return;
        };
        let (base_view, view) = (pair.base_view, pair.view);
        if base_fillers != pair.base_fillers {
            let _ = self.set_blocks(
                base_view,
                BlockSource::DiffSplit,
                filler_blocks(&base_fillers),
            );
            self.git.splits.pairs[n].base_fillers = base_fillers;
        }
        if fillers != self.git.splits.pairs[n].fillers {
            let _ = self.set_blocks(view, BlockSource::DiffSplit, filler_blocks(&fillers));
            self.git.splits.pairs[n].fillers = fillers;
        }
        let key = self.align_key(&self.git.splits.pairs[n]);
        self.git.splits.pairs[n].aligned = key;
    }

    fn fillers_of(&self, pair: &Pair) -> Option<(Vec<Filler>, Vec<Filler>)> {
        let (base, view) = (
            self.views.get(&pair.base_view)?,
            self.views.get(&pair.view)?,
        );
        let base_doc = self.documents.get(&pair.base_document)?;
        let doc = self.documents.get(&pair.document)?;
        let base_map = base.rows.without(BlockSource::DiffSplit);
        let map = view.rows.without(BlockSource::DiffSplit);
        let base_rows = ViewRows::new(&base_map, base_doc.rope.slice(..), self.wrap_of(base));
        let rows = ViewRows::new(&map, doc.rope.slice(..), self.wrap_of(view));
        let hunks = doc.changes_against(pair.base)?.shown(pair.base);
        let mut uneven = uneven_lines(doc, &map, rows.wraps());
        uneven.extend(
            base_map
                .blocks()
                .iter()
                .filter_map(|block| beside_unchanged(hunks, block.line)),
        );
        uneven.sort_unstable();
        uneven.dedup();
        Some(fillers(hunks, &base_rows, &rows, &uneven))
    }

    /// The side the other one follows: the view scrolled without focus,
    /// else the focused one, else the one before.
    fn lead_of(&self, pair: &Pair) -> PairSide {
        self.git
            .splits
            .scrolled
            .and_then(|view| pair.side_of(view))
            .or_else(|| {
                let focused = self
                    .all_windows()
                    .find(|window| window.layout.contains(pair.view))?
                    .focused;
                pair.side_of(focused)
            })
            .unwrap_or(pair.lead)
    }

    fn follow_lead(&mut self, n: usize) {
        let pair = &self.git.splits.pairs[n];
        let lead = self.lead_of(pair);
        let follower = pair.view_of(lead.other());
        let focused = self.window.focused == follower;
        let Some((line, beside_line, top)) = self.beside_lead(pair, lead) else {
            return;
        };
        let moved = pair.cursors.is_none_or(|(base, current)| match lead {
            PairSide::Base => base != line,
            PairSide::Current => current != line,
        });
        self.git.splits.pairs[n].lead = lead;
        if focused {
            let _ = self.scroll_view_top(follower, top);
        } else {
            self.move_follower(follower, moved.then_some(beside_line), top);
        }
        let pair = &self.git.splits.pairs[n];
        let cursors = self
            .cursor_line_of(pair.base_view)
            .zip(self.cursor_line_of(pair.view));
        self.git.splits.pairs[n].cursors = cursors;
    }

    /// Makes `top` the first row of a view without focus, its cursor on
    /// `line` when that is given.
    fn move_follower(&mut self, follower: ViewId, line: Option<usize>, top: Top) {
        let mode = self.window.mode;
        let Some(v) = self.views.get_mut(&follower) else {
            return;
        };
        if let Some(line) = line
            && let Some(doc) = self.documents.get(&v.document)
        {
            let text = doc.rope.slice(..);
            let at = text.line_to_char(line.min(text.len_lines() - 1));
            v.selection = jump::fit(text, &Selection::point(at), mode);
            v.sticky = None;
            v.sticky_x = None;
        }
        v.top = top;
    }

    fn cursor_line_of(&self, view: ViewId) -> Option<usize> {
        let v = self.views.get(&view)?;
        let text = self.documents.get(&v.document)?.rope.slice(..);
        let pos = cursor::cursor_position(text, v.selection.primary());
        Some(cursor::line_of(text, pos))
    }

    /// The line of the lead's cursor, the line of the other side beside
    /// it, and the row beside the lead's first one.
    fn beside_lead(&self, pair: &Pair, lead: PairSide) -> Option<(usize, usize, Top)> {
        let from = self.views.get(&pair.view_of(lead))?;
        let to = self.views.get(&pair.view_of(lead.other()))?;
        let hunks = self
            .documents
            .get(&pair.document)?
            .changes_against(pair.base)?
            .shown(pair.base);
        let (from_rows, to_rows) = (self.layout_of(from)?, self.layout_of(to)?);
        let line = self.cursor_line_of(pair.view_of(lead))?;
        let beside_line =
            paired_line(hunks, lead, line, to_rows.lines()).map_or(0, |(_, other)| other);
        let top = beside(hunks, lead, from.top, &from_rows, &to_rows);
        Some((line, beside_line, top))
    }

    /// Notes that `view` was scrolled by itself, so that the view beside
    /// it follows even with the focus.
    pub(crate) fn note_scrolled(&mut self, view: ViewId) {
        if self.git.splits.of(view).is_some() {
            self.git.splits.scrolled = Some(view);
            self.align_diff_splits();
        }
    }

    /// Whether `view` scrolls sideways only with the focused view beside
    /// it.
    pub(crate) fn follows_beside(&self, view: ViewId) -> bool {
        view != self.window.focused
            && self
                .git
                .splits
                .of(view)
                .is_some_and(|pair| pair.side_of(self.window.focused).is_some())
    }

    /// Scrolls the view beside `view` as far sideways as `view` is.
    pub(crate) fn scroll_beside_x(&mut self, view: ViewId) {
        let Some(left) = self.views.get(&view).map(|v| v.left) else {
            return;
        };
        let beside = self
            .git
            .splits
            .of(view)
            .and_then(|pair| Some(pair.view_of(pair.side_of(view)?.other())));
        if let Some(v) = beside.and_then(|id| self.views.get_mut(&id)) {
            v.left = left;
            v.follow = false;
        }
    }

    /// The first lines of the changes in the base text `view` shows in a
    /// side-by-side diff; `None` for any other view.
    pub(crate) fn base_hunk_lines(&self, view: ViewId) -> Option<Vec<usize>> {
        let pair = self.git.splits.of(view)?;
        if pair.base_view != view {
            return None;
        }
        let hunks = self
            .documents
            .get(&pair.document)?
            .changes_against(pair.base)?
            .shown(pair.base);
        Some(hunks.iter().map(|hunk| hunk.base.start).collect())
    }

    /// The changed lines among `lines` that `view` draws on a background:
    /// the new ones of its inline changes, or its side's of a side-by-side
    /// diff.
    #[must_use]
    pub fn shown_changes(&self, view: ViewId, lines: &Range<usize>) -> Vec<ShownChange<'_>> {
        let Some(v) = self.views.get(&view) else {
            return Vec::new();
        };
        let (document, base, side) = match self.git.splits.of(view) {
            Some(pair) => {
                let side = pair.side_of(view).unwrap_or(PairSide::Current);
                (pair.document, pair.base, side)
            }
            None => match v.changes_base() {
                Some(base) => (v.document, base, PairSide::Current),
                None => return Vec::new(),
            },
        };
        let Some(changes) = self
            .documents
            .get(&document)
            .and_then(|doc| doc.changes_against(base))
        else {
            return Vec::new();
        };
        let hunks = changes.shown(base);
        let first = hunks.partition_point(|hunk| side.lines(hunk).end <= lines.start);
        hunks[first..]
            .iter()
            .take_while(|hunk| side.lines(hunk).start < lines.end)
            .filter(|hunk| !side.lines(hunk).is_empty())
            .map(|hunk| {
                let words = hunk.words.as_deref();
                let (words, line_mark, word_mark) = match side {
                    PairSide::Base => (
                        words.map(|words| words.old.as_slice()),
                        DiffMark::Old,
                        DiffMark::OldWord,
                    ),
                    PairSide::Current => (
                        words.map(|words| words.new.as_slice()),
                        DiffMark::New,
                        DiffMark::NewWord,
                    ),
                };
                ShownChange {
                    lines: side.lines(hunk).clone(),
                    words,
                    line_mark,
                    word_mark,
                    staged: hunk.stage == Stage::Staged,
                }
            })
            .collect()
    }
}

/// The lines of `doc` with other virtual rows above them, and while they
/// wrap those with inlays, sorted: a base line has neither.
fn uneven_lines(doc: &Document, map: &Arc<RowMap>, wraps: bool) -> Vec<usize> {
    let mut lines: Vec<usize> = map.blocks().iter().map(|block| block.line).collect();
    if wraps && !doc.inlays.is_empty() {
        let len = doc.rope.len_chars();
        lines.extend(
            doc.inlays
                .between(0, len + 1)
                .into_iter()
                .map(|inlay| doc.rope.char_to_line(inlay.pos.min(len))),
        );
    }
    lines.sort_unstable();
    lines.dedup();
    lines
}

/// The line beside a line of the base that did not change.
fn beside_unchanged(hunks: &[Hunk], line: usize) -> Option<usize> {
    let next = hunks.partition_point(|hunk| hunk.base.end <= line);
    if hunks.get(next).is_some_and(|hunk| hunk.base.start <= line) {
        return None;
    }
    Some(next.checked_sub(1).map_or(line, |last| {
        hunks[last].current.end + (line - hunks[last].base.end)
    }))
}

/// Opens or closes the base text beside the focused view's document.
fn git_diff_split(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let view = ctx.view_id();
    if ctx.editor_mut().toggle_diff_split(view)?.is_none() {
        ctx.editor_mut().set_message("not a git file");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
