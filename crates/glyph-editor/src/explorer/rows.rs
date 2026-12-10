use std::collections::HashMap;
use std::path::{Component, Path};

use super::entry::{DirEntry, EntryKind};
use super::{EXPLORER_COLUMNS, LINK_ARROW};
use crate::editor::Editor;
use crate::file_icon::FileIcon;
use crate::git::explorer::GitMark;
use crate::picker::{Cell, CellStyle, Item, Target};

pub(super) fn widen(widths: &mut Vec<usize>, items: &[Item]) {
    crate::picker::widen(widths, &EXPLORER_COLUMNS, items);
}

/// What the rows mark of the documents at or below one entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Marks {
    modified: bool,
    errors: usize,
    warnings: usize,
}

pub(super) fn name_style(dir: bool, mark: Option<GitMark>) -> CellStyle {
    let plain = if dir {
        CellStyle::Dir
    } else {
        CellStyle::Normal
    };
    mark.map_or(plain, GitMark::name_style)
}

pub(super) fn git_cell(mark: Option<GitMark>) -> Cell {
    mark.map_or_else(
        || Cell::styled("", CellStyle::Normal),
        |mark| Cell::styled(mark.letter(), CellStyle::Git(mark)),
    )
}

fn counted(letter: char, n: usize, style: CellStyle) -> Cell {
    let text = if n == 0 {
        String::new()
    } else {
        format!("{letter}{n}")
    };
    Cell::styled(text, style)
}

pub(super) fn mark_cells(marks: Option<Marks>) -> [Cell; 3] {
    let open = match marks {
        Some(Marks { modified: true, .. }) => Cell::styled("●+", CellStyle::Modified),
        Some(_) => Cell::styled("●", CellStyle::Dim),
        None => Cell::styled("", CellStyle::Normal),
    };
    let marks = marks.unwrap_or_default();
    [
        open,
        counted('E', marks.errors, CellStyle::Error),
        counted('W', marks.warnings, CellStyle::Warning),
    ]
}

/// The name of the entry of `dir` that `path` is or lies under.
pub(super) fn first_name(dir: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(dir).ok()?;
    match rest.components().next()? {
        Component::Normal(name) => name.to_str().map(str::to_owned),
        _ => None,
    }
}

impl Editor {
    /// The marks of the open documents at or below each entry of `dir`
    /// by its name, or by its path relative to `dir` in a deep search.
    pub(super) fn explorer_marks(&self, dir: &Path, deep: bool) -> HashMap<String, Marks> {
        let mut marks: HashMap<String, Marks> = HashMap::new();
        for doc in self.documents.values() {
            let Some(path) = doc.path() else {
                continue;
            };
            let key = if deep {
                path.strip_prefix(dir)
                    .ok()
                    .and_then(Path::to_str)
                    .map(str::to_owned)
            } else {
                first_name(dir, path)
            };
            let Some(key) = key else {
                continue;
            };
            let count = |severity| {
                doc.diagnostics()
                    .iter()
                    .filter(|diagnostic| diagnostic.severity == severity)
                    .count()
            };
            let entry = marks.entry(key).or_default();
            entry.modified |= doc.is_modified();
            entry.errors += count(crate::Severity::Error);
            entry.warnings += count(crate::Severity::Warning);
        }
        marks
    }

    pub(super) fn explorer_git_mark(&self, path: &Path) -> Option<GitMark> {
        self.window.explorer.as_ref()?.git_mark(path)
    }

    pub(super) fn entry_items(&self, dir: &Path, entries: Vec<DirEntry>) -> (Vec<Item>, Vec<bool>) {
        let marks = self.explorer_marks(dir, false);
        entries
            .into_iter()
            .map(|entry| {
                let is_dir = entry.kind == EntryKind::Dir;
                let path = dir.join(&entry.name);
                let mark = self.explorer_git_mark(&path);
                let icon = FileIcon::for_name(&entry.name, is_dir);
                let link = entry
                    .link
                    .as_ref()
                    .map_or_else(String::new, |link| format!("{LINK_ARROW}{link}"));
                let [open, errors, warnings] = mark_cells(marks.get(&entry.name).copied());
                let item = Item::new(
                    [
                        Cell::icon(icon),
                        Cell::new(entry.name, name_style(is_dir, mark), true),
                        Cell::styled(link, CellStyle::Dim),
                        git_cell(mark),
                        open,
                        errors,
                        warnings,
                    ],
                    Target::Path(path),
                );
                (item, is_dir)
            })
            .unzip()
    }
}
