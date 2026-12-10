use std::path::{Path, PathBuf};

use super::{EditKind, Explorer, ExplorerMode, RowEdit, Taken};
use crate::editor::Editor;
use crate::file_ops::{FileOp, Plan, check_name, extension_start, free_name};
use crate::line::LineInput;

impl Explorer {
    fn start_edit(&mut self, kind: EditKind, text: &str, cursor: Option<usize>) {
        let mut input = LineInput::default();
        input.set(text.to_owned());
        if let Some(cursor) = cursor {
            input.home();
            for _ in 0..cursor {
                input.right();
            }
        }
        self.edit = Some(RowEdit {
            input,
            kind,
            error: None,
        });
        self.mode = ExplorerMode::Edit;
        self.check_edit();
        self.show_selected();
    }

    pub(super) fn end_edit(&mut self) {
        self.edit = None;
        self.mode = ExplorerMode::Rows;
        self.show_selected();
    }

    pub(super) fn edit_line(&mut self, change: impl FnOnce(&mut LineInput)) {
        if let Some(edit) = &mut self.edit {
            change(&mut edit.input);
        }
        self.check_edit();
    }

    /// Checks the typed name against the rules and the listed entries.
    fn check_edit(&mut self) {
        let Some(edit) = &self.edit else {
            return;
        };
        let text = edit.input.text().to_owned();
        let own = match &edit.kind {
            EditKind::Rename { from } => from.file_name().and_then(|name| name.to_str()),
            EditKind::Create | EditKind::Paste { .. } => None,
        }
        .map(str::to_owned);
        let error = check_name(&text).err().or_else(|| {
            if own.as_deref() == Some(text.as_str()) {
                return None;
            }
            let trimmed = text.trim_end_matches('/');
            let (first, below) = match trimmed.split_once('/') {
                Some((first, _)) => (first, true),
                None => (trimmed, false),
            };
            match self.listed(first) {
                Some(_) if !below => Some(format!("{first} already exists")),
                Some(false) => Some(format!("{first} is not a directory")),
                _ => None,
            }
        });
        if let Some(edit) = &mut self.edit {
            edit.error = error;
        }
    }
}

impl Editor {
    /// The status bar says why the typed name cannot be used.
    pub(super) fn say_edit_error(&mut self) {
        let error = self
            .window
            .explorer
            .as_ref()
            .and_then(Explorer::edit_row)
            .and_then(|row| row.error)
            .map(str::to_owned);
        if let Some(error) = error {
            self.set_message(error);
        }
    }

    /// Whether a file operation can start here; says why not.
    fn explorer_ready(&mut self) -> bool {
        let Some(explorer) = &self.window.explorer else {
            return false;
        };
        if explorer.deep() {
            self.set_message("leave the deep search first");
            return false;
        }
        if self.file_ops_running() {
            self.set_message("another file operation is running");
            return false;
        }
        true
    }

    pub(super) fn explorer_create(&mut self) {
        if !self.explorer_ready() {
            return;
        }
        if let Some(explorer) = &mut self.window.explorer {
            explorer.start_edit(EditKind::Create, "", None);
        }
    }

    pub(super) fn explorer_rename(&mut self, end: bool) {
        if !self.explorer_ready() {
            return;
        }
        let Some(explorer) = &mut self.window.explorer else {
            return;
        };
        let Some((path, dir)) = explorer
            .selected_path()
            .map(|(path, dir)| (path.to_path_buf(), dir))
        else {
            return;
        };
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        let name = name.to_owned();
        let cursor = (!end && !dir).then(|| extension_start(&name));
        explorer.start_edit(EditKind::Rename { from: path }, &name, cursor);
    }

    /// `ret` in a row edit: the entry is made, renamed or pasted under
    /// the typed name; a name that cannot be used is refused.
    pub(super) fn explorer_apply(&mut self) {
        let Some(explorer) = &mut self.window.explorer else {
            return;
        };
        let Some(edit) = explorer.edit.clone() else {
            return;
        };
        if let Some(error) = edit.error {
            self.set_message(error);
            return;
        }
        let text = edit.input.text().to_owned();
        let dir = explorer.dir.clone();
        let trimmed = text.trim_end_matches('/');
        let target = dir.join(trimmed);
        let first = trimmed.split('/').next().unwrap_or(trimmed);
        let select = Some(dir.join(first));
        let op = match edit.kind {
            EditKind::Create => FileOp::Create {
                path: target,
                dir: text.ends_with('/'),
            },
            EditKind::Rename { from } if from == target => {
                explorer.end_edit();
                return;
            }
            EditKind::Rename { from } if trimmed.contains('/') => FileOp::Move { from, to: target },
            EditKind::Rename { from } => FileOp::Rename { from, to: target },
            EditKind::Paste { from, copy: true } => FileOp::Copy { from, to: target },
            EditKind::Paste { from, copy: false } => FileOp::Move { from, to: target },
        };
        explorer.end_edit();
        self.start_file_ops(Plan {
            ops: vec![op],
            select,
            ..Plan::default()
        });
    }

    pub(super) fn explorer_take(&mut self, copy: bool) {
        let Some(explorer) = &self.window.explorer else {
            return;
        };
        let paths = explorer.chosen();
        if paths.is_empty() {
            return;
        }
        self.explorer_taken = Some(Taken { paths, copy });
    }

    /// Pastes the taken entries into the directory shown: a name taken
    /// there gets the next free suffix, or for one entry the suffixed
    /// name to edit first.
    pub(super) fn explorer_paste(&mut self) {
        if !self.explorer_ready() {
            return;
        }
        let Some(taken) = self.explorer_taken.clone() else {
            self.set_message("nothing taken; y or x takes the marked rows");
            return;
        };
        let Some(explorer) = &mut self.window.explorer else {
            return;
        };
        let dir = explorer.dir.clone();
        let mut ops = Vec::new();
        let mut notes = Vec::new();
        let mut used: Vec<String> = Vec::new();
        let mut here = Vec::new();
        for (from, is_dir) in &taken.paths {
            let is_dir = *is_dir;
            let Some(name) = from.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !taken.copy && from.parent() == Some(dir.as_path()) {
                here.push(name.to_owned());
                continue;
            }
            let busy = |candidate: &str| {
                explorer.listed(candidate).is_some() || used.iter().any(|used| used == candidate)
            };
            let name = if busy(name) {
                let free = free_name(name, is_dir, busy);
                if taken.paths.len() == 1 {
                    explorer.start_edit(
                        EditKind::Paste {
                            from: from.clone(),
                            copy: taken.copy,
                        },
                        &free,
                        Some(extension_start(&free).min(free.chars().count())),
                    );
                    self.explorer_taken = None;
                    explorer.clear_marks();
                    return;
                }
                notes.push(format!("{name} as {free}"));
                free
            } else {
                name.to_owned()
            };
            used.push(name.clone());
            let to = dir.join(&name);
            ops.push(if taken.copy {
                FileOp::Copy {
                    from: from.clone(),
                    to,
                }
            } else {
                FileOp::Move {
                    from: from.clone(),
                    to,
                }
            });
        }
        if ops.is_empty() {
            if let Some(name) = here.first() {
                self.set_message(format!("{name} is already here"));
            }
            return;
        }
        let select = ops.first().map(|op| op.target().to_path_buf());
        explorer.clear_marks();
        self.explorer_taken = None;
        self.start_file_ops(Plan {
            ops,
            notes,
            select,
            ..Plan::default()
        });
    }

    /// Asks before trashing the marked rows, else the selected one; the
    /// row after them is selected once they are gone.
    pub(super) fn explorer_delete(&mut self) {
        if self.file_ops_running() {
            self.set_message("another file operation is running");
            return;
        }
        let Some(explorer) = &self.window.explorer else {
            return;
        };
        let paths: Vec<PathBuf> = explorer
            .chosen()
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        let select = explorer.selected().and_then(|selected| {
            (selected..explorer.len())
                .chain((0..selected).rev())
                .filter_map(|n| explorer.item_of(n))
                .filter_map(|item| explorer.path_of(item))
                .find(|path| !paths.iter().any(|gone| path.starts_with(gone)))
                .map(Path::to_path_buf)
        });
        self.ask_trash(paths, select);
    }
}
