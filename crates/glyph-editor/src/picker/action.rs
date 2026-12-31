use glyph_config::{Key, KeyCode, Modifiers};

use super::{PickerKind, RefsMode};
use crate::agent::review::ReviewRange;
use crate::git::tree::ChangeGroup;
use crate::layout::Axis;
use crate::lsp::hierarchy::HierarchyView;

/// What an action does; what that means depends on the kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionId {
    /// Open, show, run, go to or apply the row.
    Accept,
    /// As `Accept`, into a new view split off the focused one.
    Split(Axis),
    CloseBuffer,
    SaveBuffer,
    RemoveJump,
    DeleteMark,
    ForgetProject,
    /// Open the project in a new window.
    NewWindow,
    /// Keep the marked rows, else every matched row, in the Locations
    /// panel.
    SendToList,
    /// Stage the rows' files.
    Stage,
    /// Unstage the rows' files.
    Unstage,
    /// Replace the marked rows', else every row's, matches across files.
    Replace,
    /// Drop the rows' changes from the replace review.
    DropChange,
    /// Apply the stash, then drop it.
    PopStash,
    /// Drop the stash, after asking.
    DropStash,
    /// Delete the local branch, after asking.
    DeleteBranch,
    /// Stop what the agent runs in the background, after asking.
    StopTask,
    /// Rename the local branch, asking for the name.
    RenameBranch,
    /// Show the other calls, or the other types, from the same symbol, or
    /// the next range of a review.
    SwitchView,
    /// Add the rows' files to the current conversation with the agent.
    AddToAgent,
    /// As `AddToAgent`, to a new conversation, which is gone to.
    OpenAgentWith,
}

/// The rows an action applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marks {
    /// The selected row.
    One,
    /// The marked rows when any are marked, else the selected row.
    Many,
}

/// A key of a picker kind and what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    pub key: Key,
    /// What the hint row says it does.
    pub label: &'static str,
    pub id: ActionId,
    pub marks: Marks,
    /// Whether the picker stays open with its items rebuilt.
    pub stays_open: bool,
}

const fn key(code: KeyCode, mods: Modifiers) -> Key {
    Key::new(code, mods)
}

const RET: Key = key(KeyCode::Enter, Modifiers::NONE);
const C_V: Key = key(KeyCode::Char('v'), Modifiers::CTRL);
const C_S: Key = key(KeyCode::Char('s'), Modifiers::CTRL);
const A_D: Key = key(KeyCode::Char('d'), Modifiers::ALT);
const A_W: Key = key(KeyCode::Char('w'), Modifiers::ALT);
const C_Q: Key = key(KeyCode::Char('q'), Modifiers::CTRL);
const C_O: Key = key(KeyCode::Char('o'), Modifiers::CTRL);
const A_I: Key = key(KeyCode::Char('i'), Modifiers::ALT);
const A_SHIFT_I: Key = key(KeyCode::Char('I'), Modifiers::ALT);
const A_O: Key = key(KeyCode::Char('o'), Modifiers::ALT);
const A_S: Key = key(KeyCode::Char('s'), Modifiers::ALT);
const A_U: Key = key(KeyCode::Char('u'), Modifiers::ALT);
const A_R: Key = key(KeyCode::Char('r'), Modifiers::ALT);
const A_SHIFT_P: Key = key(KeyCode::Char('P'), Modifiers::ALT);
const A_SHIFT_R: Key = key(KeyCode::Char('R'), Modifiers::ALT);

const fn action(key: Key, label: &'static str, id: ActionId, marks: Marks) -> Action {
    Action {
        key,
        label,
        id,
        marks,
        stays_open: false,
    }
}

const fn staying(key: Key, label: &'static str, id: ActionId, marks: Marks) -> Action {
    Action {
        stays_open: true,
        ..action(key, label, id, marks)
    }
}

const SPLITS_MANY: [Action; 2] = [
    action(C_V, "split", ActionId::Split(Axis::Vertical), Marks::Many),
    action(C_S, "split", ActionId::Split(Axis::Horizontal), Marks::Many),
];

const SPLITS_ONE: [Action; 2] = [
    action(C_V, "split", ActionId::Split(Axis::Vertical), Marks::One),
    action(C_S, "split", ActionId::Split(Axis::Horizontal), Marks::One),
];

const FILES: [Action; 3] = [
    action(RET, "open", ActionId::Accept, Marks::Many),
    SPLITS_MANY[0],
    SPLITS_MANY[1],
];

const AGENTS: [Action; 1] = [action(RET, "go to", ActionId::Accept, Marks::One)];

const AGENT_TASKS: [Action; 2] = [
    action(RET, "go to", ActionId::Accept, Marks::One),
    action(A_D, "stop", ActionId::StopTask, Marks::One),
];

const ANSWER: [Action; 1] = [action(RET, "answer", ActionId::Accept, Marks::One)];
const ANSWERS: [Action; 1] = [action(RET, "answer", ActionId::Accept, Marks::Many)];

const PLAN_MODE: [Action; 1] = [action(RET, "accept", ActionId::Accept, Marks::One)];

const ACCOUNT: [Action; 1] = [action(RET, "use", ActionId::Accept, Marks::One)];

const AGENT_FILE: [Action; 1] = [action(RET, "add", ActionId::Accept, Marks::One)];

/// Beside a kind's own actions while files can be added for an agent.
const FOR_AGENT: [Action; 2] = [
    action(A_I, "add to Claude", ActionId::AddToAgent, Marks::Many),
    action(
        A_SHIFT_I,
        "new with Claude",
        ActionId::OpenAgentWith,
        Marks::Many,
    ),
];

const BUFFERS: [Action; 5] = [
    action(RET, "show", ActionId::Accept, Marks::Many),
    SPLITS_MANY[0],
    SPLITS_MANY[1],
    staying(A_D, "close", ActionId::CloseBuffer, Marks::Many),
    staying(A_W, "save", ActionId::SaveBuffer, Marks::Many),
];

const COMMANDS: [Action; 1] = [action(RET, "run", ActionId::Accept, Marks::One)];

const SEND: Action = action(C_Q, "list", ActionId::SendToList, Marks::Many);

const JUMPS: [Action; 5] = [
    action(RET, "go to", ActionId::Accept, Marks::One),
    SPLITS_ONE[0],
    SPLITS_ONE[1],
    SEND,
    staying(A_D, "remove", ActionId::RemoveJump, Marks::Many),
];

const MARKS: [Action; 5] = [
    action(RET, "go to", ActionId::Accept, Marks::One),
    SPLITS_ONE[0],
    SPLITS_ONE[1],
    SEND,
    staying(A_D, "delete", ActionId::DeleteMark, Marks::Many),
];

const PROJECTS: [Action; 3] = [
    action(RET, "open", ActionId::Accept, Marks::One),
    action(C_O, "new window", ActionId::NewWindow, Marks::One),
    staying(A_D, "forget", ActionId::ForgetProject, Marks::One),
];

const LOCATIONS: [Action; 4] = [
    action(RET, "go to", ActionId::Accept, Marks::One),
    SPLITS_MANY[0],
    SPLITS_MANY[1],
    SEND,
];

const CODE_ACTIONS: [Action; 1] = [action(RET, "apply", ActionId::Accept, Marks::One)];
const CODE_LENSES: [Action; 1] = [action(RET, "run", ActionId::Accept, Marks::One)];

const REFS: [Action; 1] = [action(RET, "go to", ActionId::Accept, Marks::One)];

const SWITCH: [Action; 3] = [
    action(RET, "switch", ActionId::Accept, Marks::One),
    action(A_D, "delete", ActionId::DeleteBranch, Marks::One),
    action(A_R, "rename", ActionId::RenameBranch, Marks::One),
];

const REMOTES: [Action; 1] = [action(RET, "push", ActionId::Accept, Marks::One)];

const FILTER: [Action; 1] = [action(RET, "show", ActionId::Accept, Marks::One)];

const SYMBOLS: [Action; 3] = [
    action(RET, "go to", ActionId::Accept, Marks::One),
    SPLITS_ONE[0],
    SPLITS_ONE[1],
];

const fn hierarchy(other: &'static str) -> [Action; 4] {
    [
        SYMBOLS[0],
        SYMBOLS[1],
        SYMBOLS[2],
        staying(A_O, other, ActionId::SwitchView, Marks::One),
    ]
}

const INCOMING: [Action; 4] = hierarchy("outgoing");
const OUTGOING: [Action; 4] = hierarchy("incoming");
const SUPERTYPES: [Action; 4] = hierarchy("subtypes");
const SUBTYPES: [Action; 4] = hierarchy("supertypes");

const GREP: [Action; 5] = [
    action(RET, "go to", ActionId::Accept, Marks::Many),
    SPLITS_MANY[0],
    SPLITS_MANY[1],
    SEND,
    action(A_SHIFT_R, "replace", ActionId::Replace, Marks::Many),
];

const REPLACE: [Action; 2] = [
    action(RET, "apply all", ActionId::Accept, Marks::One),
    staying(A_D, "drop", ActionId::DropChange, Marks::Many),
];

const LINE: [Action; 1] = [action(RET, "go to", ActionId::Accept, Marks::One)];

const PREFIXES: [Action; 1] = [action(RET, "type", ActionId::Accept, Marks::One)];

const SERVER_MESSAGES: [Action; 1] = [action(RET, "copy", ActionId::Accept, Marks::One)];

const COMMIT_FILES: [Action; 1] = [action(RET, "open", ActionId::Accept, Marks::One)];

const fn review(next: &'static str) -> [Action; 2] {
    [
        COMMIT_FILES[0],
        staying(A_O, next, ActionId::SwitchView, Marks::One),
    ]
}

const SINCE_REVIEW: [Action; 2] = review("last answer");
const LAST_ANSWER: [Action; 2] = review("whole conversation");
const WHOLE_CONVERSATION: [Action; 2] = review("since last review");

const STASHES: [Action; 3] = [
    action(RET, "apply", ActionId::Accept, Marks::One),
    action(A_SHIFT_P, "pop", ActionId::PopStash, Marks::One),
    action(A_D, "drop", ActionId::DropStash, Marks::One),
];

const GIT_STATUS: [Action; 5] = [
    action(RET, "open", ActionId::Accept, Marks::Many),
    SPLITS_MANY[0],
    SPLITS_MANY[1],
    staying(A_S, "stage", ActionId::Stage, Marks::Many),
    staying(A_U, "unstage", ActionId::Unstage, Marks::Many),
];

impl PickerKind {
    /// The kind's actions, `ret` first.
    #[must_use]
    pub const fn actions(&self) -> &'static [Action] {
        match self {
            Self::Files { .. } => &FILES,
            Self::AgentFile { .. } => &AGENT_FILE,
            Self::Agents => &AGENTS,
            Self::AgentTasks { .. } => &AGENT_TASKS,
            Self::AgentChoice { several: false, .. } => &ANSWER,
            Self::AgentChoice { several: true, .. } => &ANSWERS,
            Self::AgentPlanMode { .. } => &PLAN_MODE,
            Self::AgentAccount => &ACCOUNT,
            Self::Buffers => &BUFFERS,
            Self::Commands { .. } => &COMMANDS,
            Self::Jumps => &JUMPS,
            Self::Marks => &MARKS,
            Self::Projects => &PROJECTS,
            Self::Locations { .. } => &LOCATIONS,
            Self::CodeActions => &CODE_ACTIONS,
            Self::CodeLenses => &CODE_LENSES,
            Self::Refs {
                mode: RefsMode::Jump,
            } => &REFS,
            Self::Refs {
                mode: RefsMode::Filter,
            } => &FILTER,
            Self::Refs {
                mode: RefsMode::Switch { .. },
            } => &SWITCH,
            Self::GitStatus { .. } => &GIT_STATUS,
            Self::Remotes { .. } => &REMOTES,
            Self::Stashes { .. } => &STASHES,
            Self::Symbols { .. } | Self::WorkspaceSymbols { .. } => &SYMBOLS,
            Self::Hierarchy { view } => match view {
                HierarchyView::Incoming => &INCOMING,
                HierarchyView::Outgoing => &OUTGOING,
                HierarchyView::Supertypes => &SUPERTYPES,
                HierarchyView::Subtypes => &SUBTYPES,
            },
            Self::Grep { .. } => &GREP,
            Self::Replace { .. } => &REPLACE,
            Self::Line { .. } => &LINE,
            Self::Prefixes => &PREFIXES,
            Self::ServerMessages => &SERVER_MESSAGES,
            Self::CommitFiles { .. } => &COMMIT_FILES,
            Self::Review { range } => match range {
                ReviewRange::Reviewed => &SINCE_REVIEW,
                ReviewRange::Answer => &LAST_ANSWER,
                ReviewRange::Conversation => &WHOLE_CONVERSATION,
            },
        }
    }

    /// The action `key` runs.
    #[must_use]
    pub fn action(&self, key: Key) -> Option<&'static Action> {
        self.actions().iter().find(|action| action.key == key)
    }

    /// The actions that give the rows' files to an agent.
    #[must_use]
    pub const fn agent_actions(&self) -> &'static [Action] {
        match self {
            Self::Files { .. } | Self::Buffers | Self::Grep { .. } | Self::GitStatus { .. } => {
                &FOR_AGENT
            }
            _ => &[],
        }
    }

    /// Whether rows can be marked: some action applies to marked rows.
    #[must_use]
    pub fn marks(&self) -> bool {
        self.actions()
            .iter()
            .any(|action| action.marks == Marks::Many)
    }

    /// Whether `A-J` / `A-K` move to the next / previous file: rows of
    /// one file sit together and several rows share a file or are none.
    #[must_use]
    pub const fn files_step(&self) -> bool {
        matches!(
            self,
            Self::GitStatus { .. }
                | Self::CommitFiles { .. }
                | Self::Review { .. }
                | Self::Grep { .. }
                | Self::Replace { .. }
                | Self::Locations { .. }
        )
    }

    /// Whether the selected row has a preview.
    #[must_use]
    pub const fn previews(&self) -> bool {
        !matches!(
            self,
            Self::Projects
                | Self::AgentPlanMode { .. }
                | Self::AgentTasks { .. }
                | Self::AgentAccount
                | Self::CodeActions
                | Self::CodeLenses
                | Self::Refs { .. }
                | Self::Remotes { .. }
                | Self::Prefixes
        )
    }

    /// The hint row: each action's keys, `/`-joined for one label, and
    /// its label; `tab mark` after `ret` and the splits when rows can be
    /// marked, the fold keys of the outline, the hierarchies and the git
    /// status and commit files trees, grep's option and freeze keys, the file keys,
    /// `A-p preview` last when rows have previews.
    #[must_use]
    pub fn hints(&self) -> String {
        self.hints_with(&[])
    }

    /// As `hints`, those of `more` after the kind's own actions.
    pub(crate) fn hints_with(&self, more: &[Action]) -> String {
        let mut parts: Vec<(String, &str)> = Vec::new();
        let mut marked = !self.marks();
        for action in self.actions().iter().chain(more) {
            let opening = matches!(action.id, ActionId::Accept | ActionId::Split(_));
            if !opening && !marked {
                parts.push(("tab".to_owned(), "mark"));
                marked = true;
            }
            match parts.last_mut() {
                Some((keys, label)) if *label == action.label => {
                    keys.push('/');
                    keys.push_str(&action.key.to_string());
                }
                _ => parts.push((action.key.to_string(), action.label)),
            }
        }
        if !marked {
            parts.push(("tab".to_owned(), "mark"));
        }
        if let Self::Symbols { .. }
        | Self::GitStatus { .. }
        | Self::CommitFiles { .. }
        | Self::Review { .. }
        | Self::Hierarchy { .. } = self
        {
            parts.push(("A-h/A-l".to_owned(), "fold"));
            parts.push(("A-H/A-L".to_owned(), "all"));
        }
        if let Self::GitStatus { .. } = self {
            parts.push((GROUP_KEYS.to_owned(), "group"));
        }
        if let Self::Grep { frozen, .. } = self {
            if frozen.is_some() {
                parts.push(("A-f".to_owned(), "search"));
            } else {
                parts.push(("A-r".to_owned(), "regex"));
                parts.push(("A-c".to_owned(), "case"));
                parts.push(("A-w".to_owned(), "word"));
                parts.push(("A-f".to_owned(), "freeze"));
            }
        }
        if self.files_step() {
            parts.push((FILE_KEYS.to_owned(), "file"));
        }
        if self.previews() {
            parts.push(("A-p".to_owned(), "preview"));
        }
        parts
            .iter()
            .map(|(keys, label)| format!("{keys} {label}"))
            .collect::<Vec<_>>()
            .join("  ")
    }
}

/// The keys that move between git status groups.
const GROUP_KEYS: &str = "A-j/A-k";

/// The keys that move to the next and previous file.
const FILE_KEYS: &str = "A-J/A-K";

/// The hint row on a git status group's header with no row marked: `ret`
/// folds it, then the one staging key that applies to the whole group,
/// unstaging `Staged` and staging the others (a conflict staged is marked
/// resolved), then the group and file keys and the preview.
pub(crate) fn group_hints(group: ChangeGroup) -> String {
    let (id, label) = match group {
        ChangeGroup::Staged => (ActionId::Unstage, "unstage all"),
        ChangeGroup::Conflicts => (ActionId::Stage, "mark all resolved"),
        ChangeGroup::Changes | ChangeGroup::Untracked => (ActionId::Stage, "stage all"),
    };
    let key = GIT_STATUS
        .iter()
        .find(|action| action.id == id)
        .map_or_else(String::new, |action| action.key.to_string());
    format!("{RET} fold  {key} {label}  {GROUP_KEYS} group  {FILE_KEYS} file  A-p preview")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use super::*;
    use crate::document::DocumentId;
    use crate::picker::GrepOptions;

    fn kinds() -> [PickerKind; 27] {
        [
            PickerKind::Files {
                root: PathBuf::from("/r"),
            },
            PickerKind::Buffers,
            PickerKind::Commands {
                count: None,
                register: None,
            },
            PickerKind::Jumps,
            PickerKind::Marks,
            PickerKind::Projects,
            PickerKind::Locations {
                title: "references",
            },
            PickerKind::CodeActions,
            PickerKind::CodeLenses,
            PickerKind::Refs {
                mode: RefsMode::Jump,
            },
            PickerKind::Refs {
                mode: RefsMode::Filter,
            },
            PickerKind::Refs {
                mode: RefsMode::Switch {
                    root: PathBuf::from("/r"),
                    commit: None,
                },
            },
            PickerKind::GitStatus {
                root: PathBuf::from("/r"),
            },
            PickerKind::Symbols {
                document: DocumentId(1),
            },
            PickerKind::WorkspaceSymbols {
                document: DocumentId(1),
            },
            PickerKind::Grep {
                root: PathBuf::from("/r"),
                options: GrepOptions::default(),
                frozen: None,
            },
            PickerKind::Grep {
                root: PathBuf::from("/r"),
                options: GrepOptions::default(),
                frozen: Some("x".to_owned()),
            },
            PickerKind::Line {
                document: DocumentId(1),
            },
            PickerKind::Prefixes,
            PickerKind::ServerMessages,
            PickerKind::CommitFiles {
                root: PathBuf::from("/r"),
                id: glyph_git::ObjectId::parse(&"a".repeat(40)).unwrap_or_else(|| panic!()),
                title: "aaaaaaa subject".to_owned(),
            },
            PickerKind::Replace {
                pattern: "a".to_owned(),
                with: "b".to_owned(),
            },
            PickerKind::Stashes {
                root: PathBuf::from("/r"),
            },
            PickerKind::Hierarchy {
                view: HierarchyView::Incoming,
            },
            PickerKind::Review {
                range: ReviewRange::Reviewed,
            },
            PickerKind::Review {
                range: ReviewRange::Answer,
            },
            PickerKind::Review {
                range: ReviewRange::Conversation,
            },
        ]
    }

    /// Keys the picker itself handles before or beside the actions.
    const RESERVED: [&str; 30] = [
        "esc",
        "C-c",
        "tab",
        "S-tab",
        "A-a",
        "A-p",
        "S-up",
        "S-down",
        "S-pageup",
        "S-pagedown",
        "C-up",
        "C-down",
        "down",
        "up",
        "C-n",
        "C-p",
        "pagedown",
        "pageup",
        "backspace",
        "del",
        "left",
        "right",
        "home",
        "end",
        "C-a",
        "C-e",
        "C-u",
        "C-w",
        "space",
        "a",
    ];

    #[test]
    fn every_key_is_unique_in_its_kind_and_no_picker_key() {
        let reserved: Vec<Key> = RESERVED
            .iter()
            .map(|text| Key::parse(text).unwrap_or_else(|err| panic!("{text}: {err}")))
            .collect();
        for kind in kinds() {
            let keys: BTreeSet<Key> = kind.actions().iter().map(|action| action.key).collect();
            assert_eq!(keys.len(), kind.actions().len(), "{kind:?}");
            assert_eq!(kind.actions()[0].key, RET, "{kind:?}");
            for key in &keys {
                assert!(!reserved.contains(key), "{kind:?}: {key}");
            }
        }
        for fold in [
            "A-h", "A-l", "A-H", "A-L", "A-j", "A-k", "A-r", "A-c", "A-w", "A-f",
        ] {
            let fold = Key::parse(fold).unwrap_or_else(|err| panic!("{fold}: {err}"));
            assert!(!reserved.contains(&fold), "{fold}");
            let symbols = PickerKind::Symbols {
                document: DocumentId(1),
            };
            assert!(symbols.action(fold).is_none(), "{fold}");
            for kind in kinds() {
                if let PickerKind::Grep { .. } | PickerKind::GitStatus { .. } = kind {
                    assert!(kind.action(fold).is_none(), "{fold}");
                }
            }
        }
    }

    #[test]
    fn only_place_kinds_send_to_the_list() {
        let sending: Vec<bool> = kinds()
            .iter()
            .map(|kind| kind.action(C_Q).is_some())
            .collect();
        assert_eq!(
            sending,
            [
                false, false, false, true, true, false, true, false, false, false, false, false,
                false, false, false, true, true, false, false, false, false, false, false, false,
                false, false, false
            ]
        );
    }

    #[test]
    fn marks_and_previews_per_kind() {
        let marking: Vec<bool> = kinds().iter().map(PickerKind::marks).collect();
        assert_eq!(
            marking,
            [
                true, true, false, true, true, false, true, false, false, false, false, false,
                true, false, false, true, true, false, false, false, false, true, false, false,
                false, false, false
            ]
        );
        let previews: Vec<bool> = kinds().iter().map(PickerKind::previews).collect();
        assert_eq!(
            previews,
            [
                true, true, true, true, true, false, true, false, false, false, false, false, true,
                true, true, true, true, true, false, true, true, true, true, true, true, true,
                true
            ]
        );
    }

    #[test]
    fn a_group_header_hints_the_staging_key_of_its_group() {
        let hints = ChangeGroup::ALL.map(group_hints);
        assert_eq!(
            hints,
            [
                "ret fold  A-s mark all resolved  A-j/A-k group  A-J/A-K file  A-p preview",
                "ret fold  A-u unstage all  A-j/A-k group  A-J/A-K file  A-p preview",
                "ret fold  A-s stage all  A-j/A-k group  A-J/A-K file  A-p preview",
                "ret fold  A-s stage all  A-j/A-k group  A-J/A-K file  A-p preview",
            ]
        );
    }

    #[test]
    fn a_task_of_the_agent_can_be_stopped() {
        let tasks = PickerKind::AgentTasks { conversation: 1 };
        assert_eq!(tasks.hints(), "ret go to  A-d stop");
        assert!(!tasks.marks());
    }

    #[test]
    fn hints_group_keys_of_one_label() {
        let hints: Vec<String> = kinds().iter().map(PickerKind::hints).collect();
        assert_eq!(
            hints,
            [
                "ret open  C-v/C-s split  tab mark  A-p preview",
                "ret show  C-v/C-s split  tab mark  A-d close  A-w save  A-p preview",
                "ret run  A-p preview",
                "ret go to  C-v/C-s split  tab mark  C-q list  A-d remove  A-p preview",
                "ret go to  C-v/C-s split  tab mark  C-q list  A-d delete  A-p preview",
                "ret open  C-o new window  A-d forget",
                "ret go to  C-v/C-s split  tab mark  C-q list  A-J/A-K file  A-p preview",
                "ret apply",
                "ret run",
                "ret go to",
                "ret show",
                "ret switch  A-d delete  A-r rename",
                "ret open  C-v/C-s split  tab mark  A-s stage  A-u unstage  A-h/A-l fold  A-H/A-L all  A-j/A-k group  A-J/A-K file  A-p preview",
                "ret go to  C-v/C-s split  A-h/A-l fold  A-H/A-L all  A-p preview",
                "ret go to  C-v/C-s split  A-p preview",
                "ret go to  C-v/C-s split  tab mark  C-q list  A-R replace  A-r regex  A-c case  A-w word  A-f freeze  A-J/A-K file  A-p preview",
                "ret go to  C-v/C-s split  tab mark  C-q list  A-R replace  A-f search  A-J/A-K file  A-p preview",
                "ret go to  A-p preview",
                "ret type",
                "ret copy  A-p preview",
                "ret open  A-h/A-l fold  A-H/A-L all  A-J/A-K file  A-p preview",
                "ret apply all  tab mark  A-d drop  A-J/A-K file  A-p preview",
                "ret apply  A-P pop  A-d drop  A-p preview",
                "ret go to  C-v/C-s split  A-o outgoing  A-h/A-l fold  A-H/A-L all  A-p preview",
                "ret open  A-o last answer  A-h/A-l fold  A-H/A-L all  A-J/A-K file  A-p preview",
                "ret open  A-o whole conversation  A-h/A-l fold  A-H/A-L all  A-J/A-K file  A-p preview",
                "ret open  A-o since last review  A-h/A-l fold  A-H/A-L all  A-J/A-K file  A-p preview",
            ]
        );
    }
}
