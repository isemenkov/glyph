//! What is kept of a conversation over a restart: what the agent knows it
//! by, its first prompt and the state of its review. Its text is the
//! agent's to keep.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use glyph_git::ObjectId;
use serde::{Deserialize, Serialize};

use super::{Edits, Review, Reviewed, Snapshot};
use crate::path_text;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SavedConversation {
    /// What the agent knows it by.
    pub session: String,
    pub first: String,
    /// When it was last used, in seconds since 1970.
    pub used: i64,
    /// The config folder of its account, once accounts are named.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "path_text::optional"
    )]
    pub account: Option<PathBuf>,
    pub review: SavedReview,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SavedReview {
    states: BTreeMap<u64, SavedState>,
    first: Option<u64>,
    before: Option<u64>,
    after: Option<u64>,
    reviewed: Option<SavedReviewed>,
    marked: Vec<(SavedPath, u64)>,
    edits: Vec<SavedEdits>,
}

impl SavedReview {
    /// The files the agent reported to have changed.
    #[must_use]
    pub fn edited(&self) -> usize {
        self.edits
            .iter()
            .filter(|edits| !edits.agent.is_empty())
            .count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SavedPath(#[serde(with = "path_text::serde")] PathBuf);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
struct SavedId(ObjectId);

impl TryFrom<String> for SavedId {
    type Error = &'static str;

    fn try_from(hex: String) -> Result<Self, Self::Error> {
        ObjectId::parse(&hex).map(Self).ok_or("not an object id")
    }
}

impl From<SavedId> for String {
    fn from(id: SavedId) -> Self {
        id.0.as_str().to_owned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
enum SavedState {
    Tree {
        id: SavedId,
        large: Vec<SavedPath>,
        unread: Vec<SavedPath>,
    },
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
enum SavedReviewed {
    Step(u64),
    Tree { id: SavedId, step: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct SavedEdits {
    path: SavedPath,
    you: BTreeSet<u64>,
    agent: BTreeSet<u64>,
}

fn paths(paths: &[PathBuf]) -> Vec<SavedPath> {
    paths.iter().cloned().map(SavedPath).collect()
}

fn unsaved(paths: Vec<SavedPath>) -> Vec<PathBuf> {
    paths.into_iter().map(|path| path.0).collect()
}

impl Review {
    pub(in crate::agent) fn saved(&self) -> SavedReview {
        let states = self
            .states
            .iter()
            .map(|(&step, state)| {
                let state = match state {
                    Ok(snapshot) => SavedState::Tree {
                        id: SavedId(snapshot.tree.clone()),
                        large: paths(&snapshot.large),
                        unread: paths(&snapshot.unread),
                    },
                    Err(why) => SavedState::Failed(why.clone()),
                };
                (step, state)
            })
            .collect();
        SavedReview {
            states,
            first: self.first,
            before: self.before,
            after: self.after,
            reviewed: self.reviewed.as_ref().map(|reviewed| match reviewed {
                Reviewed::Step(step) => SavedReviewed::Step(*step),
                Reviewed::Tree { tree, step } => SavedReviewed::Tree {
                    id: SavedId(tree.clone()),
                    step: *step,
                },
            }),
            marked: self
                .marked
                .iter()
                .map(|(path, &step)| (SavedPath(path.clone()), step))
                .collect(),
            edits: self
                .edits
                .iter()
                .map(|(path, edits)| SavedEdits {
                    path: SavedPath(path.clone()),
                    you: edits.you.clone(),
                    agent: edits.agent.clone(),
                })
                .collect(),
        }
    }

    /// The review as it was kept. A state asked for and never saved is
    /// one that could not be.
    pub(in crate::agent) fn restored(root: &Path, saved: SavedReview) -> Self {
        let mut states: BTreeMap<u64, Result<Snapshot, String>> = saved
            .states
            .into_iter()
            .map(|(step, state)| {
                let state = match state {
                    SavedState::Tree { id, large, unread } => Ok(Snapshot {
                        tree: id.0,
                        large: unsaved(large),
                        unread: unsaved(unread),
                    }),
                    SavedState::Failed(why) => Err(why),
                };
                (step, state)
            })
            .collect();
        let reviewed = saved.reviewed.map(|reviewed| match reviewed {
            SavedReviewed::Step(step) => Reviewed::Step(step),
            SavedReviewed::Tree { id, step } => Reviewed::Tree { tree: id.0, step },
        });
        let step = match reviewed {
            Some(Reviewed::Step(step)) => Some(step),
            _ => None,
        };
        for step in [saved.first, saved.before, saved.after, step]
            .into_iter()
            .flatten()
        {
            states
                .entry(step)
                .or_insert_with(|| Err("Glyph ended before it was saved".to_owned()));
        }
        Self {
            states,
            first: saved.first,
            before: saved.before,
            after: saved.after,
            reviewed,
            marked: saved
                .marked
                .into_iter()
                .map(|(path, step)| (path.0, step))
                .collect(),
            edits: saved
                .edits
                .into_iter()
                .map(|edits| {
                    let steps = Edits {
                        you: edits.you,
                        agent: edits.agent,
                    };
                    (edits.path.0, steps)
                })
                .collect(),
            ..Self::new(root.to_path_buf())
        }
    }
}
