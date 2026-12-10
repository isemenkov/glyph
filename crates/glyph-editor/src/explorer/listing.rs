use std::path::Path;

use super::Listing;
use super::entry::DirEntry;
use super::rows::{git_cell, mark_cells, name_style};
use crate::editor::Editor;
use crate::git::Repo;
use crate::git::explorer::GitMarks;
use crate::picker::{Cell, CellStyle, Item, PickerId, PickerKind, Ranked, Target};
use crate::request::{Request, SearchRequest};

impl Editor {
    /// Lists the directory again, its rows kept until the answer and the
    /// selection on its path; the previews are read again. Nothing in a
    /// deep search.
    pub fn refresh_explorer(&mut self) {
        self.in_every_window(Self::refresh_explorer_here);
    }

    pub(crate) fn refresh_explorer_here(&mut self) {
        let Some(explorer) = &mut self.window.explorer else {
            return;
        };
        if explorer.deep() {
            return;
        }
        let request = explorer.relist();
        self.requests.push(request);
        self.forget_previews();
    }

    /// Lists the directory again when `path` is in it or below it.
    pub(crate) fn refresh_explorer_for(&mut self, path: &Path) {
        self.in_every_window(|editor| {
            if editor
                .window
                .explorer
                .as_ref()
                .is_some_and(|explorer| path.starts_with(&explorer.dir))
            {
                editor.refresh_explorer_here();
            }
        });
    }

    /// Reads the git state of the explorer's rows again.
    pub fn refresh_explorer_git(&mut self) {
        self.in_every_window(Self::refresh_explorer_git_here);
    }

    pub(crate) fn refresh_explorer_git_here(&mut self) {
        if let Some(explorer) = &mut self.window.explorer {
            let request = explorer.read_git();
            self.requests.push(request);
        }
    }

    /// Reads the explorer's git state again when `path` can be in its
    /// repository.
    pub(crate) fn refresh_explorer_git_for(&mut self, path: &Path) {
        self.in_every_window(|editor| {
            let covers = editor.window.explorer.as_ref().is_some_and(|explorer| {
                explorer
                    .git
                    .as_ref()
                    .is_none_or(|git| path.starts_with(git.root()))
            });
            if covers {
                editor.refresh_explorer_git_here();
            }
        });
    }

    /// The answer to `GitRequest::ExplorerStatus`: the repository and its
    /// status, `None` outside one or when it could not be read. Dropped
    /// unless it is the open explorer's newest read. True when taken.
    pub(crate) fn explorer_git_status_here(
        &mut self,
        explorer: PickerId,
        generation: u64,
        status: Option<(Repo, glyph_git::Status)>,
    ) -> bool {
        let Some(open) = &mut self.window.explorer else {
            return false;
        };
        if open.id != explorer || open.git_read != generation {
            return false;
        }
        open.set_git(status.map(|(repo, status)| GitMarks::new(repo, &status.entries)));
        true
    }

    /// Entries listed for `FileRequest::ListDir`, in their order, added to the
    /// open explorer's rows when they are its newest listing; `done` once
    /// the listing ended. True when taken.
    pub(crate) fn explorer_listed_here(
        &mut self,
        explorer: PickerId,
        generation: u64,
        entries: Vec<DirEntry>,
        done: bool,
    ) -> bool {
        let Some(open) = &self.window.explorer else {
            return false;
        };
        if open.id != explorer || open.listed != generation || open.deep() {
            return false;
        }
        let dir = open.dir.clone();
        let (items, dirs) = self.entry_items(&dir, entries);
        if let Some(open) = &mut self.window.explorer {
            open.append(items, dirs, done);
        }
        true
    }

    /// The directory of `FileRequest::ListDir` could not be read. True when
    /// taken.
    pub(crate) fn explorer_list_failed_here(
        &mut self,
        explorer: PickerId,
        generation: u64,
        message: &str,
    ) -> bool {
        let Some(open) = &mut self.window.explorer else {
            return false;
        };
        if open.id != explorer || open.listed != generation || open.deep() {
            return false;
        }
        if open.dir.as_os_str().is_empty() {
            open.failed(message.to_owned());
        } else {
            let dir = open.dir.display().to_string();
            open.failed(format!("cannot read {dir}: {message}"));
        }
        true
    }

    /// Files listed for the deep search's `SearchRequest::ListFiles`, relative
    /// to the directory. True when taken.
    pub(crate) fn explorer_files(&mut self, id: PickerId, labels: Vec<String>, done: bool) -> bool {
        let Some(open) = &self.window.explorer else {
            return false;
        };
        if open.deep != Some(id) {
            return false;
        }
        let dir = open.dir.clone();
        let marks = self.explorer_marks(&dir, true);
        let dirs = vec![false; labels.len()];
        let items = labels
            .into_iter()
            .map(|label| {
                let [open, errors, warnings] = mark_cells(marks.get(&label).copied());
                let path = dir.join(&label);
                let mark = self.explorer_git_mark(&path);
                Item::new(
                    [
                        Cell::file_icon(&label),
                        Cell::new(label, name_style(false, mark), true),
                        Cell::styled("", CellStyle::Dim),
                        git_cell(mark),
                        open,
                        errors,
                        warnings,
                    ],
                    Target::Path(path),
                )
            })
            .collect();
        if let Some(open) = &mut self.window.explorer {
            open.append(items, dirs, done);
        }
        true
    }

    /// The deep search's listing failed; what it listed stays.
    pub(crate) fn explorer_files_failed(&mut self, id: PickerId, message: &str) -> bool {
        let Some(open) = &mut self.window.explorer else {
            return false;
        };
        if open.deep != Some(id) {
            return false;
        }
        open.listing = Listing::Done;
        self.set_message(format!("cannot list files: {message}"));
        true
    }

    pub(crate) fn explorer_ranked(
        &mut self,
        explorer: PickerId,
        generation: u64,
        ranked: Ranked,
    ) -> bool {
        match &mut self.window.explorer {
            Some(open) if open.id == explorer => open.take_ranking(generation, ranked),
            _ => false,
        }
    }

    pub(crate) fn queue_explorer_ranking(&mut self) {
        let Some(explorer) = &mut self.window.explorer else {
            return;
        };
        if let Some((generation, query)) = explorer.wanted_ranking() {
            self.requests
                .push(Request::Search(SearchRequest::RankPicker {
                    picker: explorer.id,
                    generation,
                    query,
                    kind: PickerKind::Files {
                        root: explorer.dir.clone(),
                    },
                    items: explorer.items.clone(),
                    narrow: explorer
                        .ranked
                        .as_ref()
                        .map(|(_, ranked)| ranked.narrow.clone()),
                }));
        }
    }
}
