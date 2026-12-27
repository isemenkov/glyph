//! The calls into and out of a symbol, and the types above and below
//! one, through the document's language server: a picker whose rows are a
//! tree from the symbol at the cursor. Each row's own calls or types are
//! asked for when it is unfolded the first time, never before, so a
//! function that calls itself goes only as deep as it is unfolded.

use std::sync::Arc;
use std::time::Instant;

use crate::activity::ServerId;
use crate::command::{Command, Context, Scope};
use crate::document::DocumentId;
use crate::edit::jump::Spot;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::lsp::server_messages::ServerFailure;
use crate::lsp::symbols::{kind_tag, search, shown_detail};
use crate::mode::Mode;
use crate::navigate::{Ask, LATE, Location};
use crate::picker::tree::{CLOSED, FOLDED, Folds, Node, Tree};
use crate::picker::{Cell, CellStyle, Item, Picker, PickerId, PickerKind, Target};
use crate::popup::ServerFeatures;
use crate::request::{LspRequest, Request};

pub(crate) const BUILTIN: [Command; 2] = [
    Command {
        name: "call_hierarchy",
        doc: "Show the calls into the function under the cursor as a tree, or the calls out of it.",
        run: call_hierarchy,
        scope: Scope::Text,
    },
    Command {
        name: "type_hierarchy",
        doc: "Show the supertypes of the type under the cursor as a tree, or its subtypes.",
        run: type_hierarchy,
        scope: Scope::Text,
    },
];

#[allow(clippy::unnecessary_wraps)]
fn call_hierarchy(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    ctx.editor_mut().ask_hierarchy(HierarchyKind::Calls, now);
    Ok(())
}

#[allow(clippy::unnecessary_wraps)]
fn type_hierarchy(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    ctx.editor_mut().ask_hierarchy(HierarchyKind::Types, now);
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HierarchyKind {
    Calls,
    Types,
}

impl HierarchyKind {
    /// The feature's name in messages.
    #[must_use]
    pub const fn feature(self) -> &'static str {
        match self {
            Self::Calls => "call hierarchy",
            Self::Types => "type hierarchy",
        }
    }

    const fn offered(self, features: &ServerFeatures) -> bool {
        match self {
            Self::Calls => features.call_hierarchy,
            Self::Types => features.type_hierarchy,
        }
    }

    /// The view it opens with.
    const fn view(self) -> HierarchyView {
        match self {
            Self::Calls => HierarchyView::Incoming,
            Self::Types => HierarchyView::Supertypes,
        }
    }
}

/// What the rows under a symbol are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HierarchyView {
    Incoming,
    Outgoing,
    Supertypes,
    Subtypes,
}

impl HierarchyView {
    #[must_use]
    pub const fn kind(self) -> HierarchyKind {
        match self {
            Self::Incoming | Self::Outgoing => HierarchyKind::Calls,
            Self::Supertypes | Self::Subtypes => HierarchyKind::Types,
        }
    }

    /// The picker's title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Incoming => "Incoming calls",
            Self::Outgoing => "Outgoing calls",
            Self::Supertypes => "Supertypes",
            Self::Subtypes => "Subtypes",
        }
    }

    const fn nothing(self) -> &'static str {
        match self {
            Self::Incoming => "no incoming calls",
            Self::Outgoing => "no outgoing calls",
            Self::Supertypes => "no supertypes",
            Self::Subtypes => "no subtypes",
        }
    }

    const fn other(self) -> Self {
        match self {
            Self::Incoming => Self::Outgoing,
            Self::Outgoing => Self::Incoming,
            Self::Supertypes => Self::Subtypes,
            Self::Subtypes => Self::Supertypes,
        }
    }
}

/// A symbol as `server` wrote it, given back to it to ask for its calls
/// or types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HierarchyItem {
    pub server: ServerId,
    pub raw: Arc<str>,
}

/// A symbol of a hierarchy and the place its row goes to: the first call
/// for a call, its name otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HierarchyRow {
    pub name: String,
    /// An LSP `SymbolKind`.
    pub kind: u32,
    pub deprecated: bool,
    pub detail: Option<String>,
    pub location: Location,
    /// How many calls the row stands for; 0 for a row that is no call.
    pub calls: usize,
    pub item: HierarchyItem,
}

/// Whether a symbol's own rows were asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    Not,
    Asked(u64),
    Done,
}

#[derive(Debug, Clone)]
struct Entry {
    row: HierarchyRow,
    detail: Option<String>,
    spot: Spot,
    /// The path and line of the spot.
    place: String,
    load: Load,
}

/// The rows of a hierarchy asked for so far, as a tree.
#[derive(Debug, Clone)]
pub(crate) struct Hierarchy {
    document: DocumentId,
    view: HierarchyView,
    entries: Vec<Entry>,
    tree: Tree,
    unknown: Option<String>,
}

impl Hierarchy {
    fn new(document: DocumentId, view: HierarchyView, roots: Vec<Entry>) -> Self {
        let mut tree = Tree::default();
        tree.set_nodes(
            (0..roots.len())
                .map(|n| Node {
                    parent: None,
                    depth: 0,
                    end: n + 1,
                })
                .collect(),
        );
        Self {
            document,
            view,
            entries: roots,
            tree,
            unknown: None,
        }
    }

    pub(crate) const fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) const fn tree(&self) -> &Tree {
        &self.tree
    }

    pub(crate) fn unknown_kind(&self) -> Option<&str> {
        self.unknown.as_deref()
    }

    fn is_root(&self, n: usize) -> bool {
        self.tree.parent(n).is_none()
    }

    /// Whether the rows under node `n` were never asked for.
    pub(crate) fn is_unloaded(&self, n: usize) -> bool {
        self.entries
            .get(n)
            .is_some_and(|entry| entry.load == Load::Not)
    }

    fn unloaded_roots(&self) -> Vec<usize> {
        (0..self.len())
            .filter(|&n| self.is_root(n) && self.is_unloaded(n))
            .collect()
    }

    fn loading(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| matches!(entry.load, Load::Asked(_)))
    }

    fn asked(&self, seq: u64) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.load == Load::Asked(seq))
    }

    /// The other view from the same roots, nothing under them yet.
    fn switched(&self) -> Self {
        let roots = (0..self.len())
            .filter(|&n| self.is_root(n))
            .map(|n| Entry {
                load: Load::Not,
                ..self.entries[n].clone()
            })
            .collect();
        Self::new(self.document, self.view.other(), roots)
    }

    /// As it is kept once closed: what was asked for and did not come is
    /// asked for again.
    pub(crate) fn closed(mut self) -> Self {
        for entry in &mut self.entries {
            if let Load::Asked(_) = entry.load {
                entry.load = Load::Not;
            }
        }
        self
    }

    /// Puts `rows` under node `n`; `selected` where it is after that.
    fn insert(&mut self, n: usize, rows: Vec<Entry>, selected: Option<usize>) -> Option<usize> {
        let count = rows.len();
        self.entries[n].load = Load::Done;
        self.tree.insert_children(n, count);
        self.entries.splice(n + 1..=n, rows);
        selected.map(|at| if at > n { at + count } else { at })
    }

    pub(crate) fn refresh(&mut self, query: &str) {
        let entries = &self.entries;
        self.unknown = search(&mut self.tree, query, |n| {
            (entries[n].row.name.as_str(), entries[n].row.kind)
        });
    }

    /// The rows as picker items: as the outline's, then how many calls a
    /// row stands for when several, and the place.
    pub(crate) fn items(&self) -> Vec<Item> {
        let mut items = Vec::new();
        for (row, lead) in self.tree.leads().into_iter().enumerate() {
            let Some(n) = self.tree.row_node(row) else {
                continue;
            };
            let entry = &self.entries[n];
            let context = self.tree.is_context(row);
            let name = if context {
                CellStyle::Dim
            } else if entry.row.deprecated {
                CellStyle::Struck
            } else {
                CellStyle::Normal
            };
            let count = if entry.row.calls > 1 {
                format!("×{}", entry.row.calls)
            } else {
                String::new()
            };
            let cells = [
                lead.guides,
                if entry.load == Load::Done {
                    lead.fold
                } else {
                    Cell::styled(CLOSED, CellStyle::Fold { open: false })
                },
                Cell::styled(
                    format!("{} ", kind_tag(entry.row.kind)),
                    CellStyle::Kind {
                        kind: entry.row.kind,
                        dim: context,
                    },
                ),
                Cell::new(entry.row.name.as_str(), name, !context),
                if lead.folded {
                    Cell::styled(FOLDED, CellStyle::Folded)
                } else {
                    Cell::styled("", CellStyle::Normal)
                },
                Cell::styled(entry.detail.as_deref().unwrap_or_default(), CellStyle::Dim),
                Cell::styled(count, CellStyle::Dim),
                Cell::styled(entry.place.as_str(), CellStyle::Dim),
            ];
            let target = Target::Symbol {
                symbol: n,
                spot: entry.spot.clone(),
            };
            items.push(Item::new(cells, target));
        }
        items
    }
}

impl Folds for Hierarchy {
    fn tree(&self) -> &Tree {
        &self.tree
    }

    fn set_fold(&mut self, n: usize, folded: bool) {
        self.tree.set_folded(n, folded);
    }

    fn forget_folds(&mut self) {}
}

/// The hierarchy waiting for its roots, and when it was asked for.
#[derive(Debug, Clone)]
pub(crate) struct HierarchyAsk {
    kind: HierarchyKind,
    ask: Ask,
    at: Instant,
}

impl Editor {
    fn ask_hierarchy(&mut self, kind: HierarchyKind, now: Instant) {
        if self.window.mode == Mode::Insert {
            return;
        }
        let (document, encoding, features) = match self.served() {
            Ok(served) => served,
            Err(message) => {
                self.set_message(message);
                return;
            }
        };
        if !kind.offered(&features) {
            self.set_message(format!("the language server has no {}", kind.feature()));
            return;
        }
        let ask = self.new_ask(document);
        let position = self.cursor_position(encoding);
        self.requests
            .push(Request::Lsp(LspRequest::PrepareHierarchy {
                document,
                version: ask.version,
                seq: ask.seq,
                kind,
                position,
            }));
        self.asks.hierarchy = Some(HierarchyAsk { kind, ask, at: now });
    }

    /// The answer to `LspRequest::PrepareHierarchy`, which opens the
    /// picker, or to `LspRequest::HierarchyLevel`, whose rows go under
    /// the one they were asked for. True when taken.
    pub(crate) fn hierarchy_result_here(
        &mut self,
        seq: u64,
        result: Result<Vec<HierarchyRow>, ServerFailure>,
        now: Instant,
    ) -> bool {
        match self.asks.hierarchy.take_if(|asked| asked.ask.seq == seq) {
            Some(asked) => self.hierarchy_roots(&asked, result, now),
            None => self.hierarchy_level(seq, result),
        }
    }

    /// Dropped when the cursor moved since, as a go-to answer is.
    fn hierarchy_roots(
        &mut self,
        asked: &HierarchyAsk,
        result: Result<Vec<HierarchyRow>, ServerFailure>,
        now: Instant,
    ) -> bool {
        let here = self.still_at(&asked.ask);
        let late = now.saturating_duration_since(asked.at) >= LATE;
        if !(here || late && self.documents.contains_key(&asked.ask.document)) {
            return false;
        }
        let feature = asked.kind.feature();
        match result {
            Err(failure) => self.show_failure(failure),
            Ok(rows) if rows.is_empty() => self.set_message(format!("no {feature} here")),
            Ok(_) if !here => {
                self.set_message(format!("the {feature} came after the cursor moved"));
            }
            Ok(rows) => {
                let roots = self.hierarchy_entries(rows);
                let view = asked.kind.view();
                self.open_hierarchy(Hierarchy::new(asked.ask.document, view, roots));
            }
        }
        true
    }

    fn hierarchy_entries(&self, rows: Vec<HierarchyRow>) -> Vec<Entry> {
        rows.into_iter()
            .map(|row| Entry {
                detail: row.detail.as_deref().and_then(shown_detail),
                spot: self.location_spot(&row.location),
                place: format!(
                    "{}:{}",
                    self.relative(&row.location.path),
                    row.location.line + 1
                ),
                load: Load::Not,
                row,
            })
            .collect()
    }

    /// Opens the picker over `hierarchy` and asks for what is under its
    /// roots unless it is there.
    pub(crate) fn open_hierarchy(&mut self, hierarchy: Hierarchy) -> Option<PickerId> {
        let kind = PickerKind::Hierarchy {
            view: hierarchy.view,
        };
        let id = self.open_picker_with(|id| Picker::with_hierarchy(id, kind, hierarchy))?;
        if let Some(open) = &mut self.window.picker {
            open.change_hierarchy(|_, _| None);
            open.stop_walking();
        }
        self.load_hierarchy_roots();
        Some(id)
    }

    fn load_hierarchy_roots(&mut self) {
        let roots = self
            .window
            .picker
            .as_ref()
            .and_then(Picker::hierarchy)
            .map_or_default(Hierarchy::unloaded_roots);
        for n in roots {
            self.load_hierarchy(n);
        }
    }

    /// Asks for the rows under the selected one.
    pub(crate) fn load_selected_hierarchy(&mut self) {
        let selected = self.window.picker.as_ref().and_then(Picker::selected_node);
        if let Some(n) = selected {
            self.load_hierarchy(n);
        }
    }

    fn load_hierarchy(&mut self, n: usize) {
        let Some(hierarchy) = self.window.picker.as_mut().and_then(Picker::hierarchy_mut) else {
            return;
        };
        if !hierarchy.is_unloaded(n) {
            return;
        }
        let seq = self.asks.next_seq(self.window.id);
        let entry = &mut hierarchy.entries[n];
        entry.load = Load::Asked(seq);
        self.requests.push(Request::Lsp(LspRequest::HierarchyLevel {
            document: hierarchy.document,
            seq,
            view: hierarchy.view,
            item: entry.row.item.clone(),
        }));
        if let Some(open) = &mut self.window.picker {
            open.start_walking();
        }
    }

    fn hierarchy_level(
        &mut self,
        seq: u64,
        result: Result<Vec<HierarchyRow>, ServerFailure>,
    ) -> bool {
        let Some((n, view)) = self
            .window
            .picker
            .as_ref()
            .and_then(Picker::hierarchy)
            .and_then(|hierarchy| Some((hierarchy.asked(seq)?, hierarchy.view)))
        else {
            return false;
        };
        let rows = result.map(|rows| self.hierarchy_entries(rows));
        let Some(open) = &mut self.window.picker else {
            return false;
        };
        let mut failed = None;
        let mut nothing = false;
        open.change_hierarchy(|hierarchy, selected| match rows {
            Ok(rows) => {
                nothing = rows.is_empty();
                hierarchy.insert(n, rows, selected)
            }
            Err(failure) => {
                hierarchy.entries[n].load = Load::Not;
                failed = Some(failure);
                selected
            }
        });
        if !open.hierarchy().is_some_and(Hierarchy::loading) {
            open.stop_walking();
        }
        if let Some(failure) = failed {
            self.show_failure(failure);
        } else if nothing {
            self.set_message(view.nothing());
        }
        true
    }

    /// Shows the other view of the open hierarchy, from its roots.
    pub(crate) fn switch_hierarchy(&mut self) {
        let Some(open) = &mut self.window.picker else {
            return;
        };
        let Some(other) = open.hierarchy().map(Hierarchy::switched) else {
            return;
        };
        open.set_kind(PickerKind::Hierarchy { view: other.view });
        open.stop_walking();
        open.change_hierarchy(|hierarchy, _| {
            *hierarchy = other;
            Some(0)
        });
        self.load_hierarchy_roots();
    }
}

#[cfg(test)]
mod tests {
    use glyph_core::Selection;

    use super::*;
    use crate::edit::jump::Where;
    use crate::picker::tree::TreeView;

    #[test]
    fn one_past_the_last_symbol_is_no_node() {
        let document = DocumentId(1);
        let empty = Hierarchy::new(document, HierarchyView::Incoming, Vec::new());
        let target = Target::Symbol {
            symbol: 0,
            spot: Spot {
                at: Where::Open(document),
                selection: Selection::point(0),
            },
        };
        assert_eq!(TreeView::Hierarchy(empty).node_of(&target), None);
    }
}
