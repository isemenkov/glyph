//! A history as bytes, for the next run.

use std::error::Error;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{DEFAULT_PAUSE, Group, History, Node};
use crate::change::{ChangeSet, Operation};
use crate::selection::{Range, Selection};

/// What a saved history may hold; its oldest revisions go until it fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub bytes: usize,
    /// Revisions last edited before go.
    pub oldest: SystemTime,
}

/// Why bytes are no history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedError {
    Format(postcard::Error),
    /// The revision, by its index, does not fit the ones before it.
    Revision(usize),
}

impl fmt::Display for SavedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(err) => write!(f, "{err}"),
            Self::Revision(id) => write!(f, "revision {id} does not fit the history"),
        }
    }
}

impl Error for SavedError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Format(err) => Some(err),
            Self::Revision(_) => None,
        }
    }
}

#[derive(Serialize, Deserialize)]
enum SavedOp<'a> {
    Retain(usize),
    Delete(usize),
    Insert(&'a str),
}

#[derive(Serialize, Deserialize)]
struct SavedSelection {
    ranges: Vec<(usize, usize)>,
    primary: usize,
}

#[derive(Serialize, Deserialize)]
struct SavedNode<'a> {
    parent: usize,
    last_child: Option<usize>,
    #[serde(borrow)]
    changes: Vec<SavedOp<'a>>,
    #[serde(borrow)]
    inverse: Vec<SavedOp<'a>>,
    before: SavedSelection,
    after: SavedSelection,
    /// Milliseconds since the Unix epoch.
    edited: u64,
}

#[derive(Serialize, Deserialize)]
struct SavedHistory<'a> {
    len: usize,
    last_child: Option<usize>,
    current: usize,
    /// Every revision but the root.
    #[serde(borrow)]
    nodes: Vec<SavedNode<'a>>,
}

impl<'a> SavedOp<'a> {
    fn all(changes: &'a ChangeSet) -> Vec<Self> {
        changes
            .ops()
            .map(|op| match op {
                Operation::Retain(n) => Self::Retain(n),
                Operation::Delete(n) => Self::Delete(n),
                Operation::Insert(text) => Self::Insert(text),
            })
            .collect()
    }

    fn changes(ops: &[Self]) -> Option<ChangeSet> {
        ChangeSet::from_ops(ops.iter().map(|op| match *op {
            Self::Retain(n) => Operation::Retain(n),
            Self::Delete(n) => Operation::Delete(n),
            Self::Insert(text) => Operation::Insert(text),
        }))
    }
}

impl SavedSelection {
    fn of(selection: &Selection) -> Self {
        Self {
            ranges: selection.iter().map(|r| (r.anchor, r.head)).collect(),
            primary: selection.primary_index(),
        }
    }

    /// The selection, if it fits a text of `len` chars.
    fn within(self, len: usize) -> Option<Selection> {
        let ranges = self.ranges.into_iter().map(|(a, h)| Range::new(a, h));
        let selection = Selection::new(ranges.collect(), self.primary).ok()?;
        selection.is_within(len).then_some(selection)
    }
}

impl<'a> SavedNode<'a> {
    fn of(node: &'a Node) -> Self {
        let since = node
            .edited
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .unwrap_or_default();
        Self {
            parent: node.parent,
            last_child: node.last_child,
            changes: SavedOp::all(&node.changes),
            inverse: SavedOp::all(&node.inverse),
            before: SavedSelection::of(&node.selection_before),
            after: SavedSelection::of(&node.selection_after),
            edited: u64::try_from(since.as_millis()).unwrap_or(u64::MAX),
        }
    }

    /// The node, if it fits its parent among `nodes`, the ones before it.
    fn node(self, nodes: &[Arc<Node>]) -> Option<Node> {
        let parent = nodes.get(self.parent)?;
        let changes = SavedOp::changes(&self.changes)?;
        let inverse = SavedOp::changes(&self.inverse)?;
        let (before, after) = (changes.len_before(), changes.len_after());
        let fits = parent.changes.len_after() == before
            && (inverse.len_before(), inverse.len_after()) == (after, before);
        if !fits {
            return None;
        }
        Some(Node {
            parent: self.parent,
            depth: parent.depth + 1,
            last_child: self.last_child,
            changes,
            inverse,
            selection_before: self.before.within(before)?,
            selection_after: self.after.within(after)?,
            created: None,
            edited: Some(UNIX_EPOCH.checked_add(Duration::from_millis(self.edited))?),
        })
    }
}

impl History {
    /// The history as bytes for `from_bytes`, cut to `limits`: the oldest
    /// revision goes until the rest fits. One on the way to the current
    /// revision becomes the root, and the branches off the old root go
    /// with it; any other takes its descendants along. `None` when only
    /// the root is left.
    #[must_use]
    pub fn to_bytes(&self, limits: Limits) -> Option<Vec<u8>> {
        let young = self.without_oldest(|id, _| {
            self.nodes[id]
                .edited
                .is_none_or(|edited| edited < limits.oldest)
        });
        let bytes = young.encoded()?;
        if bytes.len() <= limits.bytes {
            return Some(bytes);
        }
        let sizes: Vec<usize> = young
            .nodes
            .iter()
            .map(|node| postcard::to_stdvec(&SavedNode::of(node)).map_or(0, |bytes| bytes.len()))
            .collect();
        let mut total = bytes.len();
        let small = young.without_oldest(|_, gone| {
            total -= gone.iter().map(|&id| sizes[id]).sum::<usize>();
            total > limits.bytes
        });
        small.encoded().filter(|bytes| bytes.len() <= limits.bytes)
    }

    /// The history `to_bytes` wrote, at the revision that was current; no
    /// edit merges into its revisions.
    ///
    /// # Errors
    ///
    /// `SavedError` when a revision does not fit its parent. That the
    /// texts belong together is not checked.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SavedError> {
        let saved: SavedHistory<'_> = postcard::from_bytes(bytes).map_err(SavedError::Format)?;
        let mut root = Node::root(saved.len);
        root.last_child = saved.last_child;
        let mut nodes = vec![Arc::new(root)];
        for node in saved.nodes {
            let node = node.node(&nodes).ok_or(SavedError::Revision(nodes.len()))?;
            nodes.push(Arc::new(node));
        }
        for (id, node) in nodes.iter().enumerate() {
            let own = |child: usize| child != 0 && nodes.get(child).is_some_and(|c| c.parent == id);
            if !node.last_child.is_none_or(own) {
                return Err(SavedError::Revision(id));
            }
        }
        if saved.current >= nodes.len() {
            return Err(SavedError::Revision(saved.current));
        }
        Ok(Self {
            nodes,
            current: saved.current,
            open: false,
            pause: DEFAULT_PAUSE,
            group: Group::Off,
        })
    }

    /// The length of the current revision's text in chars.
    #[must_use]
    pub fn len_chars(&self) -> usize {
        self.nodes[self.current].changes.len_after()
    }

    /// `None` with nothing but the root.
    fn encoded(&self) -> Option<Vec<u8>> {
        let (root, nodes) = self.nodes.split_first()?;
        if nodes.is_empty() {
            return None;
        }
        postcard::to_stdvec(&SavedHistory {
            len: root.changes.len_after(),
            last_child: root.last_child,
            current: self.current,
            nodes: nodes.iter().map(|node| SavedNode::of(node)).collect(),
        })
        .ok()
    }

    /// Drops the oldest revision while `goes` says so of it, given the
    /// revisions dropped since it was last asked.
    fn without_oldest(&self, mut goes: impl FnMut(usize, &[usize]) -> bool) -> Self {
        let count = self.nodes.len();
        let mut children = vec![Vec::new(); count];
        for (id, node) in self.nodes.iter().enumerate().skip(1) {
            children[node.parent].push(id);
        }
        let mut on_path = vec![false; count];
        let mut at = self.current;
        while at != 0 {
            on_path[at] = true;
            at = self.nodes[at].parent;
        }
        let mut kept = vec![true; count];
        let mut gone = Vec::new();
        let mut told = 0;
        let mut root = 0;
        for id in 1..count {
            if !kept[id] {
                continue;
            }
            if !goes(id, &gone[told..]) {
                break;
            }
            told = gone.len();
            let mut stack = if on_path[id] {
                let old = std::mem::replace(&mut root, id);
                kept[old] = false;
                gone.push(id);
                let mut others = std::mem::take(&mut children[old]);
                others.retain(|&child| child != id && kept[child]);
                others
            } else {
                vec![id]
            };
            while let Some(id) = stack.pop() {
                kept[id] = false;
                gone.push(id);
                stack.append(&mut children[id]);
            }
        }
        if gone.is_empty() {
            return self.clone();
        }
        self.only(root, &kept)
    }

    /// The `kept` revisions under a new root, the only one that may have
    /// lost children: any other with children gets its `last_child` anew.
    /// Depths stay as they were: reading the history back counts them anew.
    fn only(&self, root: usize, kept: &[bool]) -> Self {
        let mut ids = vec![None; self.nodes.len()];
        let mut nodes: Vec<Arc<Node>> = Vec::new();
        for (id, node) in self.nodes.iter().enumerate().filter(|&(id, _)| kept[id]) {
            ids[id] = Some(nodes.len());
            if id == root {
                nodes.push(Arc::new(Node::root(node.changes.len_after())));
                continue;
            }
            let parent = ids[node.parent].unwrap_or_default();
            nodes.push(Arc::new(Node {
                parent,
                ..Node::clone(node)
            }));
        }
        for id in 1..nodes.len() {
            let parent = nodes[id].parent;
            Arc::make_mut(&mut nodes[parent]).last_child = Some(id);
        }
        for (id, node) in self.nodes.iter().enumerate() {
            if let Some(new) = ids[id]
                && let Some(child) = node.last_child.and_then(|child| ids[child])
            {
                Arc::make_mut(&mut nodes[new]).last_child = Some(child);
            }
        }
        Self {
            nodes,
            current: ids[self.current].unwrap_or_default(),
            open: false,
            pause: self.pause,
            group: Group::Off,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::change::Edit;
    use crate::history::{EditTime, Revision};
    use crate::text::Rope;
    use crate::transaction::Transaction;

    const NO_LIMITS: Limits = Limits {
        bytes: usize::MAX,
        oldest: UNIX_EPOCH,
    };

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    /// Appends `text` as a revision made `seconds` after the epoch.
    fn append(history: &mut History, rope: &mut Rope, text: &str, seconds: u64) {
        let len = rope.len_chars();
        let changes = ChangeSet::from_edits(len, [Edit::insert(len, text)]).unwrap();
        let now = EditTime {
            instant: Instant::now(),
            clock: at(seconds),
        };
        history.seal();
        history
            .apply(
                &Transaction::new(changes),
                &Selection::point(len),
                rope,
                now,
            )
            .unwrap();
    }

    /// ```text
    /// "" ─ 1 a ─ 2 ab ─ 3 abc
    ///        │      └── 5 abe
    ///        └── 4 ad
    /// ```
    /// at 5, each made at its id in seconds.
    fn tree() -> (History, Rope) {
        let mut rope = Rope::new();
        let mut history = History::new(0);
        append(&mut history, &mut rope, "a", 1);
        append(&mut history, &mut rope, "b", 2);
        append(&mut history, &mut rope, "c", 3);
        history.jump_to(Revision::new(1), &mut rope).unwrap();
        append(&mut history, &mut rope, "d", 4);
        history.jump_to(Revision::new(2), &mut rope).unwrap();
        append(&mut history, &mut rope, "e", 5);
        assert_eq!(rope, "abe");
        (history, rope)
    }

    fn kept(history: &History, limits: Limits) -> Option<History> {
        let bytes = history.to_bytes(limits)?;
        assert!(bytes.len() <= limits.bytes);
        Some(History::from_bytes(&bytes).unwrap())
    }

    /// The text of every revision.
    fn texts(history: &History, rope: &Rope) -> Vec<String> {
        (0..history.revision_count())
            .map(|id| {
                let (mut history, mut rope) = (history.clone(), rope.clone());
                history.jump_to(Revision::new(id), &mut rope).unwrap();
                rope.to_string()
            })
            .collect()
    }

    fn young(oldest: u64) -> Limits {
        Limits {
            oldest: at(oldest),
            ..NO_LIMITS
        }
    }

    #[test]
    fn everything_comes_back() {
        let (history, rope) = tree();
        let back = kept(&history, NO_LIMITS).unwrap();
        assert_eq!(texts(&back, &rope), ["", "a", "ab", "abc", "ad", "abe"]);
        assert_eq!(back.current(), Revision::new(5));
        assert_eq!(back.len_chars(), 3);
        for id in 0..6 {
            let id = Revision::new(id);
            assert_eq!(back.edited_at(id), history.edited_at(id));
        }
        assert_eq!(kept(&back, NO_LIMITS), Some(back));
    }

    #[test]
    fn a_history_without_edits_is_nothing() {
        assert_eq!(History::new(3).to_bytes(NO_LIMITS), None);
    }

    #[test]
    fn no_edit_merges_into_an_earlier_run() {
        let mut rope = Rope::new();
        let mut history = History::new(0);
        append(&mut history, &mut rope, "a", 1);
        let mut back = kept(&history, NO_LIMITS).unwrap();
        let changes = ChangeSet::from_edits(1, [Edit::insert(1, "b")]).unwrap();
        let now = EditTime {
            instant: Instant::now(),
            clock: at(1),
        };
        back.apply(
            &Transaction::new(changes),
            &Selection::point(1),
            &mut rope,
            now,
        )
        .unwrap();
        assert_eq!(back.revision_count(), 3);
    }

    #[test]
    fn old_revisions_go_and_the_root_moves_up() {
        let (history, rope) = tree();
        let of = |oldest| kept(&history, young(oldest)).map(|kept| texts(&kept, &rope));
        assert_eq!(of(1).unwrap().len(), 6);
        assert_eq!(of(2).unwrap(), ["a", "ab", "abc", "ad", "abe"]);
        assert_eq!(of(3).unwrap(), ["ab", "abc", "abe"]);
        assert_eq!(of(4).unwrap(), ["ab", "abe"]);
        assert_eq!(of(5).unwrap(), ["ab", "abe"]);
        assert_eq!(of(6), None);
    }

    #[test]
    fn redo_goes_to_the_newest_child_left() {
        let mut rope = Rope::new();
        let mut history = History::new(0);
        append(&mut history, &mut rope, "a", 1);
        history.undo(&mut rope).unwrap();
        append(&mut history, &mut rope, "b", 2);
        history.jump_to(Revision::new(1), &mut rope).unwrap();
        history.undo(&mut rope).unwrap();
        let mut back = kept(&history, young(2)).unwrap();
        assert_eq!(back.revision_count(), 2);
        back.redo(&mut rope).unwrap();
        assert_eq!(rope, "b");
    }

    #[test]
    fn the_oldest_revisions_go_until_the_bytes_fit() {
        let mut rope = Rope::new();
        let mut history = History::new(0);
        for n in 1..=100 {
            append(&mut history, &mut rope, &"x".repeat(100), n);
        }
        let limits = |bytes| Limits { bytes, ..NO_LIMITS };
        let all = history.to_bytes(NO_LIMITS).unwrap().len();
        assert_eq!(history.to_bytes(limits(all)).unwrap().len(), all);
        let half = kept(&history, limits(all / 2)).unwrap();
        assert!((40..=50).contains(&half.revision_count()));
        assert_eq!(half.edited_at(half.current()), Some(at(100)));
        let (mut undone, mut text) = (half.clone(), rope.clone());
        undone.undo(&mut text).unwrap();
        assert_eq!(text.len_chars(), 9_900);
        assert_eq!(history.to_bytes(limits(10)), None);
    }

    #[test]
    fn revisions_that_just_fit_stay() {
        let mut rope = Rope::new();
        let mut history = History::new(0);
        for n in 1..=100 {
            append(&mut history, &mut rope, &"x".repeat(100), n);
        }
        let all = history.to_bytes(NO_LIMITS).unwrap().len();
        let oldest = postcard::to_stdvec(&SavedNode::of(&history.nodes[1])).unwrap();
        let count = |bytes| {
            let limits = Limits { bytes, ..NO_LIMITS };
            kept(&history, limits).unwrap().revision_count()
        };
        assert_eq!(count(all - oldest.len()), 100);
        assert_eq!(count(all - oldest.len() - 1), 99);
    }

    #[test]
    fn a_long_history_is_cut_quickly() {
        let mut rope = Rope::new();
        let mut history = History::new(0);
        for n in 0..20_000 {
            append(&mut history, &mut rope, "x", n);
        }
        let cut = kept(&history, young(19_000)).unwrap();
        assert_eq!(cut.revision_count(), 1_001);
    }

    fn node(parent: usize, changes: Vec<SavedOp<'_>>) -> SavedNode<'_> {
        let point = || SavedSelection {
            ranges: vec![(0, 0)],
            primary: 0,
        };
        SavedNode {
            parent,
            last_child: None,
            changes,
            inverse: vec![SavedOp::Delete(1)],
            before: point(),
            after: point(),
            edited: 0,
        }
    }

    fn read(saved: &SavedHistory<'_>) -> Result<History, SavedError> {
        History::from_bytes(&postcard::to_stdvec(saved).unwrap())
    }

    fn one(node: SavedNode<'_>) -> SavedHistory<'_> {
        SavedHistory {
            len: 0,
            last_child: Some(1),
            current: 1,
            nodes: vec![node],
        }
    }

    #[test]
    fn revisions_that_do_not_fit_are_refused() {
        let insert = || vec![SavedOp::Insert("a")];
        assert!(read(&one(node(0, insert()))).is_ok());
        let bad = |change: fn(&mut SavedHistory<'_>)| {
            let mut saved = one(node(0, insert()));
            change(&mut saved);
            read(&saved).err()
        };
        let first = Some(SavedError::Revision(1));
        assert_eq!(bad(|s| s.nodes[0].parent = 1), first);
        assert_eq!(bad(|s| s.len = 1), first);
        assert_eq!(bad(|s| s.nodes[0].inverse.clear()), first);
        assert_eq!(bad(|s| s.nodes[0].before.ranges[0].1 = 1), first);
        assert_eq!(bad(|s| s.nodes[0].after.ranges[0].0 = 2), first);
        assert_eq!(bad(|s| s.nodes[0].after.primary = 1), first);
        assert_eq!(bad(|s| s.nodes[0].after.ranges.clear()), first);
        assert_eq!(
            bad(|s| s.nodes[0].changes = vec![SavedOp::Delete(usize::MAX), SavedOp::Delete(1)]),
            first
        );
        assert_eq!(bad(|s| s.nodes[0].last_child = Some(1)), first);
        assert_eq!(
            bad(|s| s.last_child = Some(0)),
            Some(SavedError::Revision(0))
        );
        assert_eq!(
            bad(|s| s.last_child = Some(2)),
            Some(SavedError::Revision(0))
        );
        assert_eq!(bad(|s| s.current = 2), Some(SavedError::Revision(2)));
    }

    #[test]
    fn bytes_cut_short_are_refused() {
        let (history, _) = tree();
        let bytes = history.to_bytes(NO_LIMITS).unwrap();
        for len in 0..bytes.len() {
            assert!(History::from_bytes(&bytes[..len]).is_err(), "{len}");
        }
    }

    #[test]
    fn errors_say_what_is_wrong() {
        let revision = SavedError::Revision(3);
        assert_eq!(revision.to_string(), "revision 3 does not fit the history");
        assert!(revision.source().is_none());
        let format = History::from_bytes(&[]).unwrap_err();
        assert_ne!(format.to_string(), "");
        assert!(format.source().is_some());
    }
}
