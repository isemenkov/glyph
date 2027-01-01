use std::collections::BTreeMap;

use crate::view::ViewId;

/// The smallest text a split or a resize may leave a view, in rows and
/// columns.
pub(crate) const MIN_SPLIT_ROWS: u16 = 2;
pub(crate) const MIN_SPLIT_COLUMNS: u16 = 10;

/// The most the weights of one split add up to, give or take one per
/// child: past any window's pixels, so sizes set by hand are kept exactly.
const MAX_WEIGHT: u64 = 1 << 20;

/// How a split lays out its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    /// Side by side, a line between them.
    Vertical,
    /// One above the other.
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Left,
    Down,
    Up,
    Right,
}

/// A rectangle in whole units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    #[must_use]
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    const fn right(self) -> u32 {
        self.x + self.width
    }

    const fn bottom(self) -> u32 {
        self.y + self.height
    }

    /// Its start and length along the children of an `axis` split.
    const fn along(self, axis: Axis) -> (u32, u32) {
        match axis {
            Axis::Vertical => (self.x, self.width),
            Axis::Horizontal => (self.y, self.height),
        }
    }

    /// As `self` with its start and length along `axis` replaced.
    const fn with(self, axis: Axis, start: u32, length: u32) -> Self {
        match axis {
            Axis::Vertical => Self::new(start, self.y, length, self.height),
            Axis::Horizontal => Self::new(self.x, start, self.width, length),
        }
    }
}

/// The space left between side-by-side (`vertical`) and between stacked
/// (`horizontal`) siblings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Gaps {
    pub vertical: u32,
    pub horizontal: u32,
}

impl Gaps {
    /// The gap between `n` siblings `length` long together; 0 when the
    /// gaps do not fit.
    fn between(self, axis: Axis, n: u32, length: u32) -> u32 {
        let gap = match axis {
            Axis::Vertical => self.vertical,
            Axis::Horizontal => self.horizontal,
        };
        if gap.saturating_mul(n.saturating_sub(1)) > length {
            0
        } else {
            gap
        }
    }
}

/// What the last frame laid the views out in, in the units of `Area`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutRoom {
    pub area: Area,
    pub gaps: Gaps,
    /// The width of a text column and the height of a row.
    pub cell: (f32, f32),
    /// The width and height each view spends around its text.
    pub chrome: BTreeMap<ViewId, (u32, u32)>,
}

impl LayoutRoom {
    /// `cells` columns (`Vertical`) or rows (`Horizontal`) in units.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn units(&self, axis: Axis, cells: u16) -> i64 {
        let cell = match axis {
            Axis::Vertical => self.cell.0,
            Axis::Horizontal => self.cell.1,
        };
        (f32::from(cells) * cell).round() as i64
    }

    /// The least length of `view` along `axis` that leaves its text the
    /// smallest size.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn least(&self, view: ViewId, axis: Axis) -> u32 {
        let (width, height) = self.chrome.get(&view).copied().unwrap_or_default();
        let (chrome, cells, cell) = match axis {
            Axis::Vertical => (width, MIN_SPLIT_COLUMNS, self.cell.0),
            Axis::Horizontal => (height, MIN_SPLIT_ROWS, self.cell.1),
        };
        chrome.saturating_add((f32::from(cells) * cell).ceil() as u32)
    }
}

/// The line between two siblings of a split: the last view before it and
/// the first after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ViewEdge {
    before: ViewId,
    after: ViewId,
}

/// The side of the square `candidates` lays the tree out in.
const UNIT: u32 = 65_536;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    View(ViewId),
    Pair(Pair),
    Split { axis: Axis, children: Vec<Part> },
}

/// Two views, one above the other, that are one item of the layout: they
/// close, move, split off and get their size together. Only the share of
/// each within the pair is their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pair {
    pub(crate) upper: ViewId,
    pub(crate) lower: ViewId,
    /// As the weights of a split, the upper one's first.
    shares: [u32; 2],
}

impl Pair {
    pub(crate) const fn contains(self, view: ViewId) -> bool {
        self.upper.0 == view.0 || self.lower.0 == view.0
    }

    pub(crate) const fn views(self) -> [ViewId; 2] {
        [self.upper, self.lower]
    }
}

/// A child of a split and its share of the space: `weight` of the sum of
/// its siblings' and its own, never 0.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Part {
    node: Node,
    weight: u32,
}

impl Part {
    const fn view(view: ViewId, weight: u32) -> Self {
        Self {
            node: Node::View(view),
            weight,
        }
    }
}

/// A layout's tree with anything at its leaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shape<T> {
    Leaf(T),
    /// The children with their weights.
    Split(Axis, Vec<(u32, Self)>),
}

/// The views of the window as a tree of splits, children sharing their
/// parent's space by weight.
///
/// Every view is a leaf once, alone or as a part of a pair; a split has at
/// least two children and none of them is a split of its own axis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    root: Node,
}

impl Layout {
    pub(crate) const fn new(view: ViewId) -> Self {
        Self {
            root: Node::View(view),
        }
    }

    pub(crate) fn shape(&self) -> Shape<ViewId> {
        shape_of(&self.root)
    }

    /// The layout of `shape` with the invariants restored: splits without
    /// leaves dropped, one-child splits replaced by their child, splits
    /// merged into a parent of their axis. `None` without a leaf or with a
    /// view on two leaves.
    pub(crate) fn from_shape(shape: Shape<ViewId>) -> Option<Self> {
        let mut root = node_of(shape)?;
        normalize(&mut root);
        let layout = Self { root };
        let mut leaves = layout.leaves();
        leaves.sort_unstable();
        let count = leaves.len();
        leaves.dedup();
        (leaves.len() == count).then_some(layout)
    }

    /// In order: left to right, top to bottom within each split.
    #[must_use]
    pub fn leaves(&self) -> Vec<ViewId> {
        let mut leaves = Vec::new();
        collect(&self.root, &mut leaves);
        leaves
    }

    #[must_use]
    pub fn contains(&self, view: ViewId) -> bool {
        self.leaves().contains(&view)
    }

    /// How many items share the window, a pair being one.
    pub(crate) fn count(&self) -> usize {
        count(&self.root)
    }

    /// The pair `view` is a part of.
    pub(crate) fn pair_of(&self, view: ViewId) -> Option<Pair> {
        pairs(&self.root).find(|pair| pair.contains(view))
    }

    /// The first pair in leaf order.
    pub(crate) fn pair(&self) -> Option<Pair> {
        pairs(&self.root).next()
    }

    /// Makes a pair of `at` and `new` below it, half the space each. False
    /// when `at` is not a leaf or in a pair already.
    pub(crate) fn pair_below(&mut self, at: ViewId, new: ViewId) -> bool {
        let node = leaf_mut(&mut self.root, at);
        let Some(node @ Node::View(_)) = node else {
            return false;
        };
        *node = Node::Pair(Pair {
            upper: at,
            lower: new,
            shares: [1, 1],
        });
        true
    }

    /// Gives the parts of `view`'s pair the shares those of `like` have.
    pub(crate) fn share_as(&mut self, view: ViewId, like: Pair) {
        if let Some(Node::Pair(pair)) = leaf_mut(&mut self.root, view) {
            pair.shares = like.shares;
        }
    }

    /// Leaves the upper view of `view`'s pair its whole space and returns
    /// the lower one, which is gone. `None` when `view` is in no pair.
    pub(crate) fn unpair(&mut self, view: ViewId) -> Option<ViewId> {
        let node = leaf_mut(&mut self.root, view)?;
        let Node::Pair(pair) = *node else {
            return None;
        };
        *node = Node::View(pair.upper);
        Some(pair.lower)
    }

    /// Puts `new` right of (`Vertical`) or below (`Horizontal`) `at`, or
    /// the pair it is in: as its next sibling in a split of that axis, else
    /// in a new split with it. Siblings of one size stay so with `new`; once
    /// they differ, `new` takes half of `at`. False when `at` is not a leaf.
    pub(crate) fn split(&mut self, at: ViewId, new: ViewId, axis: Axis) -> bool {
        split_in(&mut self.root, at, new, axis, 1)
    }

    /// Puts `new` left of `at`, sized as `split` sizes them.
    pub(crate) fn split_before(&mut self, at: ViewId, new: ViewId) -> bool {
        split_in(&mut self.root, at, new, Axis::Vertical, 0)
    }

    /// Drops `view`'s leaf, or the pair it is in, and returns the view that
    /// takes its space: the last leaf of the sibling before it, else the
    /// first of the one after. Siblings of one size share the space instead.
    /// `None`, and no change, when `view` is not a leaf or nothing else is
    /// there.
    pub(crate) fn remove(&mut self, view: ViewId) -> Option<ViewId> {
        let heir = remove_in(&mut self.root, view)?;
        normalize(&mut self.root);
        Some(heir)
    }

    /// Each leaf's part of `area` in leaf order. Siblings share their
    /// parent's length less the gaps between them by weight in whole units, the
    /// remainder one unit each to the first; gaps that do not fit are 0.
    #[must_use]
    pub fn areas(&self, area: Area, gaps: Gaps) -> Vec<(ViewId, Area)> {
        let mut out = Vec::new();
        areas_in(&self.root, area, gaps, &mut out);
        out
    }

    /// The line between each two siblings in `area`: `Vertical` for one
    /// between views side by side. Its area is the gap's, 0 wide or high
    /// without a gap.
    #[must_use]
    pub fn edges(&self, area: Area, gaps: Gaps) -> Vec<(ViewEdge, Axis, Area)> {
        let mut out = Vec::new();
        edges_in(&self.root, area, gaps, &mut out);
        out
    }

    /// Whether `at`'s siblings differ in size, so that a split of `at`
    /// along `axis` halves it.
    pub(crate) fn halves(&self, at: ViewId, axis: Axis) -> bool {
        let Some(path) = path_to(&self.root, at) else {
            return false;
        };
        let mut node = &self.root;
        let mut halves = false;
        for &i in &path {
            let Node::Split {
                axis: own,
                children,
            } = node
            else {
                break;
            };
            halves = *own == axis && !even(children);
            node = &children[i].node;
        }
        halves
    }

    /// Makes `view`, or the part of the nearest split or pair along `axis` it
    /// is in, `by` units longer (shorter below 0) at the cost of the sibling
    /// after it, of the one before for the last. It stops where a view
    /// would get too small. False when nothing changed.
    pub(crate) fn resize(&mut self, view: ViewId, axis: Axis, by: i64, room: &LayoutRoom) -> bool {
        let Some(path) = path_into(&self.root, view) else {
            return false;
        };
        let mut node = &self.root;
        let mut found = None;
        for (depth, &i) in path.iter().enumerate() {
            match node {
                Node::View(_) => break,
                Node::Pair(_) => {
                    if axis == Axis::Horizontal {
                        found = Some((depth, i, i == 1));
                    }
                    break;
                }
                Node::Split {
                    axis: own,
                    children,
                } => {
                    if *own == axis {
                        found = Some((depth, i, i + 1 == children.len()));
                    }
                    node = &children[i].node;
                }
            }
        }
        match found {
            Some((depth, i, true)) => {
                self.shift(&path[..depth], i - 1, room, |_| by.saturating_neg())
            }
            Some((depth, i, false)) => self.shift(&path[..depth], i, room, |_| by),
            None => false,
        }
    }

    /// Moves `edge` to start at `to` along its axis, stopping where a view
    /// would get too small. False when nothing changed or `edge` is gone.
    pub(crate) fn move_edge(&mut self, edge: ViewEdge, to: i64, room: &LayoutRoom) -> bool {
        let (Some(before), Some(after)) = (
            path_into(&self.root, edge.before),
            path_into(&self.root, edge.after),
        ) else {
            return false;
        };
        let depth = before
            .iter()
            .zip(&after)
            .take_while(|(a, b)| a == b)
            .count();
        let (Some(&i), Some(&next)) = (before.get(depth), after.get(depth)) else {
            return false;
        };
        next == i + 1 && self.shift(&before[..depth], i, room, |at| to - i64::from(at))
    }

    /// Moves the line after child `i` of the split or pair at `path` by what
    /// `by` says for its place.
    fn shift(
        &mut self,
        path: &[usize],
        i: usize,
        room: &LayoutRoom,
        by: impl FnOnce(u32) -> i64,
    ) -> bool {
        let mut node = &mut self.root;
        let mut area = room.area;
        for &step in path {
            let Node::Split { axis, children } = node else {
                return false;
            };
            area = parts(*axis, &weights(children), area, room.gaps)[step];
            node = &mut children[step].node;
        }
        let (axis, shares, leasts) = match node {
            Node::View(_) => return false,
            Node::Pair(pair) => (
                Axis::Horizontal,
                pair.shares.to_vec(),
                pair.views()
                    .map(|view| room.least(view, Axis::Horizontal))
                    .to_vec(),
            ),
            Node::Split { axis, children } => (
                *axis,
                weights(children),
                children
                    .iter()
                    .map(|part| least(&part.node, *axis, room))
                    .collect(),
            ),
        };
        let places: Vec<(u32, u32)> = parts(axis, &shares, area, room.gaps)
            .into_iter()
            .map(|part| part.along(axis))
            .collect();
        let slack = |n: usize| i64::from(places[n].1.saturating_sub(leasts[n]));
        let by = by(places[i].0 + places[i].1).clamp(-slack(i), slack(i + 1));
        if by == 0 || places.iter().any(|&(_, size)| size == 0) {
            return false;
        }
        let sizes = places
            .iter()
            .enumerate()
            .map(|(n, &(_, size))| {
                let size = i64::from(size);
                let size = if n == i {
                    size + by
                } else if n == i + 1 {
                    size - by
                } else {
                    size
                };
                size.unsigned_abs()
            })
            .collect();
        match node {
            Node::View(_) => {}
            Node::Pair(pair) => {
                for (share, weight) in pair.shares.iter_mut().zip(lowest_terms(sizes)) {
                    *share = weight;
                }
            }
            Node::Split { children, .. } => weigh(children, sizes),
        }
        true
    }

    /// Gives siblings one size everywhere; the shares within a pair stay.
    pub(crate) fn equalize(&mut self) {
        equalize(&mut self.root);
    }

    /// Takes `view`, with the pair it is in, out of its place and puts it
    /// along the whole edge of the window towards `direction`, with the size of the average part
    /// there; one already along the whole window keeps its size. False
    /// when it is there already or nothing else is there.
    pub(crate) fn move_to_edge(&mut self, view: ViewId, direction: Direction) -> bool {
        let (axis, first) = match direction {
            Direction::Left => (Axis::Vertical, true),
            Direction::Right => (Axis::Vertical, false),
            Direction::Up => (Axis::Horizontal, true),
            Direction::Down => (Axis::Horizontal, false),
        };
        let Some(path) = path_to(&self.root, view) else {
            return false;
        };
        if let (
            &[at],
            Node::Split {
                axis: own,
                children,
            },
        ) = (path.as_slice(), &mut self.root)
            && *own == axis
        {
            let to = if first { 0 } else { children.len() - 1 };
            if at == to {
                return false;
            }
            let part = children.remove(at);
            children.insert(to, part);
            return true;
        }
        let Some(node) = leaf_mut(&mut self.root, view).cloned() else {
            return false;
        };
        if self.remove(view).is_none() {
            return false;
        }
        let moved = Part { node, weight: 1 };
        match &mut self.root {
            Node::Split {
                axis: own,
                children,
            } if *own == axis => {
                let n = children.len() as u64;
                let total = total(children);
                let mut weights: Vec<u64> = children
                    .iter()
                    .map(|part| u64::from(part.weight) * n)
                    .collect();
                let to = if first { 0 } else { children.len() };
                weights.insert(to, total);
                children.insert(to, moved);
                weigh(children, weights);
            }
            root => {
                let rest = Part {
                    node: std::mem::replace(root, Node::View(view)),
                    weight: 1,
                };
                *root = Node::Split {
                    axis,
                    children: if first {
                        vec![moved, rest]
                    } else {
                        vec![rest, moved]
                    },
                };
            }
        }
        true
    }

    /// The views whose area starts where `view`'s ends towards
    /// `direction` and overlaps it across, with the overlap, in leaf
    /// order.
    #[must_use]
    pub fn candidates(&self, view: ViewId, direction: Direction) -> Vec<(ViewId, u32)> {
        let areas = self.areas(Area::new(0, 0, UNIT, UNIT), Gaps::default());
        let Some(&(_, from)) = areas.iter().find(|(id, _)| *id == view) else {
            return Vec::new();
        };
        areas
            .iter()
            .filter(|(id, _)| *id != view)
            .filter_map(|&(id, to)| {
                let touches = match direction {
                    Direction::Left => to.right() == from.x,
                    Direction::Right => to.x == from.right(),
                    Direction::Up => to.bottom() == from.y,
                    Direction::Down => to.y == from.bottom(),
                };
                let overlap = match direction {
                    Direction::Left | Direction::Right => {
                        overlap((from.y, from.bottom()), (to.y, to.bottom()))
                    }
                    Direction::Up | Direction::Down => {
                        overlap((from.x, from.right()), (to.x, to.right()))
                    }
                };
                (touches && overlap > 0).then_some((id, overlap))
            })
            .collect()
    }

    /// The views touching the window's edge towards `direction`, in leaf
    /// order.
    #[must_use]
    pub fn on_edge(&self, direction: Direction) -> Vec<ViewId> {
        self.areas(Area::new(0, 0, UNIT, UNIT), Gaps::default())
            .into_iter()
            .filter(|(_, area)| match direction {
                Direction::Left => area.x == 0,
                Direction::Right => area.right() == UNIT,
                Direction::Up => area.y == 0,
                Direction::Down => area.bottom() == UNIT,
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// The leaf after `view`, the first after the last.
    #[must_use]
    pub fn next(&self, view: ViewId) -> Option<ViewId> {
        let leaves = self.leaves();
        let at = leaves.iter().position(|&id| id == view)?;
        Some(leaves[(at + 1) % leaves.len()])
    }
}

fn shape_of(node: &Node) -> Shape<ViewId> {
    match node {
        Node::View(view) => Shape::Leaf(*view),
        Node::Pair(pair) => {
            let parts = pair.shares.into_iter().zip(pair.views().map(Shape::Leaf));
            Shape::Split(Axis::Horizontal, parts.collect())
        }
        Node::Split { axis, children } => {
            let children = children
                .iter()
                .map(|part| (part.weight, shape_of(&part.node)));
            Shape::Split(*axis, children.collect())
        }
    }
}

fn node_of(shape: Shape<ViewId>) -> Option<Node> {
    match shape {
        Shape::Leaf(view) => Some(Node::View(view)),
        Shape::Split(axis, children) => {
            let mut children: Vec<Part> = children
                .into_iter()
                .filter_map(|(weight, child)| {
                    let node = node_of(child)?;
                    Some(Part { node, weight })
                })
                .collect();
            let weights = children.iter().map(|part| u64::from(part.weight)).collect();
            weigh(&mut children, weights);
            (!children.is_empty()).then_some(Node::Split { axis, children })
        }
    }
}

/// Gives `children` the weights in `weights`, as `lowest_terms` has them.
fn weigh(children: &mut [Part], weights: Vec<u64>) {
    for (part, weight) in children.iter_mut().zip(lowest_terms(weights)) {
        part.weight = weight;
    }
}

/// `weights` brought down to lowest terms and under `MAX_WEIGHT`, none 0.
fn lowest_terms(weights: Vec<u64>) -> impl Iterator<Item = u32> {
    const fn gcd(a: u64, b: u64) -> u64 {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    let common = weights.iter().copied().fold(0, gcd).max(1);
    let total = weights.iter().sum::<u64>() / common;
    weights.into_iter().map(move |weight| {
        let mut weight = weight / common;
        if total > MAX_WEIGHT {
            weight = weight * MAX_WEIGHT / total;
        }
        u32::try_from(weight).unwrap_or(u32::MAX).max(1)
    })
}

fn weights(children: &[Part]) -> Vec<u32> {
    children.iter().map(|part| part.weight).collect()
}

fn total(children: &[Part]) -> u64 {
    children.iter().map(|part| u64::from(part.weight)).sum()
}

/// Whether every child has the same size.
fn even(children: &[Part]) -> bool {
    children
        .windows(2)
        .all(|two| two[0].weight == two[1].weight)
}

fn equalize(node: &mut Node) {
    if let Node::Split { children, .. } = node {
        for part in children {
            part.weight = 1;
            equalize(&mut part.node);
        }
    }
}

fn count(node: &Node) -> usize {
    match node {
        Node::View(_) | Node::Pair(_) => 1,
        Node::Split { children, .. } => children.iter().map(|part| count(&part.node)).sum(),
    }
}

fn pairs(node: &Node) -> Box<dyn Iterator<Item = Pair> + '_> {
    match node {
        Node::View(_) => Box::new(std::iter::empty()),
        Node::Pair(pair) => Box::new(std::iter::once(*pair)),
        Node::Split { children, .. } => {
            Box::new(children.iter().flat_map(|part| pairs(&part.node)))
        }
    }
}

/// The leaf of `view`, or the pair it is in.
fn leaf_mut(node: &mut Node, view: ViewId) -> Option<&mut Node> {
    match node {
        Node::Split { children, .. } => children
            .iter_mut()
            .find_map(|part| leaf_mut(&mut part.node, view)),
        leaf => is_leaf(leaf, view).then_some(leaf),
    }
}

/// The child indices from `node` down to `view`'s leaf, or the pair it is
/// in.
fn path_to(node: &Node, view: ViewId) -> Option<Vec<usize>> {
    match node {
        Node::View(_) | Node::Pair(_) => is_leaf(node, view).then(Vec::new),
        Node::Split { children, .. } => children.iter().enumerate().find_map(|(i, part)| {
            let mut path = path_to(&part.node, view)?;
            path.insert(0, i);
            Some(path)
        }),
    }
}

/// As `path_to`, and then the view's place in its pair.
fn path_into(node: &Node, view: ViewId) -> Option<Vec<usize>> {
    let mut path = path_to(node, view)?;
    if let Some(pair) = pairs(node).find(|pair| pair.contains(view)) {
        path.push(usize::from(pair.lower == view));
    }
    Some(path)
}

/// The least length of `node` along `axis` that leaves every view in it
/// big enough when its splits share it by weight.
fn least(node: &Node, axis: Axis, room: &LayoutRoom) -> u32 {
    let (own, parts): (Axis, Vec<(u32, u32)>) = match node {
        Node::View(view) => return room.least(*view, axis),
        Node::Pair(pair) => {
            let leasts = pair.views().map(|view| room.least(view, axis));
            (
                Axis::Horizontal,
                pair.shares.into_iter().zip(leasts).collect(),
            )
        }
        Node::Split {
            axis: own,
            children,
        } => {
            let parts = children
                .iter()
                .map(|part| (part.weight, least(&part.node, axis, room)));
            (*own, parts.collect())
        }
    };
    if own != axis {
        return parts.iter().map(|&(_, least)| least).max().unwrap_or(0);
    }
    let total: u64 = parts.iter().map(|&(weight, _)| u64::from(weight)).sum();
    let shared = parts
        .iter()
        .map(|&(weight, least)| (u64::from(least) * total).div_ceil(u64::from(weight)))
        .max()
        .unwrap_or(0);
    let n = u32::try_from(parts.len()).unwrap_or(u32::MAX);
    let gaps = room.gaps.between(axis, n, u32::MAX).saturating_mul(n - 1);
    u32::try_from(shared)
        .unwrap_or(u32::MAX)
        .saturating_add(gaps)
}

fn overlap((a1, a2): (u32, u32), (b1, b2): (u32, u32)) -> u32 {
    a2.min(b2).saturating_sub(a1.max(b1))
}

fn collect(node: &Node, leaves: &mut Vec<ViewId>) {
    match node {
        Node::View(view) => leaves.push(*view),
        Node::Pair(pair) => leaves.extend(pair.views()),
        Node::Split { children, .. } => {
            for part in children {
                collect(&part.node, leaves);
            }
        }
    }
}

fn first_leaf(node: &Node) -> ViewId {
    match node {
        Node::View(view) => *view,
        Node::Pair(pair) => pair.upper,
        Node::Split { children, .. } => first_leaf(&children[0].node),
    }
}

fn last_leaf(node: &Node) -> ViewId {
    match node {
        Node::View(view) => *view,
        Node::Pair(pair) => pair.lower,
        Node::Split { children, .. } => last_leaf(&children[children.len() - 1].node),
    }
}

/// Whether `node` is the leaf of `view` or the pair it is in.
fn is_leaf(node: &Node, view: ViewId) -> bool {
    match node {
        Node::View(id) => *id == view,
        Node::Pair(pair) => pair.contains(view),
        Node::Split { .. } => false,
    }
}

/// Puts `new` `after` places after the start of `at`: 0 before it, 1 after
/// it.
fn split_in(node: &mut Node, at: ViewId, new: ViewId, axis: Axis, after: usize) -> bool {
    match node {
        Node::View(_) | Node::Pair(_) => {
            if !is_leaf(node, at) {
                return false;
            }
            let old = Part {
                node: std::mem::replace(node, Node::View(new)),
                weight: 1,
            };
            let mut children = vec![old];
            children.insert(after, Part::view(new, 1));
            *node = Node::Split { axis, children };
            true
        }
        Node::Split {
            axis: own,
            children,
        } => {
            if *own == axis
                && let Some(i) = children.iter().position(|part| is_leaf(&part.node, at))
            {
                let weight = children[i].weight;
                if even(children) {
                    children.insert(i + after, Part::view(new, weight));
                } else {
                    let mut weights: Vec<u64> = children
                        .iter()
                        .map(|part| u64::from(part.weight) * 2)
                        .collect();
                    weights[i] = u64::from(weight);
                    weights.insert(i + 1, u64::from(weight));
                    children.insert(i + after, Part::view(new, weight));
                    weigh(children, weights);
                }
                return true;
            }
            children
                .iter_mut()
                .any(|part| split_in(&mut part.node, at, new, axis, after))
        }
    }
}

fn remove_in(node: &mut Node, view: ViewId) -> Option<ViewId> {
    let Node::Split { children, .. } = node else {
        return None;
    };
    if let Some(i) = children.iter().position(|part| is_leaf(&part.node, view)) {
        let shared = even(children);
        let weight = children.remove(i).weight;
        let heir = &mut children[i.saturating_sub(1)];
        if !shared {
            heir.weight += weight;
        }
        return Some(if i > 0 {
            last_leaf(&heir.node)
        } else {
            first_leaf(&heir.node)
        });
    }
    children
        .iter_mut()
        .find_map(|part| remove_in(&mut part.node, view))
}

/// Replaces one-child splits by their child and merges splits into a
/// parent of their axis, each view keeping its size; all of one size
/// when the siblings on both levels were.
fn normalize(node: &mut Node) {
    let Node::Split { axis, children } = node else {
        return;
    };
    let axis = *axis;
    for part in children.iter_mut() {
        normalize(&mut part.node);
    }
    let mut i = 0;
    while i < children.len() {
        let weight = u64::from(children[i].weight);
        let shared = even(children);
        let grand = match &mut children[i].node {
            Node::Split {
                axis: inner,
                children: grand,
            } if *inner == axis => std::mem::take(grand),
            _ => {
                i += 1;
                continue;
            }
        };
        let count = grand.len();
        let weights = if shared && even(&grand) {
            vec![1; children.len() - 1 + count]
        } else {
            let whole = total(&grand);
            let scaled = |part: &Part| u64::from(part.weight) * whole;
            children[..i]
                .iter()
                .map(scaled)
                .chain(grand.iter().map(|part| u64::from(part.weight) * weight))
                .chain(children[i + 1..].iter().map(scaled))
                .collect()
        };
        children.splice(i..=i, grand);
        weigh(children, weights);
        i += count;
    }
    if children.len() == 1
        && let Some(only) = children.pop()
    {
        *node = only.node;
    }
}

/// The part of `area` of each of the children with these weights.
fn parts(axis: Axis, weights: &[u32], area: Area, gaps: Gaps) -> Vec<Area> {
    let (mut at, length) = area.along(axis);
    let n = u32::try_from(weights.len()).unwrap_or(u32::MAX);
    let gap = gaps.between(axis, n, length);
    let room = length - gap * (n - 1);
    let total: u64 = weights.iter().copied().map(u64::from).sum();
    let share = |weight: &u32| {
        let share = u64::from(room) * u64::from(*weight) / total;
        u32::try_from(share).unwrap_or(room)
    };
    let extra = room - weights.iter().map(share).sum::<u32>();
    (0..n)
        .zip(weights)
        .map(|(i, weight)| {
            let size = share(weight) + u32::from(i < extra);
            let place = area.with(axis, at, size);
            at += size + gap;
            place
        })
        .collect()
}

fn areas_in(node: &Node, area: Area, gaps: Gaps, out: &mut Vec<(ViewId, Area)>) {
    match node {
        Node::View(view) => out.push((*view, area)),
        Node::Pair(pair) => {
            let places = parts(Axis::Horizontal, &pair.shares, area, gaps);
            out.extend(pair.views().into_iter().zip(places));
        }
        Node::Split { axis, children } => {
            let places = parts(*axis, &weights(children), area, gaps);
            for (part, place) in children.iter().zip(places) {
                areas_in(&part.node, place, gaps, out);
            }
        }
    }
}

fn edges_in(node: &Node, area: Area, gaps: Gaps, out: &mut Vec<(ViewEdge, Axis, Area)>) {
    let mut push = |before, after, axis: Axis, two: &[Area]| {
        let (start, length) = two[0].along(axis);
        let end = start + length;
        let gap = two[1].along(axis).0 - end;
        let edge = ViewEdge { before, after };
        out.push((edge, axis, area.with(axis, end, gap)));
    };
    match node {
        Node::View(_) => {}
        Node::Pair(pair) => {
            let axis = Axis::Horizontal;
            let places = parts(axis, &pair.shares, area, gaps);
            push(pair.upper, pair.lower, axis, &places);
        }
        Node::Split { axis, children } => {
            let places = parts(*axis, &weights(children), area, gaps);
            for (two, place) in children.windows(2).zip(places.windows(2)) {
                let (before, after) = (last_leaf(&two[0].node), first_leaf(&two[1].node));
                push(before, after, *axis, place);
            }
            for (part, place) in children.iter().zip(places) {
                edges_in(&part.node, place, gaps, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use proptest::prelude::*;

    use super::*;

    const fn v(n: u32) -> ViewId {
        ViewId(n)
    }

    fn leaf(n: u32) -> Node {
        Node::View(v(n))
    }

    fn split(axis: Axis, children: Vec<Node>) -> Node {
        let children = children.into_iter().map(|node| (1, node)).collect();
        weighted(axis, children)
    }

    fn weighted(axis: Axis, children: Vec<(u32, Node)>) -> Node {
        let children = children
            .into_iter()
            .map(|(weight, node)| Part { node, weight })
            .collect();
        Node::Split { axis, children }
    }

    /// 100 by 100 units, a gap of 1 between columns, cells of 1 by 1.
    fn room() -> LayoutRoom {
        LayoutRoom {
            area: Area::new(0, 0, 100, 100),
            gaps: Gaps {
                vertical: 1,
                horizontal: 0,
            },
            cell: (1.0, 1.0),
            chrome: BTreeMap::new(),
        }
    }

    fn widths(layout: &Layout) -> Vec<u32> {
        let room = room();
        let areas = layout.areas(room.area, room.gaps);
        areas.iter().map(|(_, area)| area.width).collect()
    }

    fn heights(layout: &Layout) -> Vec<u32> {
        let room = room();
        let areas = layout.areas(room.area, room.gaps);
        areas.iter().map(|(_, area)| area.height).collect()
    }

    fn build(splits: &[(u32, u32, Axis)]) -> Layout {
        let mut layout = Layout::new(v(0));
        for &(at, new, axis) in splits {
            assert!(layout.split(v(at), v(new), axis), "{at} not a leaf");
        }
        layout
    }

    use Axis::{Horizontal as H, Vertical as V};

    #[test]
    fn units_are_cells_times_their_size() {
        let room = LayoutRoom {
            cell: (8.0, 16.0),
            ..room()
        };
        assert_eq!(room.units(V, 10), 80);
        assert_eq!(room.units(H, 3), 48);
    }

    #[test]
    fn gaps_that_take_the_whole_length_are_kept() {
        let gaps = Gaps {
            vertical: 5,
            horizontal: 0,
        };
        assert_eq!(gaps.between(V, 3, 10), 5);
        assert_eq!(gaps.between(V, 3, 9), 0);
    }

    #[test]
    fn the_least_length_counts_cells_and_the_gaps_between_views() {
        let wide = LayoutRoom {
            cell: (8.0, 16.0),
            chrome: BTreeMap::from([(v(0), (3, 5))]),
            ..room()
        };
        assert_eq!(least(&leaf(0), V, &wide), 83);
        assert_eq!(least(&leaf(0), H, &wide), 37);
        let three = split(V, vec![leaf(0), leaf(1), leaf(2)]);
        assert_eq!(least(&three, V, &room()), 32);
    }

    #[test]
    fn splits_of_the_parents_axis_join_it_in_order() {
        let shape = |children: Vec<(u32, Shape<ViewId>)>| Shape::Split(V, children);
        let views = |ids: Range<u32>| ids.map(|n| (1, Shape::Leaf(v(n)))).collect::<Vec<_>>();
        let mut two = views(0..2);
        two.push((1, shape(views(2..5))));
        two.push((1, shape(views(5..7))));
        two.push((1, Shape::Leaf(v(7))));
        assert_eq!(
            Layout::from_shape(shape(two)).map(|layout| layout.root),
            Some(split(V, (0..8).map(leaf).collect()))
        );
        let last = vec![(1, Shape::Leaf(v(0))), (1, shape(views(1..4)))];
        assert_eq!(
            Layout::from_shape(shape(last)).map(|layout| layout.root),
            Some(split(V, (0..4).map(leaf).collect()))
        );
        let middle = vec![
            (1, Shape::Leaf(v(0))),
            (2, shape(views(1..3))),
            (3, Shape::Leaf(v(3))),
        ];
        assert_eq!(
            Layout::from_shape(shape(middle)).map(|layout| layout.root),
            Some(weighted(
                V,
                vec![(1, leaf(0)), (1, leaf(1)), (1, leaf(2)), (3, leaf(3))]
            ))
        );
    }

    #[test]
    fn a_view_touching_only_at_a_corner_is_no_neighbour() {
        let layout = build(&[(0, 1, V), (0, 2, H), (1, 3, H)]);
        assert_eq!(layout.leaves(), [v(0), v(2), v(1), v(3)]);
        assert_eq!(layout.candidates(v(0), Direction::Right), [(v(1), 32_768)]);
        assert_eq!(layout.candidates(v(3), Direction::Up), [(v(1), 32_768)]);
    }

    #[test]
    fn weights_with_a_common_factor_keep_their_shares() {
        let shape = Shape::Split(
            V,
            vec![(300_000, Shape::Leaf(v(0))), (600_000, Shape::Leaf(v(1)))],
        );
        assert_eq!(
            Layout::from_shape(shape).map(|layout| layout.root),
            Some(weighted(V, vec![(1, leaf(0)), (2, leaf(1))]))
        );
    }

    #[test]
    fn a_split_of_the_same_axis_adds_a_sibling() {
        let layout = build(&[(0, 1, V), (1, 2, V)]);
        assert_eq!(layout.root, split(V, vec![leaf(0), leaf(1), leaf(2)]));
        let first = build(&[(0, 1, V), (0, 2, V)]);
        assert_eq!(first.leaves(), [v(0), v(2), v(1)]);
    }

    #[test]
    fn a_split_across_nests_a_new_split() {
        let layout = build(&[(0, 1, H), (1, 2, V)]);
        assert_eq!(
            layout.root,
            split(H, vec![leaf(0), split(V, vec![leaf(1), leaf(2)])])
        );
        let mut layout = layout;
        assert!(!layout.split(v(9), v(10), V));
    }

    #[test]
    fn remove_collapses_one_child_splits() {
        let mut layout = build(&[(0, 1, H), (1, 2, V), (2, 3, H)]);
        assert_eq!(layout.remove(v(2)), Some(v(3)));
        assert_eq!(
            layout.root,
            split(H, vec![leaf(0), split(V, vec![leaf(1), leaf(3)])])
        );
        assert_eq!(layout.remove(v(1)), Some(v(3)));
        assert_eq!(layout.root, split(H, vec![leaf(0), leaf(3)]));
        assert_eq!(layout.remove(v(3)), Some(v(0)));
        assert_eq!(layout.root, leaf(0));
        assert_eq!(layout.remove(v(0)), None);
        assert_eq!(layout.remove(v(7)), None);
    }

    #[test]
    fn remove_takes_the_last_leaf_before_else_the_first_after() {
        let mut before = build(&[(0, 1, V), (0, 2, H)]);
        assert_eq!(before.remove(v(1)), Some(v(2)));
        let mut after = build(&[(0, 1, V), (1, 2, H)]);
        assert_eq!(after.remove(v(0)), Some(v(1)));
    }

    #[test]
    fn a_collapsed_split_merges_into_its_parent_of_the_same_axis() {
        let mut layout = build(&[(0, 1, V), (1, 2, H), (2, 3, V)]);
        assert_eq!(
            layout.root,
            split(
                V,
                vec![
                    leaf(0),
                    split(H, vec![leaf(1), split(V, vec![leaf(2), leaf(3)])])
                ]
            )
        );
        assert_eq!(layout.remove(v(1)), Some(v(2)));
        assert_eq!(layout.root, split(V, vec![leaf(0), leaf(2), leaf(3)]));
    }

    #[test]
    fn areas_share_with_remainders_and_gaps() {
        let layout = build(&[(0, 1, V), (1, 2, V)]);
        let gaps = Gaps {
            vertical: 1,
            horizontal: 0,
        };
        assert_eq!(
            layout.areas(Area::new(10, 5, 12, 7), gaps),
            [
                (v(0), Area::new(10, 5, 4, 7)),
                (v(1), Area::new(15, 5, 3, 7)),
                (v(2), Area::new(19, 5, 3, 7)),
            ]
        );
        let nested = build(&[(0, 1, H), (1, 2, V)]);
        let gaps = Gaps {
            vertical: 2,
            horizontal: 1,
        };
        assert_eq!(
            nested.areas(Area::new(0, 0, 9, 10), gaps),
            [
                (v(0), Area::new(0, 0, 9, 5)),
                (v(1), Area::new(0, 6, 4, 4)),
                (v(2), Area::new(6, 6, 3, 4)),
            ]
        );
    }

    #[test]
    fn a_gap_that_does_not_fit_is_dropped() {
        let layout = build(&[(0, 1, V), (1, 2, V)]);
        let gaps = Gaps {
            vertical: 2,
            horizontal: 0,
        };
        assert_eq!(
            layout.areas(Area::new(0, 0, 3, 1), gaps),
            [
                (v(0), Area::new(0, 0, 1, 1)),
                (v(1), Area::new(1, 0, 1, 1)),
                (v(2), Area::new(2, 0, 1, 1)),
            ]
        );
        assert_eq!(
            Layout::new(v(0)).areas(Area::new(1, 2, 3, 4), gaps),
            [(v(0), Area::new(1, 2, 3, 4))]
        );
    }

    #[test]
    fn candidates_follow_the_geometry() {
        let layout = build(&[(0, 1, V), (1, 2, H), (2, 3, V)]);
        let half = UNIT / 2;
        let quarter = UNIT / 4;
        assert_eq!(
            layout.candidates(v(0), Direction::Right),
            [(v(1), half), (v(2), half)]
        );
        assert_eq!(layout.candidates(v(0), Direction::Left), []);
        assert_eq!(layout.candidates(v(0), Direction::Up), []);
        assert_eq!(layout.candidates(v(0), Direction::Down), []);
        assert_eq!(layout.candidates(v(1), Direction::Left), [(v(0), half)]);
        assert_eq!(
            layout.candidates(v(1), Direction::Down),
            [(v(2), quarter), (v(3), quarter)]
        );
        assert_eq!(layout.candidates(v(3), Direction::Up), [(v(1), quarter)]);
        assert_eq!(layout.candidates(v(3), Direction::Left), [(v(2), half)]);
        assert_eq!(layout.candidates(v(2), Direction::Left), [(v(0), half)]);
        assert_eq!(layout.candidates(v(3), Direction::Right), []);
        assert_eq!(layout.candidates(v(9), Direction::Right), []);
    }

    #[test]
    fn shapes_round_trip_and_are_normalized() {
        let layout = build(&[(0, 1, H), (1, 2, V), (2, 3, H)]);
        assert_eq!(Layout::from_shape(layout.shape()), Some(layout));
        let pair = |axis, a, b| Shape::Split(axis, vec![(1, a), (1, b)]);
        let inner = pair(V, Shape::Leaf(v(1)), Shape::Leaf(v(2)));
        let shape = Shape::Split(
            V,
            vec![
                (1, Shape::Leaf(v(0))),
                (1, Shape::Split(H, vec![])),
                (1, Shape::Split(H, vec![(1, inner)])),
            ],
        );
        let normalized = Layout::from_shape(shape).map(|layout| layout.root);
        assert_eq!(normalized, Some(split(V, vec![leaf(0), leaf(1), leaf(2)])));
        assert_eq!(Layout::from_shape(Shape::Split(V, vec![])), None);
        let twice = pair(H, Shape::Leaf(v(4)), Shape::Leaf(v(4)));
        assert_eq!(Layout::from_shape(twice), None);
        let one = Shape::Split(H, vec![(1, Shape::Leaf(v(4)))]);
        assert_eq!(Layout::from_shape(one), Some(Layout::new(v(4))));
    }

    #[test]
    fn weights_share_with_remainders_to_the_first() {
        let node = weighted(V, vec![(1, leaf(0)), (2, leaf(1)), (4, leaf(2))]);
        let layout = Layout { root: node };
        let areas = layout.areas(Area::new(0, 0, 100, 1), Gaps::default());
        let widths: Vec<u32> = areas.iter().map(|(_, area)| area.width).collect();
        assert_eq!(widths, [15, 28, 57]);
    }

    #[test]
    fn weights_of_a_saved_shape_are_brought_in_range() {
        let two = |a, b| {
            let shape = Shape::Split(V, vec![(a, Shape::Leaf(v(0))), (b, Shape::Leaf(v(1)))]);
            Layout::from_shape(shape).map(|layout| layout.root)
        };
        let want = |a, b| Some(weighted(V, vec![(a, leaf(0)), (b, leaf(1))]));
        assert_eq!(two(0, 0), want(1, 1));
        assert_eq!(two(0, 7), want(1, 1));
        assert_eq!(two(60, 40), want(3, 2));
        assert_eq!(two(u32::MAX, u32::MAX - 1), want(1 << 19, (1 << 19) - 1));
        assert_eq!(two(1, u32::MAX), want(1, (1 << 20) - 1));
    }

    #[test]
    fn a_resize_takes_from_the_next_sibling_or_the_one_before_the_last() {
        let mut layout = build(&[(0, 1, V), (1, 2, V)]);
        assert_eq!(widths(&layout), [33, 33, 32]);
        assert!(layout.resize(v(0), V, 5, &room()));
        assert_eq!(widths(&layout), [38, 28, 32]);
        assert!(layout.resize(v(1), V, -4, &room()));
        assert_eq!(widths(&layout), [38, 24, 36]);
        assert!(layout.resize(v(2), V, 6, &room()));
        assert_eq!(widths(&layout), [38, 18, 42]);
        assert!(!layout.resize(v(2), H, 6, &room()));
        assert!(!layout.resize(v(9), V, 6, &room()));
        layout.equalize();
        assert_eq!(widths(&layout), [33, 33, 32]);
    }

    #[test]
    fn a_resize_acts_on_the_nearest_split_along_the_axis() {
        let mut layout = build(&[(0, 1, V), (1, 2, H), (2, 3, V)]);
        assert_eq!(widths(&layout), [50, 49, 24, 24]);
        assert!(layout.resize(v(3), V, 4, &room()));
        assert_eq!(widths(&layout), [50, 49, 20, 28]);
        assert!(layout.resize(v(1), V, 10, &room()));
        assert_eq!(widths(&layout)[..2], [40, 59]);
        assert!(layout.resize(v(3), H, 7, &room()));
        assert_eq!(heights(&layout), [100, 43, 57, 57]);
        assert!(!layout.resize(v(0), H, 7, &room()));
    }

    #[test]
    fn a_resize_stops_at_the_least_size() {
        let mut layout = build(&[(0, 1, V)]);
        let mut room = room();
        room.chrome.insert(v(1), (5, 0));
        assert!(layout.resize(v(0), V, 1000, &room));
        assert_eq!(widths(&layout), [84, 15]);
        assert!(!layout.resize(v(0), V, 1, &room));
        assert!(layout.resize(v(0), V, i64::MIN, &room));
        assert_eq!(widths(&layout), [10, 89]);
        room.area.width = 12;
        assert!(!layout.resize(v(0), V, 1, &room));
        assert!(!layout.resize(v(0), V, -1, &room));
    }

    #[test]
    fn the_least_size_counts_the_views_nested_in_a_part() {
        let mut layout = build(&[(0, 1, V), (1, 2, H), (2, 3, V)]);
        assert!(layout.resize(v(2), V, 8, &room()));
        assert_eq!(widths(&layout), [50, 49, 32, 16]);
        assert!(layout.resize(v(0), V, 1000, &room()));
        let after = widths(&layout);
        assert_eq!(after[3], 10);
        assert!(after[2] > 10 && !layout.resize(v(0), V, 1, &room()));
    }

    #[test]
    fn edges_lie_in_the_gaps_and_move_where_asked() {
        let mut layout = build(&[(0, 1, V), (1, 2, H), (2, 3, V)]);
        let edge = |before, after| ViewEdge {
            before: v(before),
            after: v(after),
        };
        let at = room();
        assert_eq!(
            layout.edges(at.area, at.gaps),
            [
                (edge(0, 1), V, Area::new(50, 0, 1, 100)),
                (edge(1, 2), H, Area::new(51, 50, 49, 0)),
                (edge(2, 3), V, Area::new(75, 50, 1, 50)),
            ]
        );
        assert!(layout.move_edge(edge(0, 1), 30, &at));
        assert!(layout.move_edge(edge(1, 2), 70, &at));
        let moved = layout.edges(at.area, at.gaps);
        assert_eq!(moved[0].2, Area::new(30, 0, 1, 100));
        assert_eq!(moved[1].2, Area::new(31, 70, 69, 0));
        assert!(!layout.move_edge(edge(0, 1), 30, &at));
        assert!(layout.move_edge(edge(0, 1), -500, &at));
        assert_eq!(widths(&layout)[0], 10);
        assert!(!layout.move_edge(edge(0, 9), 30, &at));
        assert!(!layout.move_edge(edge(1, 0), 30, &at));
        assert!(!layout.move_edge(edge(0, 0), 30, &at));
    }

    #[test]
    fn a_split_among_sized_siblings_halves_and_a_close_gives_back() {
        let mut layout = build(&[(0, 1, V), (1, 2, V)]);
        assert!(!layout.halves(v(0), V));
        assert!(layout.resize(v(0), V, 17, &room()));
        assert_eq!(widths(&layout), [50, 16, 32]);
        assert!(layout.halves(v(2), V) && !layout.halves(v(2), H));
        assert!(layout.split(v(2), v(3), V));
        assert_eq!(widths(&layout)[2..], [16, 15]);
        assert_eq!(layout.remove(v(3)), Some(v(2)));
        assert_eq!(widths(&layout), [50, 16, 32]);
        assert_eq!(layout.remove(v(0)), Some(v(1)));
        assert_eq!(widths(&layout), [67, 32]);
    }

    #[test]
    fn a_merged_split_keeps_the_sizes_set() {
        let mut layout = build(&[(0, 1, V), (1, 2, H), (2, 3, V)]);
        assert!(layout.resize(v(0), V, 25, &room()));
        let before = widths(&layout);
        assert_eq!(layout.remove(v(1)), Some(v(2)));
        let after = widths(&layout);
        assert_eq!(after.len(), 3);
        assert!(before[0].abs_diff(after[0]) <= 1);
        assert!(after[1].abs_diff(after[2]) <= 1);
    }

    #[test]
    fn a_view_moves_along_a_whole_edge() {
        use Direction::{Down, Left, Right, Up};
        let nested = build(&[(0, 1, V), (1, 2, H)]);
        let moved = |direction| {
            let mut layout = nested.clone();
            assert!(layout.move_to_edge(v(2), direction));
            layout.root
        };
        assert_eq!(moved(Left), split(V, vec![leaf(2), leaf(0), leaf(1)]));
        assert_eq!(moved(Right), split(V, vec![leaf(0), leaf(1), leaf(2)]));
        let rest = split(V, vec![leaf(0), leaf(1)]);
        assert_eq!(moved(Up), split(H, vec![leaf(2), rest.clone()]));
        assert_eq!(moved(Down), split(H, vec![rest, leaf(2)]));

        let mut layout = nested.clone();
        assert!(!layout.move_to_edge(v(0), Left));
        assert!(!layout.move_to_edge(v(9), Left));
        assert_eq!(layout, nested);
        let mut alone = Layout::new(v(0));
        assert!(!alone.move_to_edge(v(0), Up));
        assert_eq!(alone, Layout::new(v(0)));
        let mut two = build(&[(0, 1, V)]);
        assert!(two.move_to_edge(v(1), Up));
        assert_eq!(two.root, split(H, vec![leaf(1), leaf(0)]));
    }

    #[test]
    fn a_moved_view_keeps_its_size_along_the_window_else_takes_the_average() {
        let mut layout = build(&[(0, 1, V), (1, 2, V)]);
        assert!(layout.resize(v(0), V, 17, &room()));
        assert!(layout.move_to_edge(v(0), Direction::Right));
        assert_eq!(layout.leaves(), [v(1), v(2), v(0)]);
        assert_eq!(widths(&layout), [16, 32, 50]);
        assert!(layout.split(v(1), v(3), H));
        assert!(layout.move_to_edge(v(3), Direction::Left));
        assert_eq!(layout.leaves(), [v(3), v(1), v(2), v(0)]);
        assert_eq!(widths(&layout)[0], 25);
    }

    #[test]
    fn next_wraps() {
        let layout = build(&[(0, 1, V), (0, 2, H)]);
        assert_eq!(layout.leaves(), [v(0), v(2), v(1)]);
        assert_eq!(layout.next(v(0)), Some(v(2)));
        assert_eq!(layout.next(v(2)), Some(v(1)));
        assert_eq!(layout.next(v(1)), Some(v(0)));
        assert_eq!(layout.next(v(5)), None);
        assert_eq!(Layout::new(v(0)).next(v(0)), Some(v(0)));
        assert!(layout.contains(v(2)) && !layout.contains(v(5)));
    }

    fn paired(upper: u32, lower: u32, shares: [u32; 2]) -> Node {
        Node::Pair(Pair {
            upper: v(upper),
            lower: v(lower),
            shares,
        })
    }

    /// View 0 left of the pair of 1 and 2.
    fn beside_a_pair() -> Layout {
        let mut layout = build(&[(0, 1, V)]);
        assert!(layout.pair_below(v(1), v(2)));
        layout
    }

    #[test]
    fn a_pair_is_one_item_of_two_views() {
        let layout = beside_a_pair();
        assert_eq!(layout.leaves(), [v(0), v(1), v(2)]);
        assert_eq!(layout.count(), 2);
        assert_eq!(heights(&layout), [100, 50, 50]);
        let pair = layout.pair();
        assert_eq!(pair.map(Pair::views), Some([v(1), v(2)]));
        assert_eq!(layout.pair_of(v(2)), pair);
        assert_eq!(layout.pair_of(v(0)), None);
        assert_eq!(Layout::new(v(0)).pair(), None);

        let mut layout = layout;
        for at in [1, 2, 9] {
            assert!(!layout.pair_below(v(at), v(3)), "{at}");
        }
        assert_eq!(layout.unpair(v(0)), None);
        assert_eq!(layout.unpair(v(2)), Some(v(2)));
        assert_eq!(layout.root, split(V, vec![leaf(0), leaf(1)]));
    }

    #[test]
    fn either_part_removes_the_pair() {
        for part in [1, 2] {
            let mut layout = beside_a_pair();
            assert_eq!(layout.remove(v(part)), Some(v(0)), "{part}");
            assert_eq!(layout.root, leaf(0), "{part}");
            let mut alone = Layout::new(v(1));
            assert!(alone.pair_below(v(1), v(2)));
            assert_eq!(alone.remove(v(part)), None, "{part}");
            assert_eq!(alone.leaves(), [v(1), v(2)], "{part}");
        }
        let mut layout = beside_a_pair();
        assert_eq!(layout.remove(v(0)), Some(v(1)));
        assert_eq!(layout.root, paired(1, 2, [1, 1]));
    }

    #[test]
    fn a_split_of_either_part_is_outside_the_pair() {
        for part in [1, 2] {
            let pair = || paired(1, 2, [1, 1]);
            let mut layout = beside_a_pair();
            assert!(layout.split(v(part), v(3), V));
            assert_eq!(layout.root, split(V, vec![leaf(0), pair(), leaf(3)]));
            let mut layout = beside_a_pair();
            assert!(layout.split(v(part), v(3), H));
            let right = split(H, vec![pair(), leaf(3)]);
            assert_eq!(layout.root, split(V, vec![leaf(0), right]));
            let mut layout = beside_a_pair();
            assert!(layout.split_before(v(part), v(3)));
            assert_eq!(layout.root, split(V, vec![leaf(0), leaf(3), pair()]));
        }
    }

    #[test]
    fn a_pair_moves_and_is_equalized_with_its_shares() {
        let mut layout = beside_a_pair();
        assert!(layout.resize(v(2), H, -40, &room()));
        assert_eq!(heights(&layout), [100, 90, 10]);
        layout.equalize();
        assert_eq!(heights(&layout), [100, 90, 10]);
        assert!(layout.move_to_edge(v(2), Direction::Left));
        assert_eq!(layout.leaves(), [v(1), v(2), v(0)]);
        assert!(layout.move_to_edge(v(1), Direction::Down));
        assert_eq!(layout.leaves(), [v(0), v(1), v(2)]);
        assert_eq!(layout.root, split(H, vec![leaf(0), paired(1, 2, [9, 1])]));

        let mut other = Layout::new(v(5));
        assert!(other.pair_below(v(5), v(6)));
        let like = layout.pair().unwrap_or_else(|| panic!("no pair"));
        other.share_as(v(6), like);
        assert_eq!(heights(&other), [90, 10]);
    }

    #[test]
    fn the_line_in_a_pair_moves_and_stops_at_the_least_size() {
        let mut layout = beside_a_pair();
        let at = room();
        let edge = ViewEdge {
            before: v(1),
            after: v(2),
        };
        let edges = layout.edges(at.area, at.gaps);
        assert_eq!(edges[1], (edge, H, Area::new(51, 50, 49, 0)));
        assert!(layout.move_edge(edge, 70, &at));
        assert_eq!(heights(&layout), [100, 70, 30]);
        assert!(layout.resize(v(1), H, 5, &at));
        assert_eq!(heights(&layout), [100, 75, 25]);
        assert!(layout.resize(v(1), H, 500, &at));
        assert_eq!(heights(&layout), [100, 98, 2]);
        assert!(layout.resize(v(2), V, 4, &at));
        assert_eq!(widths(&layout), [46, 53, 53]);

        let pair = paired(1, 2, [3, 1]);
        assert_eq!(least(&pair, H, &at), 8);
        assert_eq!(least(&pair, V, &at), 10);
    }

    #[test]
    fn a_pair_is_saved_as_a_split() {
        let layout = beside_a_pair();
        let saved = Layout::from_shape(layout.shape()).map(|layout| layout.root);
        let right = split(H, vec![leaf(1), leaf(2)]);
        assert_eq!(saved, Some(split(V, vec![leaf(0), right])));
    }

    fn check(node: &Node, parent: Option<Axis>) -> Result<(), TestCaseError> {
        if let Node::Pair(pair) = node {
            prop_assert!(pair.shares.iter().all(|&share| share > 0));
        }
        if let Node::Split { axis, children } = node {
            prop_assert!(children.len() >= 2);
            prop_assert_ne!(Some(*axis), parent);
            prop_assert!(total(children) <= MAX_WEIGHT + children.len() as u64);
            for part in children {
                prop_assert!(part.weight > 0);
                check(&part.node, Some(*axis))?;
            }
        }
        Ok(())
    }

    #[derive(Debug, Clone)]
    enum Op {
        Split(usize, bool),
        Remove(usize),
        Resize(usize, bool, i64),
        Move(usize, usize),
        Pair(usize),
        Equalize,
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            2 => (any::<usize>(), any::<bool>()).prop_map(|(at, vertical)| Op::Split(at, vertical)),
            1 => any::<usize>().prop_map(Op::Remove),
            1 => (any::<usize>(), any::<bool>(), -60..60_i64)
                .prop_map(|(at, vertical, by)| Op::Resize(at, vertical, by)),
            1 => (any::<usize>(), 0..4_usize).prop_map(|(at, to)| Op::Move(at, to)),
            1 => any::<usize>().prop_map(Op::Pair),
            1 => Just(Op::Equalize),
        ]
    }

    proptest! {
        #[test]
        fn edits_keep_the_invariants_and_areas_tile(
            ops in prop::collection::vec(op(), 0..30),
            width in 0..400_u32,
            height in 0..300_u32,
            gap in 0..3_u32,
        ) {
            let mut layout = Layout::new(v(0));
            let mut views = vec![v(0)];
            let mut pairs: Vec<[ViewId; 2]> = Vec::new();
            let mut next = 1;
            for op in ops {
                match op {
                    Op::Split(at, vertical) => {
                        let at = views[at % views.len()];
                        let axis = if vertical { V } else { H };
                        prop_assert!(layout.split(at, v(next), axis));
                        views.push(v(next));
                        next += 1;
                    }
                    Op::Remove(at) => {
                        let at = views[at % views.len()];
                        let with = pairs.iter().copied().find(|pair| pair.contains(&at));
                        let gone = with.map_or_else(|| vec![at], |pair| pair.to_vec());
                        let heir = layout.remove(at);
                        if views.len() == gone.len() {
                            prop_assert_eq!(heir, None);
                        } else {
                            views.retain(|id| !gone.contains(id));
                            pairs.retain(|pair| !pair.contains(&at));
                            prop_assert!(heir.is_some_and(|heir| views.contains(&heir)));
                        }
                    }
                    Op::Resize(at, vertical, by) => {
                        let axis = if vertical { V } else { H };
                        let room = room();
                        let least = |areas: &[(ViewId, Area)]| {
                            areas.iter().map(|(_, a)| (a.width.min(10), a.height.min(2))).collect::<Vec<_>>()
                        };
                        let before = least(&layout.areas(room.area, room.gaps));
                        layout.resize(views[at % views.len()], axis, by, &room);
                        let after = least(&layout.areas(room.area, room.gaps));
                        for (b, a) in before.iter().zip(&after) {
                            prop_assert!(b.0 < 10 || a.0 == 10, "{before:?} {after:?}");
                            prop_assert!(b.1 < 2 || a.1 == 2, "{before:?} {after:?}");
                        }
                    }
                    Op::Move(at, to) => {
                        let to = [Direction::Left, Direction::Down, Direction::Up, Direction::Right][to];
                        let at = views[at % views.len()];
                        layout.move_to_edge(at, to);
                        let with = pairs.iter().find(|pair| pair.contains(&at));
                        let moved = with.map_or_else(|| vec![at], |pair| pair.to_vec());
                        let there = layout.on_edge(to);
                        prop_assert!(moved.iter().any(|view| there.contains(view)));
                    }
                    Op::Pair(at) => {
                        let at = views[at % views.len()];
                        let alone = !pairs.iter().any(|pair| pair.contains(&at));
                        prop_assert_eq!(layout.pair_below(at, v(next)), alone);
                        if alone {
                            views.push(v(next));
                            pairs.push([at, v(next)]);
                            next += 1;
                        }
                    }
                    Op::Equalize => layout.equalize(),
                }
                check(&layout.root, None)?;
                let mut leaves = layout.leaves();
                leaves.sort();
                let mut want = views.clone();
                want.sort();
                prop_assert_eq!(leaves, want);
                prop_assert_eq!(layout.count(), views.len() - pairs.len());
                let leaves = layout.leaves();
                for pair in &pairs {
                    prop_assert!(leaves.windows(2).any(|two| two == pair));
                    prop_assert_eq!(layout.pair_of(pair[0]).map(Pair::views), Some(*pair));
                }
            }
            let gaps = Gaps { vertical: gap, horizontal: gap };
            let whole = Area::new(3, 4, width, height);
            let areas = layout.areas(whole, gaps);
            prop_assert_eq!(areas.len(), views.len());
            let mut covered = 0_u64;
            for (n, &(_, a)) in areas.iter().enumerate() {
                prop_assert!(a.x >= whole.x && a.right() <= whole.right());
                prop_assert!(a.y >= whole.y && a.bottom() <= whole.bottom());
                covered += u64::from(a.width) * u64::from(a.height);
                for &(_, b) in &areas[n + 1..] {
                    let apart = a.right() <= b.x || b.right() <= a.x
                        || a.bottom() <= b.y || b.bottom() <= a.y;
                    prop_assert!(apart, "{a:?} overlaps {b:?}");
                }
            }
            let total = u64::from(width) * u64::from(height);
            prop_assert!(covered <= total);
            if gap == 0 {
                prop_assert_eq!(covered, total);
            }
        }
    }
}
