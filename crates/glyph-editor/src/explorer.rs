//! The file explorer: one directory at a
//! time over the panes, `/` to filter it, `tab` to search every file
//! below it, the picker's preview beside it, each entry's git state and
//! marks for open documents and their diagnostics.

mod edit;
mod entry;
mod keys;
mod listing;
mod rows;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::editor::Editor;
use crate::error::EditorError;
use crate::git::Repo;
use crate::git::explorer::{GitMark, GitMarks};
use crate::input::printable;
use crate::layout::Axis;
use crate::line::LineInput;
use crate::mode::Mode;
use crate::picker::{Align, CellChar, Column, Cut, Item, Items, PickerId, Ranked, Target};
use crate::request::{FileRequest, GitRequest, Place, Request};
pub use entry::{DirEntry, EntryKind, natural_cmp, sort_entries};
use rows::{git_cell, name_style, widen};

/// The hint row.
pub const EXPLORER_HINTS: &str = "ret open  h up  / filter  tab deep  v preview  ? keys";

/// Every key, as `?` lists them in the rows: the keys, then what they do.
pub const EXPLORER_KEYS: &[(&str, &str)] = &[
    ("j k  down up  C-n C-p", "next / previous row"),
    ("g g  G  home end", "first / last row"),
    ("C-d C-u  pagedown pageup", "half page / page down, up"),
    ("l  right  ret", "enter the directory, open the file"),
    ("C-v  C-s", "open the file in a split right / below"),
    (
        "h  left  backspace",
        "up to the parent, out of the deep search",
    ),
    ("/", "filter: ret keeps it, esc clears it"),
    ("tab", "search every file below"),
    ("v  A-p", "preview"),
    ("a", "new file; a name ending in / makes a directory"),
    (
        "r  R",
        "rename, the caret before the extension / at the end",
    ),
    ("space  A-a", "mark the row / every row shown"),
    (
        "y  x",
        "take the marked rows, else the row, to copy / to move",
    ),
    ("p", "paste what was taken into this directory"),
    ("d", "trash the marked rows, else the row"),
    ("S-up S-down  S-pageup S-pagedown", "scroll the preview"),
    (".", "hidden and ignored entries"),
    (
        "~  -  _",
        "home, the document's directory, the project root",
    ),
    (
        "q  esc  C-c",
        "close; esc first leaves an edit, a filter, what was taken",
    ),
];

/// The keys there are while files can be added for an agent, as
/// `EXPLORER_KEYS`.
pub const EXPLORER_AGENT_KEYS: &[(&str, &str)] = &[(
    "i  I",
    "add the marked rows, else the row, to Claude / and go there",
)];

/// The cells of a row: the entry's type icon (`▸` for a directory with
/// icons off), the name, a symlink's target, the git state, `●` open or
/// `●+` modified, errors and warnings counted.
pub const EXPLORER_COLUMNS: [Column; 7] = [
    Column {
        max: Some(1),
        cut: Cut::Right,
        fill: false,
        align: Align::Left,
        inline: false,
        icon: true,
        name: None,
    },
    Column {
        max: None,
        cut: Cut::Left,
        fill: true,
        align: Align::Left,
        inline: false,
        icon: false,
        name: Some("name"),
    },
    Column {
        max: Some(32),
        cut: Cut::Left,
        fill: false,
        align: Align::Left,
        inline: false,
        icon: false,
        name: None,
    },
    Column {
        max: Some(1),
        cut: Cut::Right,
        fill: false,
        align: Align::Left,
        inline: false,
        icon: false,
        name: None,
    },
    Column {
        max: Some(2),
        cut: Cut::Right,
        fill: false,
        align: Align::Left,
        inline: false,
        icon: false,
        name: None,
    },
    Column {
        max: Some(6),
        cut: Cut::Right,
        fill: false,
        align: Align::Left,
        inline: false,
        icon: false,
        name: None,
    },
    Column {
        max: Some(6),
        cut: Cut::Right,
        fill: false,
        align: Align::Left,
        inline: false,
        icon: false,
        name: None,
    },
];

const NAME_COLUMN: usize = 1;

const GIT_COLUMN: usize = 3;

const LINK_ARROW: &str = "→ ";

/// Where the listing for the rows is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Listing {
    Done,
    /// More rows are coming.
    Coming,
    /// Asked again: the rows shown stay until the first answer replaces
    /// them.
    Replacing,
}

/// Whether row keys, the filter line or a row's name get the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerMode {
    Rows,
    Filter,
    /// A new entry's or a renamed one's name is typed in its row.
    Edit,
}

/// What the row being edited makes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum EditKind {
    Create,
    Rename {
        from: PathBuf,
    },
    /// A taken entry pasted under another name, its own being taken here.
    Paste {
        from: PathBuf,
        copy: bool,
    },
}

/// A name typed in a row, and why it cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RowEdit {
    input: LineInput,
    kind: EditKind,
    error: Option<String>,
}

/// The row being edited as the explorer draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditRow<'a> {
    pub text: &'a str,
    /// In chars from the start of `text`.
    pub cursor: usize,
    /// The row number: the selected row for a rename, the new row's for
    /// a new or pasted entry.
    pub row: usize,
    /// Whether the row is a new one under the selected row.
    pub inserted: bool,
    /// Why the name cannot be used.
    pub error: Option<&'a str>,
}

/// What a key asks of the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Done,
    Close,
    Open(PathBuf, Option<Axis>),
    Enter(PathBuf),
    Up,
    Home,
    DocumentDir,
    Root,
    ToggleDeep,
    TogglePreview,
    ToggleHidden,
    PreviewLines(isize),
    PreviewPages(isize),
    Create,
    Rename {
        end: bool,
    },
    Apply,
    Take {
        copy: bool,
    },
    Paste,
    Delete,
    /// Give the chosen entries to the agent, `show`ing its conversation.
    ForAgent {
        show: bool,
    },
    Escape,
    Answer(bool),
    Edited,
    Other,
}

/// The open explorer: the directory listed, its rows and the filter.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct Explorer {
    id: PickerId,
    dir: PathBuf,
    items: Items,
    /// Per item, whether it is a directory.
    dirs: Vec<bool>,
    widths: Vec<usize>,
    listing: Listing,
    /// The generation of the newest `FileRequest::ListDir` for the rows.
    listed: u64,
    error: Option<String>,
    filter: Option<LineInput>,
    mode: ExplorerMode,
    /// The id of the deep search's `SearchRequest::ListFiles` while it shows.
    pub(crate) deep: Option<PickerId>,
    ranked: Option<(u64, Ranked)>,
    generation: u64,
    asked: u64,
    selected: usize,
    scroll: usize,
    /// The rows under the path bar.
    room: usize,
    hidden: bool,
    help: bool,
    /// `g` was pressed, waiting for the second `g`.
    g: bool,
    /// The row to select when its item comes.
    keep: Option<PathBuf>,
    /// The preview's scroll and the item it is for.
    preview: Option<(usize, isize)>,
    /// The marked entries and whether each is a directory, kept through
    /// filters and listings.
    marks: BTreeMap<PathBuf, bool>,
    edit: Option<RowEdit>,
    /// The question the next key answers, shown in the hint row.
    question: Option<String>,
    /// The git state of the repository holding the directory.
    git: Option<GitMarks>,
    /// The generation of the newest `GitRequest::ExplorerStatus`.
    git_read: u64,
    opened: Opened,
    /// Whether its entries can be added for an agent.
    for_agent: bool,
}

/// What the explorer was opened on, for opening it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opened {
    Dir,
    /// The working directory, for a document without a path.
    Working,
}

impl Explorer {
    fn new(id: PickerId, dir: PathBuf, hidden: bool, room: usize) -> Self {
        Self {
            id,
            dir,
            items: Items::default(),
            dirs: Vec::new(),
            widths: Vec::new(),
            listing: Listing::Done,
            listed: 0,
            error: None,
            filter: None,
            mode: ExplorerMode::Rows,
            deep: None,
            ranked: None,
            generation: 0,
            asked: 0,
            selected: 0,
            scroll: 0,
            room,
            hidden,
            help: false,
            g: false,
            keep: None,
            preview: None,
            marks: BTreeMap::new(),
            edit: None,
            question: None,
            git: None,
            git_read: 0,
            opened: Opened::Dir,
            for_agent: false,
        }
    }

    /// The request reading the git state for the rows.
    pub(crate) fn read_git(&mut self) -> Request {
        self.git_read += 1;
        Request::Git(GitRequest::ExplorerStatus {
            explorer: self.id,
            generation: self.git_read,
            dir: self.dir.clone(),
        })
    }

    /// Whether the git state read covers the directory listed.
    fn git_covers(&self) -> bool {
        self.git
            .as_ref()
            .is_some_and(|git| self.dir.starts_with(git.root()))
    }

    fn git_mark(&self, path: &Path) -> Option<GitMark> {
        self.git.as_ref()?.get(path)
    }

    /// Takes the git state read and marks the rows shown with it.
    fn set_git(&mut self, git: Option<GitMarks>) {
        self.git = git;
        let mut n = 0;
        let items = self.items.map(|item| {
            let dir = self.is_dir(n);
            n += 1;
            let mark = match &item.target {
                Target::Path(path) => self.git_mark(path),
                _ => None,
            };
            let mut item = item.clone();
            let cells = Arc::make_mut(&mut item.cells);
            if let Some(name) = cells.get_mut(NAME_COLUMN) {
                name.style = name_style(dir, mark);
            }
            if let Some(cell) = cells.get_mut(GIT_COLUMN) {
                *cell = git_cell(mark);
            }
            item
        });
        self.items = items;
        self.widths.clear();
        for item in self.items.iter() {
            crate::picker::widen(
                &mut self.widths,
                &EXPLORER_COLUMNS,
                std::slice::from_ref(item),
            );
        }
    }

    /// Whether the item at `item` is marked.
    #[must_use]
    pub fn is_marked(&self, item: usize) -> bool {
        match self.items.get(item).map(|item| &item.target) {
            Some(Target::Path(path)) => self.marks.contains_key(path),
            _ => false,
        }
    }

    #[must_use]
    pub fn marked_count(&self) -> usize {
        self.marks.len()
    }

    /// The question the next key answers: `y` for yes.
    #[must_use]
    pub fn question(&self) -> Option<&str> {
        self.question.as_deref()
    }

    pub(crate) fn set_question(&mut self, question: Option<String>) {
        self.question = question;
    }

    /// The row whose name is being typed.
    #[must_use]
    pub fn edit_row(&self) -> Option<EditRow<'_>> {
        let edit = self.edit.as_ref()?;
        let inserted = !matches!(edit.kind, EditKind::Rename { .. });
        let row = match (inserted, self.selected()) {
            (false, Some(row)) => row,
            (false, None) => return None,
            (true, Some(row)) => row + 1,
            (true, None) => 0,
        };
        Some(EditRow {
            text: edit.input.text(),
            cursor: edit.input.cursor(),
            row,
            inserted,
            error: edit.error.as_deref(),
        })
    }

    /// The hint row.
    #[must_use]
    pub fn hints(&self) -> String {
        if self.for_agent {
            format!("{EXPLORER_HINTS}  i add to Claude")
        } else {
            EXPLORER_HINTS.to_owned()
        }
    }

    /// Every key and what it does, as `?` lists them.
    pub fn keys(&self) -> impl Iterator<Item = &'static (&'static str, &'static str)> {
        let more = if self.for_agent {
            EXPLORER_AGENT_KEYS
        } else {
            &[]
        };
        EXPLORER_KEYS.iter().chain(more)
    }

    fn path_of(&self, item: usize) -> Option<&Path> {
        match &self.items.get(item)?.target {
            Target::Path(path) => Some(path),
            _ => None,
        }
    }

    /// The marked entries in order, else the selected one, each with
    /// whether it is a directory.
    fn chosen(&self) -> Vec<(PathBuf, bool)> {
        if self.marks.is_empty() {
            self.selected_path()
                .map_or_default(|(path, dir)| vec![(path.to_path_buf(), dir)])
        } else {
            self.marks
                .iter()
                .map(|(path, &dir)| (path.clone(), dir))
                .collect()
        }
    }

    fn toggle_mark(&mut self) {
        let Some((path, dir)) = self
            .selected_path()
            .map(|(path, dir)| (path.to_path_buf(), dir))
        else {
            return;
        };
        if self.marks.remove(&path).is_none() {
            self.marks.insert(path, dir);
        }
        self.step_by(1);
    }

    fn mark_all(&mut self) {
        let shown: Vec<(PathBuf, bool)> = (0..self.len())
            .filter_map(|n| self.item_of(n))
            .filter_map(|item| Some((self.path_of(item)?.to_path_buf(), self.is_dir(item))))
            .collect();
        if shown.iter().all(|(path, _)| self.marks.contains_key(path)) {
            for (path, _) in &shown {
                self.marks.remove(path);
            }
        } else {
            self.marks.extend(shown);
        }
    }

    pub(crate) fn clear_marks(&mut self) {
        self.marks.clear();
    }

    pub(crate) fn clear_marks_of<'a>(&mut self, paths: impl Iterator<Item = &'a Path>) {
        for path in paths {
            self.marks.remove(path);
        }
    }

    /// Whether an entry named `name` is listed.
    fn listed(&self, name: &str) -> Option<bool> {
        (0..self.items.len()).find_map(|item| {
            let path = self.path_of(item)?;
            (path.file_name()? == name).then(|| self.is_dir(item))
        })
    }

    #[must_use]
    pub const fn id(&self) -> PickerId {
        self.id
    }

    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    #[must_use]
    pub const fn mode(&self) -> ExplorerMode {
        self.mode
    }

    /// The filter typed or kept, shown in its row; `None` hides the row.
    #[must_use]
    pub fn filter(&self) -> Option<&str> {
        self.filter.as_ref().map(LineInput::text)
    }

    /// In chars from the start of the filter.
    #[must_use]
    pub fn filter_cursor(&self) -> usize {
        self.filter.as_ref().map_or(0, LineInput::cursor)
    }

    fn query(&self) -> &str {
        self.filter().unwrap_or("")
    }

    /// Whether the rows are every file below the directory.
    #[must_use]
    pub const fn deep(&self) -> bool {
        self.deep.is_some()
    }

    #[must_use]
    pub const fn hidden(&self) -> bool {
        self.hidden
    }

    /// Whether the rows show the key list.
    #[must_use]
    pub const fn help(&self) -> bool {
        self.help
    }

    /// Why the directory could not be read.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    #[must_use]
    pub const fn items(&self) -> &Items {
        &self.items
    }

    /// The widest cell of each column, cut to its `max`.
    #[must_use]
    pub fn widths(&self) -> &[usize] {
        &self.widths
    }

    /// Whether more rows are coming or those shown are not yet for the
    /// filter.
    #[must_use]
    pub fn is_stale(&self) -> bool {
        self.listing != Listing::Done
            || (!self.query().is_empty() && self.shown_generation() < self.generation)
    }

    /// Whether the directory is listed and has no entries.
    #[must_use]
    pub fn is_empty_dir(&self) -> bool {
        self.listing == Listing::Done && self.items.is_empty() && self.error.is_none()
    }

    fn shown_generation(&self) -> u64 {
        self.ranked
            .as_ref()
            .map_or(0, |(generation, _)| *generation)
    }

    fn ranking(&self) -> Option<&Ranked> {
        if self.query().is_empty() {
            return None;
        }
        self.ranked.as_ref().map(|(_, ranked)| ranked)
    }

    /// The rows shown.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ranking()
            .map_or(self.items.len(), |ranked| ranked.rows.len())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many items the rows come from: all the filter matched, or
    /// every item.
    #[must_use]
    pub fn matched(&self) -> usize {
        self.ranking()
            .map_or(self.items.len(), |ranked| ranked.total)
    }

    /// Row `n`'s item and its matched chars.
    #[must_use]
    pub fn row(&self, n: usize) -> Option<(&Item, &[CellChar])> {
        match self.ranking() {
            Some(ranked) => {
                let row = ranked.rows.get(n)?;
                Some((self.items.get(row.item)?, row.indices.as_slice()))
            }
            None => Some((self.items.get(n)?, &[])),
        }
    }

    /// The index in `items` of row `n`'s item.
    #[must_use]
    pub fn item_of(&self, n: usize) -> Option<usize> {
        match self.ranking() {
            Some(ranked) => ranked.rows.get(n).map(|row| row.item),
            None => (n < self.items.len()).then_some(n),
        }
    }

    fn row_of(&self, item: usize) -> Option<usize> {
        match self.ranking() {
            Some(ranked) => ranked.rows.iter().position(|row| row.item == item),
            None => (item < self.items.len()).then_some(item),
        }
    }

    /// Whether the item at `item` is a directory.
    #[must_use]
    pub fn is_dir(&self, item: usize) -> bool {
        self.dirs.get(item).copied().unwrap_or(false)
    }

    /// The selected row; `None` without rows.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        (self.selected < self.len()).then_some(self.selected)
    }

    #[must_use]
    pub const fn scroll(&self) -> usize {
        self.scroll
    }

    /// The rows shown at once: the room under the path bar, the filter
    /// row left out.
    #[must_use]
    pub fn height(&self) -> usize {
        let inserted = self
            .edit
            .as_ref()
            .is_some_and(|edit| !matches!(edit.kind, EditKind::Rename { .. }));
        self.room
            .saturating_sub(usize::from(self.filter.is_some()))
            .saturating_sub(usize::from(inserted))
            .max(1)
    }

    /// The selected row's path and whether it is a directory.
    #[must_use]
    pub fn selected_path(&self) -> Option<(&Path, bool)> {
        let item = self.item_of(self.selected()?)?;
        match &self.items.get(item)?.target {
            Target::Path(path) => Some((path, self.is_dir(item))),
            _ => None,
        }
    }

    fn selected_item(&self) -> Option<usize> {
        self.item_of(self.selected()?)
    }

    pub(crate) fn preview_scroll(&self) -> isize {
        match (self.preview, self.selected_item()) {
            (Some((item, scroll)), Some(selected)) if item == selected => scroll,
            _ => 0,
        }
    }

    pub(crate) fn set_preview_scroll(&mut self, scroll: isize) {
        self.preview = self.selected_item().map(|item| (item, scroll));
    }

    pub(crate) fn set_room(&mut self, rows: usize) {
        self.room = rows;
        self.show_selected();
    }

    fn show_selected(&mut self) {
        let height = self.height();
        let last_top = self.len().saturating_sub(height);
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + height {
            self.scroll = self.selected + 1 - height;
        }
        self.scroll = self.scroll.min(last_top);
    }

    fn keeping_selection(&mut self, change: impl FnOnce(&mut Self)) {
        let item = self.selected_item();
        change(self);
        let row = item.and_then(|item| self.row_of(item));
        self.selected = row.unwrap_or(0);
        self.show_selected();
    }

    /// Selects row `n`, as a click does.
    pub(crate) fn select(&mut self, n: usize) {
        if n < self.len() {
            self.keep = None;
            self.selected = n;
            self.show_selected();
        }
    }

    /// Scrolls the rows by `lines`, the selection kept in view.
    pub(crate) fn scroll_by(&mut self, lines: isize) {
        let height = self.height();
        let last_top = self.len().saturating_sub(height);
        self.scroll = self.scroll.saturating_add_signed(lines).min(last_top);
        if !self.is_empty() {
            self.keep = None;
            self.selected = self.selected.clamp(self.scroll, self.scroll + height - 1);
        }
    }

    fn go_to(&mut self, row: usize) {
        if self.is_empty() {
            return;
        }
        self.keep = None;
        self.selected = row.min(self.len() - 1);
        self.show_selected();
    }

    fn step_by(&mut self, by: isize) {
        self.go_to(self.selected.saturating_add_signed(by));
    }

    fn half(&self) -> isize {
        isize::try_from((self.height() / 2).max(1)).unwrap_or(isize::MAX)
    }

    fn page(&self) -> isize {
        isize::try_from(self.height()).unwrap_or(isize::MAX)
    }

    /// Shows the directory `dir` with no rows until its listing comes;
    /// `keep` is selected when it is listed.
    fn reset(&mut self, dir: PathBuf, keep: Option<PathBuf>) {
        self.dir = dir;
        self.items = Items::default();
        self.dirs.clear();
        self.widths.clear();
        self.error = None;
        self.filter = None;
        self.mode = ExplorerMode::Rows;
        self.deep = None;
        self.ranked = None;
        self.generation += 1;
        self.selected = 0;
        self.scroll = 0;
        self.keep = keep;
        self.preview = None;
        self.edit = None;
        self.question = None;
    }

    /// The request listing the directory for the rows.
    fn list(&mut self) -> Request {
        self.listed += 1;
        self.listing = Listing::Coming;
        Request::File(FileRequest::ListDir {
            explorer: self.id,
            generation: self.listed,
            dir: self.dir.clone(),
            hidden: self.hidden,
        })
    }

    /// Lists the directory again; the rows stay until the answer and the
    /// selection stays on its path.
    fn relist(&mut self) -> Request {
        self.keep = self
            .selected_path()
            .map(|(path, _)| path.to_path_buf())
            .or_else(|| self.keep.take());
        let request = self.list();
        self.listing = Listing::Replacing;
        request
    }

    /// Lists the directory again with the selection on `select` once
    /// listed, or on its path.
    pub(crate) fn relist_on(&mut self, select: Option<PathBuf>) -> Request {
        let request = self.relist();
        if select.is_some() {
            self.keep = select;
        }
        request
    }

    /// Drops the rows a listing in `Listing::Replacing` showed until its
    /// first answer.
    fn replaced(&mut self) {
        if self.listing != Listing::Replacing {
            return;
        }
        self.listing = Listing::Coming;
        self.items = Items::default();
        self.dirs.clear();
        self.widths.clear();
        self.ranked = None;
        self.selected = 0;
        self.scroll = 0;
        self.generation += 1;
    }

    /// Appends rows; the first answer of a listing again replaces the
    /// rows shown until then.
    fn append(&mut self, chunk: Vec<Item>, dirs: Vec<bool>, done: bool) {
        let scroll = self.scroll;
        self.replaced();
        self.scroll = scroll;
        let start = self.items.len();
        let added = !chunk.is_empty();
        widen(&mut self.widths, &chunk);
        self.dirs.extend(dirs);
        self.keeping_selection(|explorer| explorer.items.push(chunk));
        if done {
            self.listing = Listing::Done;
        }
        if added && !self.query().is_empty() {
            self.generation += 1;
        }
        self.settle_keep(start);
    }

    fn settle_keep(&mut self, start: usize) {
        let Some(keep) = &self.keep else {
            return;
        };
        let found = (start..self.items.len()).find(|&n| {
            self.items
                .get(n)
                .is_some_and(|item| item.target == Target::Path(keep.clone()))
        });
        if let Some(row) = found.and_then(|item| self.row_of(item)) {
            self.keep = None;
            self.selected = row;
            self.show_selected();
        } else if self.listing == Listing::Done {
            self.keep = None;
        }
    }

    fn failed(&mut self, message: String) {
        self.replaced();
        self.listing = Listing::Done;
        self.keep = None;
        self.error = Some(message);
    }

    fn take_ranking(&mut self, generation: u64, ranked: Ranked) -> bool {
        if generation <= self.shown_generation() || generation > self.generation {
            return false;
        }
        self.keeping_selection(|explorer| explorer.ranked = Some((generation, ranked)));
        true
    }

    pub(crate) fn ask_again(&mut self) {
        self.asked = self.asked.min(self.shown_generation());
    }

    fn wanted_ranking(&mut self) -> Option<(u64, String)> {
        if self.query().is_empty() || self.asked >= self.generation {
            return None;
        }
        self.asked = self.generation;
        Some((self.generation, self.query().to_owned()))
    }

    fn edit_filter(&mut self, edit: impl FnOnce(&mut LineInput)) {
        let before = self.query().to_owned();
        self.keeping_selection(|explorer| {
            if let Some(filter) = &mut explorer.filter {
                edit(filter);
            }
        });
        if self.query() != before {
            self.generation += 1;
            self.selected = 0;
            self.scroll = 0;
        }
    }

    fn clear_filter(&mut self) {
        self.keeping_selection(|explorer| explorer.filter = None);
        self.mode = ExplorerMode::Rows;
        self.show_selected();
    }

    pub(crate) fn insert(&mut self, text: &str) {
        match self.mode {
            ExplorerMode::Filter => self.edit_filter(|filter| filter.insert(text)),
            ExplorerMode::Edit => self.edit_line(|line| line.insert(text)),
            ExplorerMode::Rows => {}
        }
    }
}

/// Entries taken with `y` or `x` for a paste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Taken {
    /// Each with whether it is a directory.
    paths: Vec<(PathBuf, bool)>,
    copy: bool,
}

/// What the explorer keeps between openings in this run.
#[derive(Debug, Default, Clone)]
pub(crate) struct ExplorerState {
    hidden: bool,
    /// Per project root, the directory left last and the row selected.
    last: HashMap<PathBuf, (PathBuf, Option<PathBuf>)>,
}

impl Editor {
    /// The entries taken for a paste and whether they are copied.
    #[must_use]
    pub fn explorer_taken(&self) -> Option<(usize, bool)> {
        self.explorer_taken
            .as_ref()
            .map(|taken| (taken.paths.len(), taken.copy))
    }

    /// The explorer drawn over the panes, if one is open.
    #[must_use]
    pub const fn explorer(&self) -> Option<&Explorer> {
        self.window.explorer.as_ref()
    }

    /// The id of the open picker or explorer.
    #[must_use]
    pub fn overlay_id(&self) -> Option<PickerId> {
        self.window
            .picker
            .as_ref()
            .map(crate::picker::Picker::id)
            .or_else(|| self.window.explorer.as_ref().map(Explorer::id))
    }

    /// The id whose `SearchRequest::ListFiles` is still wanted: the open
    /// picker's or the explorer's deep search.
    #[must_use]
    pub fn listing_id(&self) -> Option<PickerId> {
        self.window
            .picker
            .as_ref()
            .map(crate::picker::Picker::id)
            .or_else(|| {
                self.window
                    .explorer
                    .as_ref()
                    .and_then(|explorer| explorer.deep)
            })
    }

    /// Opens the explorer on `dir` in place of any prompt or picker, `keep`
    /// selected once listed; nothing in insert mode.
    pub(crate) fn open_explorer(&mut self, dir: PathBuf, keep: Option<PathBuf>) {
        if self.window.mode == Mode::Insert {
            return;
        }
        if self.window.prompt.is_some() {
            self.displace_question();
            self.window.prompt = None;
            self.end_preview();
        }
        if self.window.picker.is_some() {
            self.take_picker();
        }
        self.window.explorer = None;
        let id = self.serials.next_picker();
        let mut explorer = Explorer::new(
            id,
            dir,
            self.window.explorer_state.hidden,
            self.window.picker_height,
        );
        explorer.keep = keep;
        explorer.for_agent = self.offers_agent();
        let request = explorer.list();
        let git = explorer.read_git();
        self.window.explorer = Some(explorer);
        self.requests.push(request);
        self.requests.push(git);
        self.window.message = None;
        self.window.pending.clear();
    }

    /// `file_explorer_in_current_buffer_directory`: the focused document's directory, its row on the
    /// document; the working directory for a document without a path.
    pub(crate) fn explorer_here(&mut self) {
        let (dir, keep) = self.document_dir();
        let opened = if keep.is_none() {
            Opened::Working
        } else {
            Opened::Dir
        };
        self.open_explorer(dir, keep);
        if let Some(explorer) = &mut self.window.explorer {
            explorer.opened = opened;
        }
    }

    /// Lists what the explorer waited for until the directories of a
    /// remote Glyph were known: one opened on a directory not known then
    /// opens on it now.
    pub(crate) fn list_placed_explorer(&mut self) {
        let Some(explorer) = &mut self.window.explorer else {
            return;
        };
        if explorer.dir.as_os_str().is_empty() {
            if explorer.opened == Opened::Working {
                self.explorer_here();
            } else {
                self.explorer_root();
            }
        } else if explorer.listing != Listing::Done {
            let request = explorer.list();
            self.requests.push(request);
        }
    }

    /// Ends the explorer's wait for a directory that will not be known.
    pub(crate) fn fail_placed_explorer(&mut self, message: &str) {
        if let Some(explorer) = &self.window.explorer
            && explorer.listing != Listing::Done
        {
            let (id, listed) = (explorer.id, explorer.listed);
            self.explorer_list_failed_here(id, listed, message);
        }
    }

    /// `file_explorer`: where it was left last under the project
    /// root, else the root.
    pub(crate) fn explorer_root(&mut self) {
        let root = self.project.root().to_path_buf();
        let (dir, keep) = self
            .window
            .explorer_state
            .last
            .get(&root)
            .cloned()
            .unwrap_or((root, None));
        self.open_explorer(dir, keep);
    }

    fn document_dir(&self) -> (PathBuf, Option<PathBuf>) {
        let path = self.focused_document().path();
        match path.and_then(|path| Some((path.parent()?, path))) {
            Some((dir, path)) => (dir.to_path_buf(), Some(path.to_path_buf())),
            None => (self.project.working_dir().to_path_buf(), None),
        }
    }

    /// Closes the explorer, remembering where it was for the project.
    pub fn close_explorer(&mut self) {
        self.take_explorer();
        self.open_offer();
    }

    fn take_explorer(&mut self) {
        let Some(explorer) = self.window.explorer.take() else {
            return;
        };
        self.forget_previews();
        self.window.explorer_state.hidden = explorer.hidden;
        let selected = if explorer.deep() {
            None
        } else {
            explorer.selected_path().map(|(path, _)| path.to_path_buf())
        };
        if explorer.dir.starts_with(self.project.root()) {
            self.window
                .explorer_state
                .last
                .insert(self.project.root().to_path_buf(), (explorer.dir, selected));
        }
    }

    /// Closes the explorer for a prompt or picker opening in its place.
    pub(crate) fn close_explorer_for_overlay(&mut self) {
        self.take_explorer();
    }

    fn explorer_enter(&mut self, dir: PathBuf, keep: Option<PathBuf>) {
        let Some(explorer) = &mut self.window.explorer else {
            return;
        };
        explorer.reset(dir, keep);
        let request = explorer.list();
        self.requests.push(request);
        if !explorer.git_covers() {
            explorer.git = None;
            let git = explorer.read_git();
            self.requests.push(git);
        }
    }

    /// The repository whose git state the explorer shows.
    #[must_use]
    pub fn explorer_repo(&self) -> Option<&Repo> {
        Some(self.window.explorer.as_ref()?.git.as_ref()?.repo())
    }

    /// Closes the explorer and opens `path` in the focused view, or in a
    /// split off it along `axis`.
    ///
    /// # Errors
    ///
    /// `NoRoom` for a split.
    fn explorer_open(&mut self, path: PathBuf, axis: Option<Axis>) -> Result<(), EditorError> {
        let place = axis.map_or(Place::Focused, |axis| Place::Split {
            from: self.window.focused,
            axis,
        });
        self.close_explorer();
        self.open_target(Target::Path(path), place)?;
        self.scroll_to_cursor(self.window.focused);
        Ok(())
    }

    /// A click on row `row` of those shown; a double click opens it as
    /// `ret` does.
    ///
    /// # Errors
    ///
    /// As `ret`.
    pub fn click_explorer(&mut self, row: usize, count: u32) -> Result<bool, EditorError> {
        let Some(explorer) = &mut self.window.explorer else {
            return Ok(false);
        };
        let n = explorer.scroll() + row;
        if n >= explorer.len() {
            return Ok(false);
        }
        explorer.select(n);
        if count >= 2 {
            let step = explorer.accept(None);
            self.explorer_step(step)?;
        }
        Ok(true)
    }

    /// The text typed while the explorer is open: the filter's when it is
    /// being typed. True when typed.
    pub(crate) fn explorer_text(&mut self, text: &str) -> bool {
        let Some(explorer) = &mut self.window.explorer else {
            return false;
        };
        let typed = matches!(explorer.mode, ExplorerMode::Filter | ExplorerMode::Edit)
            && printable(Some(text)).is_some();
        if typed {
            explorer.insert(text);
            self.say_edit_error();
        }
        typed
    }

    /// The directory as the path bar shows it: under the home directory
    /// with `~` for it.
    #[must_use]
    pub fn explorer_label(&self) -> Option<String> {
        self.window
            .explorer
            .as_ref()
            .map(|explorer| self.root_label(&explorer.dir))
    }
}

#[cfg(test)]
mod tests;
