use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use super::{Highlighted, Inlaid};
use crate::code_block::Blocked;
use crate::document::DocumentId;
use crate::panels::panel::Group;
use crate::view::ViewId;
use crate::wrap::Measure;

/// Each document's Problems group, with the diagnostics stamp and the
/// path it was built for.
pub(crate) type ProblemCache = BTreeMap<DocumentId, (u64, Option<PathBuf>, Arc<Group>)>;

/// What rendering derived for each view, kept for the frames that ask
/// for the same again; all of it can be built again.
#[derive(Debug, Default)]
pub(crate) struct ViewCaches {
    highlighted: RefCell<HashMap<ViewId, Highlighted>>,
    inlaid: RefCell<HashMap<ViewId, Inlaid>>,
    blocked: RefCell<HashMap<ViewId, Blocked>>,
    /// How the binary's fonts measure text, raised in generation on
    /// every new one.
    measure: Option<(Measure, u64)>,
    /// Raised each time a view's blocks change.
    blocks_generation: u64,
    problems: ProblemCache,
}

impl ViewCaches {
    pub(super) const fn highlighted(&self) -> &RefCell<HashMap<ViewId, Highlighted>> {
        &self.highlighted
    }

    pub(super) const fn inlaid(&self) -> &RefCell<HashMap<ViewId, Inlaid>> {
        &self.inlaid
    }

    pub(crate) const fn blocked(&self) -> &RefCell<HashMap<ViewId, Blocked>> {
        &self.blocked
    }

    pub(crate) fn measure(&self) -> Option<(&Measure, u64)> {
        self.measure
            .as_ref()
            .map(|(measure, generation)| (measure, *generation))
    }

    /// Takes `measure` in a generation of its own.
    pub(crate) fn set_measure(&mut self, measure: Measure) {
        let generation = self.measure.as_ref().map_or(1, |(_, at)| at + 1);
        self.measure = Some((measure, generation));
    }

    pub(crate) const fn next_blocks_generation(&mut self) -> u64 {
        self.blocks_generation += 1;
        self.blocks_generation
    }

    pub(crate) const fn problems_mut(&mut self) -> &mut ProblemCache {
        &mut self.problems
    }

    /// Drops everything kept but the measure.
    pub(crate) fn forget(&mut self) {
        self.highlighted.get_mut().clear();
        self.inlaid.get_mut().clear();
        self.blocked.get_mut().clear();
        self.problems.clear();
    }
}
