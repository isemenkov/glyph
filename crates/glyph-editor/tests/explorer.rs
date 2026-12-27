use std::path::{Path, PathBuf};
use std::time::Instant;

use glyph_core::Rope;
use glyph_editor::{
    Cell, CellStyle, Diagnostic, DirEntry, Editor, EntryKind, Explorer, ExplorerMode, FileIcon,
    FileRequest, GitMark, GitRequest, Invocation, PickerId, PreviewBody, PreviewFile, Prompt,
    PromptKind, Ranked, Repo, Request, Row, SearchRequest,
};
use glyph_git::{EntryKind as GitKind, Status, StatusEntry};

use crate::common::{keys, try_keys};
use crate::picker::{ROOT, editor, file_picker, open, rankings};

pub(crate) fn on() -> Editor {
    let mut editor = editor();
    editor.set_home(Some(PathBuf::from("/home/u")));
    editor.set_picker_room(10, None);
    editor
}

pub(crate) fn run(editor: &mut Editor, name: &str) {
    editor
        .run(name, Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{name}: {err}"));
}

/// The `ListDir` requests asked for, as `(explorer, generation, dir, hidden)`.
pub(crate) fn listings(editor: &mut Editor) -> Vec<(PickerId, u64, PathBuf, bool)> {
    editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::File(FileRequest::ListDir {
                explorer,
                generation,
                dir,
                hidden,
            }) => Some((explorer, generation, dir, hidden)),
            _ => None,
        })
        .collect()
}

/// The one listing asked for.
pub(crate) fn listing(editor: &mut Editor) -> (PickerId, u64, PathBuf) {
    let asked = listings(editor);
    let [(explorer, generation, dir, _)] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    (*explorer, *generation, dir.clone())
}

pub(crate) fn entry(name: &str) -> DirEntry {
    let (name, kind) = match name.strip_suffix('/') {
        Some(name) => (name, EntryKind::Dir),
        None => (name, EntryKind::File),
    };
    DirEntry {
        name: name.to_owned(),
        kind,
        link: None,
    }
}

/// Answers the listing asked for with `names`, a `/` after a directory's.
pub(crate) fn answer(editor: &mut Editor, names: &[&str]) -> PathBuf {
    let (explorer, generation, dir) = listing(editor);
    let entries = names.iter().map(|name| entry(name)).collect();
    assert!(editor.explorer_listed(explorer, generation, entries, true));
    dir
}

pub(crate) fn open_at(editor: &mut Editor, names: &[&str]) -> PathBuf {
    run(editor, "file_explorer");
    answer(editor, names)
}

pub(crate) fn explorer(editor: &Editor) -> &Explorer {
    editor.explorer().unwrap_or_else(|| panic!("no explorer"))
}

/// The names of the rows shown.
pub(crate) fn names(editor: &Editor) -> Vec<String> {
    let explorer = explorer(editor);
    (0..explorer.len())
        .filter_map(|n| explorer.row(n))
        .map(|(item, _)| item.cells[1].text.to_string())
        .collect()
}

pub(crate) fn selected_name(editor: &Editor) -> Option<String> {
    let explorer = explorer(editor);
    let (item, _) = explorer.row(explorer.selected()?)?;
    Some(item.cells[1].text.to_string())
}

#[test]
fn the_root_lists_and_rows_come_in_order() {
    let mut editor = on();
    let dir = open_at(&mut editor, &["src/", "a2", "a10"]);
    assert_eq!(dir, PathBuf::from(ROOT));
    assert_eq!(names(&editor), ["src", "a2", "a10"]);
    assert_eq!(selected_name(&editor).as_deref(), Some("src"));
    assert_eq!(editor.explorer_label().as_deref(), Some(ROOT));
    let first = explorer(&editor)
        .row(0)
        .map(|(item, _)| item.cells[0].clone());
    assert_eq!(first, Some(Cell::icon(FileIcon::Folder)));
}

#[test]
fn the_document_directory_opens_on_its_row() {
    let mut editor = on();
    open(&mut editor, "/w/src/b.rs", "");
    run(&mut editor, "file_explorer_in_current_buffer_directory");
    let dir = answer(&mut editor, &["a.rs", "b.rs", "c.rs"]);
    assert_eq!(dir, PathBuf::from("/w/src"));
    assert_eq!(selected_name(&editor).as_deref(), Some("b.rs"));
}

#[test]
fn row_keys_move_and_stop_at_the_ends() {
    let mut editor = on();
    open_at(&mut editor, &["a", "b", "c", "d"]);
    keys(&mut editor, "k");
    assert_eq!(selected_name(&editor).as_deref(), Some("a"));
    keys(&mut editor, "j down C-n");
    assert_eq!(selected_name(&editor).as_deref(), Some("d"));
    keys(&mut editor, "j");
    assert_eq!(selected_name(&editor).as_deref(), Some("d"));
    keys(&mut editor, "g g");
    assert_eq!(selected_name(&editor).as_deref(), Some("a"));
    keys(&mut editor, "end");
    assert_eq!(selected_name(&editor).as_deref(), Some("d"));
    keys(&mut editor, "home up C-p");
    assert_eq!(selected_name(&editor).as_deref(), Some("a"));
    keys(&mut editor, "C-d");
    assert_eq!(selected_name(&editor).as_deref(), Some("d"));
    keys(&mut editor, "pageup");
    assert_eq!(selected_name(&editor).as_deref(), Some("a"));
}

#[test]
fn l_enters_and_h_goes_up_onto_the_directory_left() {
    let mut editor = on();
    open_at(&mut editor, &["docs/", "src/", "x"]);
    keys(&mut editor, "j l");
    let dir = answer(&mut editor, &["main.rs"]);
    assert_eq!(dir, PathBuf::from("/w/src"));
    keys(&mut editor, "h");
    let dir = answer(&mut editor, &["docs/", "src/", "x"]);
    assert_eq!(dir, PathBuf::from(ROOT));
    assert_eq!(selected_name(&editor).as_deref(), Some("src"));
    keys(&mut editor, "h");
    answer(&mut editor, &["w/"]);
    keys(&mut editor, "h");
    assert_eq!(listings(&mut editor), []);
    assert_eq!(explorer(&editor).dir(), Path::new("/"));
}

#[test]
fn ret_on_a_file_opens_it_and_closes() {
    let mut editor = on();
    open_at(&mut editor, &["a.rs"]);
    keys(&mut editor, "ret");
    assert!(editor.explorer().is_none());
    let opened = editor.take_requests().into_iter().any(
        |request| matches!(request, Request::File(FileRequest::Open { path, .. }) if path == Path::new("/w/a.rs")),
    );
    assert!(opened);
}

#[test]
fn a_split_opens_beside_or_below() {
    for (key, axis) in [
        ("C-v", glyph_editor::Axis::Vertical),
        ("C-s", glyph_editor::Axis::Horizontal),
    ] {
        let mut editor = on();
        let from = editor.focused();
        open_at(&mut editor, &["a.rs"]);
        keys(&mut editor, key);
        assert!(editor.explorer().is_none(), "{key}");
        assert_eq!(
            editor.take_requests(),
            [Request::File(FileRequest::Open {
                path: PathBuf::from("/w/a.rs"),
                place: glyph_editor::Place::Split { from, axis },
            })],
            "{key}"
        );
    }
}

#[test]
fn keys_that_close_split_or_search_deep_need_their_modifier() {
    for key in ["c", "A-c", "s", "A-s", "C-tab", "A-tab", "S-tab"] {
        let mut editor = on();
        open_at(&mut editor, &["a.rs"]);
        keys(&mut editor, key);
        assert!(editor.explorer().is_some(), "{key}");
        assert!(!explorer(&editor).deep(), "{key}");
        assert_eq!(editor.take_requests(), [], "{key}");
    }
    for typed in ["C-c", "/ a C-c"] {
        let mut editor = on();
        open_at(&mut editor, &["a.rs"]);
        keys(&mut editor, typed);
        assert!(editor.explorer().is_none(), "{typed}");
    }
}

#[test]
fn a_new_entrys_row_takes_one_from_the_height() {
    let mut editor = on();
    open_at(&mut editor, &["a"]);
    assert_eq!(explorer(&editor).height(), 10);
    keys(&mut editor, "a");
    assert_eq!(explorer(&editor).height(), 9);
    keys(&mut editor, "esc r");
    assert_eq!(explorer(&editor).height(), 10);
}

#[test]
fn columns_are_as_wide_as_their_widest_cells() {
    let mut editor = on();
    open_at(&mut editor, &["abc", "abcdef", "a"]);
    assert_eq!(explorer(&editor).widths().get(1), Some(&6));
}

#[test]
fn the_filter_ranks_names_and_esc_clears_it_then_closes() {
    let mut editor = on();
    let dir = open_at(&mut editor, &["alpha", "beta", "gamma"]);
    keys(&mut editor, "/ b e");
    assert_eq!(explorer(&editor).mode(), ExplorerMode::Filter);
    assert_eq!(explorer(&editor).filter(), Some("be"));
    let ranked: Vec<(PickerId, u64, String)> = editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Search(SearchRequest::RankPicker {
                picker,
                generation,
                query,
                kind,
                ..
            }) => {
                assert_eq!(kind, glyph_editor::PickerKind::Files { root: dir.clone() });
                Some((picker, generation, query))
            }
            _ => None,
        })
        .collect();
    let [(id, generation, query)] = ranked.as_slice() else {
        panic!("{ranked:?}");
    };
    assert_eq!(query, "be");
    let rows = Ranked {
        rows: vec![Row {
            item: 1,
            indices: Vec::new(),
        }]
        .into(),
        total: 1,
        ..Ranked::default()
    };
    assert!(editor.picker_ranked(*id, *generation, rows));
    assert_eq!(names(&editor), ["beta"]);
    keys(&mut editor, "ret");
    assert_eq!(explorer(&editor).mode(), ExplorerMode::Rows);
    assert_eq!(explorer(&editor).filter(), Some("be"));
    keys(&mut editor, "j");
    assert_eq!(selected_name(&editor).as_deref(), Some("beta"));
    keys(&mut editor, "esc");
    assert_eq!(explorer(&editor).filter(), None);
    assert_eq!(names(&editor).len(), 3);
    assert_eq!(selected_name(&editor).as_deref(), Some("beta"));
    keys(&mut editor, "esc");
    assert!(editor.explorer().is_none());
}

#[test]
fn letters_in_the_filter_are_typed_not_commands() {
    let mut editor = on();
    open_at(&mut editor, &["a", "b"]);
    keys(&mut editor, "/ q h l");
    assert_eq!(explorer(&editor).filter(), Some("qhl"));
    keys(&mut editor, "backspace backspace backspace backspace");
    assert_eq!(explorer(&editor).filter(), None);
    assert_eq!(explorer(&editor).mode(), ExplorerMode::Rows);
}

#[test]
fn the_filter_cursor_follows_typing_and_moves() {
    let mut editor = on();
    open_at(&mut editor, &["a", "b"]);
    keys(&mut editor, "/ a b");
    assert_eq!(explorer(&editor).filter_cursor(), 2);
    keys(&mut editor, "left");
    assert_eq!(explorer(&editor).filter_cursor(), 1);
}

#[test]
fn tab_searches_every_file_below_and_h_leaves() {
    let mut editor = on();
    open_at(&mut editor, &["src/", "a.rs"]);
    keys(&mut editor, "tab");
    let requests = editor.take_requests();
    let [Request::Search(SearchRequest::ListFiles { picker, root })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    assert_eq!(root, Path::new(ROOT));
    assert!(explorer(&editor).deep());
    assert_eq!(editor.listing_id(), Some(*picker));
    let labels = vec!["a.rs".to_owned(), "src/main.rs".to_owned()];
    assert!(editor.picker_items(*picker, labels, true));
    assert_eq!(names(&editor), ["a.rs", "src/main.rs"]);
    keys(&mut editor, "j ret");
    assert!(editor.explorer().is_none());

    let mut editor = on();
    open_at(&mut editor, &["src/", "a.rs"]);
    keys(&mut editor, "tab");
    editor.take_requests();
    keys(&mut editor, "h");
    assert!(!explorer(&editor).deep());
    let dir = answer(&mut editor, &["src/", "a.rs"]);
    assert_eq!(dir, PathBuf::from(ROOT));
    assert_eq!(names(&editor), ["src", "a.rs"]);
}

#[test]
fn home_document_and_root_keys_go_there() {
    let mut editor = on();
    open(&mut editor, "/w/src/b.rs", "");
    open_at(&mut editor, &["src/"]);
    keys(&mut editor, "~");
    assert_eq!(listing(&mut editor).2, PathBuf::from("/home/u"));
    assert_eq!(editor.explorer_label().as_deref(), Some("~"));
    keys(&mut editor, "-");
    let dir = answer(&mut editor, &["b.rs"]);
    assert_eq!(dir, PathBuf::from("/w/src"));
    assert_eq!(selected_name(&editor).as_deref(), Some("b.rs"));
    keys(&mut editor, "_");
    assert_eq!(listing(&mut editor).2, PathBuf::from(ROOT));
}

#[test]
fn dot_toggles_hidden_entries_for_this_run() {
    let mut editor = on();
    open_at(&mut editor, &["a"]);
    keys(&mut editor, ".");
    let asked = listings(&mut editor);
    assert_eq!(asked.len(), 1);
    assert!(asked[0].3);
    keys(&mut editor, "q");
    run(&mut editor, "file_explorer");
    assert!(listings(&mut editor)[0].3);
}

#[test]
fn question_mark_lists_the_keys_until_the_next_key() {
    let mut editor = on();
    open_at(&mut editor, &["a", "b"]);
    keys(&mut editor, "?");
    assert!(explorer(&editor).help());
    keys(&mut editor, "j");
    assert!(!explorer(&editor).help());
    assert_eq!(selected_name(&editor).as_deref(), Some("b"));
}

#[test]
fn a_refresh_keeps_the_rows_and_the_selection_by_name() {
    let mut editor = on();
    open_at(&mut editor, &["a", "b", "c"]);
    keys(&mut editor, "j j");
    editor.refresh_explorer();
    let (explorer_id, generation, _) = listing(&mut editor);
    assert_eq!(names(&editor), ["a", "b", "c"]);
    let entries = ["new", "c", "z"].iter().map(|name| entry(name)).collect();
    assert!(editor.explorer_listed(explorer_id, generation, entries, true));
    assert_eq!(names(&editor), ["new", "c", "z"]);
    assert_eq!(selected_name(&editor).as_deref(), Some("c"));
}

#[test]
fn an_older_listing_is_dropped() {
    let mut editor = on();
    run(&mut editor, "file_explorer");
    let (id, old, _) = listing(&mut editor);
    editor.refresh_explorer();
    let (_, new, _) = listing(&mut editor);
    assert!(!editor.explorer_listed(id, old, vec![entry("stale")], true));
    assert!(editor.explorer_listed(id, new, vec![entry("fresh")], true));
    assert_eq!(names(&editor), ["fresh"]);
}

#[test]
fn listings_stream_in_chunks() {
    let mut editor = on();
    run(&mut editor, "file_explorer");
    let (id, generation, _) = listing(&mut editor);
    let chunk = |from: usize| {
        (from..from + 512)
            .map(|n| entry(&format!("f{n}")))
            .collect()
    };
    assert!(editor.explorer_listed(id, generation, chunk(0), false));
    assert!(explorer(&editor).is_stale());
    assert!(editor.explorer_listed(id, generation, chunk(512), true));
    assert!(!explorer(&editor).is_stale());
    assert_eq!(explorer(&editor).len(), 1024);
}

#[test]
fn empty_and_unreadable_directories_say_so() {
    let mut editor = on();
    open_at(&mut editor, &[]);
    assert!(explorer(&editor).is_empty_dir());
    keys(&mut editor, "_");
    let (id, generation, _) = listing(&mut editor);
    assert!(editor.explorer_list_failed(id, generation, "Permission denied"));
    assert_eq!(
        explorer(&editor).error(),
        Some("cannot read /w: Permission denied")
    );
    keys(&mut editor, "h");
    assert_eq!(listing(&mut editor).2, PathBuf::from("/"));
}

#[test]
fn a_save_into_the_directory_lists_it_again() {
    let mut editor = on();
    let doc = open(&mut editor, "/w/a.rs", "x");
    open_at(&mut editor, &["a.rs"]);
    editor
        .mark_saved(doc, glyph_core::Revision::ROOT)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(listings(&mut editor).len(), 1);
}

#[test]
fn rows_mark_open_modified_documents_and_diagnostics_rolled_up() {
    let mut editor = on();
    open(&mut editor, "/w/a.rs", "x");
    let b = open(&mut editor, "/w/src/b.rs", "one two");
    keys(&mut editor, "i X esc");
    let diagnostic = |severity| Diagnostic {
        start: 0,
        end: 1,
        severity,
        message: String::new(),
        source: None,
        code: None,
        docs: None,
        server: 0,
    };
    editor
        .set_diagnostics(
            b,
            vec![
                diagnostic(glyph_editor::Severity::Error),
                diagnostic(glyph_editor::Severity::Error),
                diagnostic(glyph_editor::Severity::Warning),
            ],
        )
        .unwrap_or_else(|err| panic!("{err}"));
    open_at(&mut editor, &["src/", "a.rs", "c.rs"]);
    let cells = |n: usize| -> Vec<String> {
        let explorer = explorer(&editor);
        explorer.row(n).map_or_else(Vec::new, |(item, _)| {
            item.cells[4..]
                .iter()
                .map(|cell| cell.text.to_string())
                .collect()
        })
    };
    assert_eq!(cells(0), ["●+", "E2", "W1"]);
    assert_eq!(cells(1), ["●", "", ""]);
    assert_eq!(cells(2), ["", "", ""]);
}

#[test]
fn opening_the_explorer_closes_a_prompt_or_picker_and_the_other_way() {
    let mut editor = on();
    file_picker(&mut editor);
    run(&mut editor, "file_explorer");
    assert!(editor.picker().is_none());
    assert!(editor.explorer().is_some());
    editor.take_requests();
    keys(&mut editor, "q");
    keys(&mut editor, ":");
    run(&mut editor, "file_explorer");
    assert!(editor.prompt().is_none());
    editor.take_requests();
    keys(&mut editor, "q");
    run(&mut editor, "file_explorer");
    run(&mut editor, "file_picker");
    assert!(editor.explorer().is_none());
    assert!(editor.picker().is_some());
}

#[test]
fn insert_mode_opens_nothing() {
    let mut editor = on();
    keys(&mut editor, "i");
    run(&mut editor, "file_explorer_in_current_buffer_directory");
    assert!(editor.explorer().is_none());
}

#[test]
fn the_recovery_offer_waits_for_the_explorer() {
    let mut editor = on();
    run(&mut editor, "file_explorer");
    editor.offer_recovery(&["a.txt".to_owned()]);
    assert!(editor.prompt().is_none());
    keys(&mut editor, "q");
    assert!(matches!(
        editor.prompt().map(Prompt::kind),
        Some(PromptKind::Recover)
    ));
}

#[test]
fn the_root_command_opens_where_it_was_left() {
    let mut editor = on();
    open_at(&mut editor, &["src/"]);
    keys(&mut editor, "l");
    answer(&mut editor, &["a.rs", "b.rs"]);
    keys(&mut editor, "j q");
    run(&mut editor, "file_explorer");
    let dir = answer(&mut editor, &["a.rs", "b.rs"]);
    assert_eq!(dir, PathBuf::from("/w/src"));
    assert_eq!(selected_name(&editor).as_deref(), Some("b.rs"));
}

#[test]
fn previews_show_a_file_and_list_a_directory() {
    let mut editor = on();
    editor.set_picker_room(10, Some(9));
    open(&mut editor, "/w/open.rs", "unsaved\n");
    open_at(&mut editor, &["src/", "closed.rs", "open.rs"]);
    let asked: Vec<(PickerId, u64, PathBuf, bool)> = editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::File(FileRequest::PreviewDir {
                picker,
                generation,
                path,
                hidden,
            }) => Some((picker, generation, path, hidden)),
            _ => None,
        })
        .collect();
    let [(id, generation, path, false)] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!(path, Path::new("/w/src"));
    assert!(matches!(
        editor.picker_preview().map(|pane| pane.body),
        Some(PreviewBody::Loading)
    ));
    let start = Instant::now();
    editor.tick_activities(start);
    assert!(!editor.preview_loading());
    editor.tick_activities(start + glyph_editor::LOADER_DELAY);
    assert!(editor.preview_loading());
    let listing = PreviewFile::Listing("main.rs\n".to_owned());
    assert!(editor.preview_result(*id, *generation, path.clone(), listing));
    let pane = editor
        .picker_preview()
        .unwrap_or_else(|| panic!("no preview"));
    assert_eq!(pane.title, "src/");
    assert!(matches!(pane.body, PreviewBody::Plain(text) if text == "main.rs\n"));
    keys(&mut editor, "j");
    let asked = editor.take_requests();
    assert!(
        asked.iter().any(
            |request| matches!(request, Request::File(FileRequest::Preview { path, .. }) if path == Path::new("/w/closed.rs"))
        ),
        "{asked:?}"
    );
    keys(&mut editor, "j");
    let pane = editor
        .picker_preview()
        .unwrap_or_else(|| panic!("no preview"));
    assert!(
        matches!(pane.body, PreviewBody::Text { text, .. } if *text == Rope::from_str("unsaved\n"))
    );
    keys(&mut editor, "v");
    assert!(!editor.picker_shows_preview());
    assert!(editor.picker_preview().is_none());
    keys(&mut editor, "A-p");
    assert!(editor.picker_shows_preview());
}

#[test]
fn clicks_select_and_a_double_click_opens() {
    let mut editor = on();
    open_at(&mut editor, &["a", "b"]);
    assert_eq!(editor.click_explorer(1, 1), Ok(true));
    assert_eq!(selected_name(&editor).as_deref(), Some("b"));
    assert_eq!(editor.click_explorer(5, 1), Ok(false));
    assert_eq!(editor.click_explorer(0, 2), Ok(true));
    assert!(editor.explorer().is_none());
    assert!(try_keys(&mut editor, "j").is_ok());
}

/// A request as `(explorer, generation, dir)`.
type Read = (PickerId, u64, PathBuf);

/// The `ExplorerStatus` requests asked for and the `ListDir` ones,
/// the others dropped.
fn reads(editor: &mut Editor) -> (Vec<Read>, Vec<Read>) {
    let mut git = Vec::new();
    let mut lists = Vec::new();
    for request in editor.take_requests() {
        match request {
            Request::Git(GitRequest::ExplorerStatus {
                explorer,
                generation,
                dir,
            }) => git.push((explorer, generation, dir)),
            Request::File(FileRequest::ListDir {
                explorer,
                generation,
                dir,
                ..
            }) => lists.push((explorer, generation, dir)),
            _ => {}
        }
    }
    (git, lists)
}

fn git_repo(root: &str) -> Repo {
    Repo {
        root: PathBuf::from(root),
        git_dir: Path::new(root).join(".git"),
        common_dir: Path::new(root).join(".git"),
    }
}

fn git_entry(letters: &str, path: &str) -> StatusEntry {
    let letter = |c: char| (c != '.').then_some(c);
    let mut chars = letters.chars();
    let (x, y) = (chars.next().unwrap_or('.'), chars.next().unwrap_or('.'));
    let kind = if letters == "??" {
        GitKind::Untracked
    } else {
        GitKind::Changed
    };
    StatusEntry {
        kind,
        index: letter(x),
        worktree: letter(y),
        path: PathBuf::from(path),
        old: None,
    }
}

fn git_status(root: &str, entries: &[(&str, &str)]) -> (Repo, Status) {
    (
        git_repo(root),
        Status {
            head: true,
            entries: entries
                .iter()
                .map(|(letters, path)| git_entry(letters, path))
                .collect(),
        },
    )
}

/// Each row's git cell and the style of its name.
fn git_cells(editor: &Editor) -> Vec<(String, String, CellStyle)> {
    let explorer = explorer(editor);
    (0..explorer.len())
        .filter_map(|n| explorer.row(n))
        .map(|(item, _)| {
            (
                item.cells[1].text.to_string(),
                item.cells[3].text.to_string(),
                item.cells[1].style,
            )
        })
        .collect()
}

/// Opens the explorer, lists `names` and gives back its git read.
fn open_with_git(editor: &mut Editor, names: &[&str]) -> Read {
    run(editor, "file_explorer");
    let (git, lists) = reads(editor);
    let [(explorer, generation, _)] = lists.as_slice() else {
        panic!("{lists:?}");
    };
    let entries = names.iter().map(|name| entry(name)).collect();
    assert!(editor.explorer_listed(*explorer, *generation, entries, true));
    let [read] = git.as_slice() else {
        panic!("{git:?}");
    };
    read.clone()
}

#[test]
fn rows_gain_their_git_state_when_it_comes_keeping_the_selection() {
    let mut editor = on();
    editor.set_picker_room(4, None);
    let names = ["docs/", "src/", "a.rs", "b.rs", "c.rs", "d.rs"];
    let (id, generation, dir) = open_with_git(&mut editor, &names);
    assert_eq!(dir, PathBuf::from(ROOT));
    assert!(git_cells(&editor).iter().all(|(_, git, _)| git.is_empty()));
    keys(&mut editor, "G");
    let (selected, scroll) = (explorer(&editor).selected(), explorer(&editor).scroll());
    assert!(scroll > 0);
    let status = git_status(
        ROOT,
        &[
            (".M", "a.rs"),
            ("??", "src/new.rs"),
            (".D", "src/old.rs"),
            ("A.", "docs/x.md"),
            ("??", "d.rs"),
        ],
    );
    assert!(editor.explorer_git_status(id, generation, Some(status)));
    assert_eq!(
        git_cells(&editor),
        [
            ("docs".to_owned(), "A".to_owned(), CellStyle::Added),
            ("src".to_owned(), "D".to_owned(), CellStyle::Deleted),
            ("a.rs".to_owned(), "M".to_owned(), CellStyle::Changed),
            ("b.rs".to_owned(), String::new(), CellStyle::Normal),
            ("c.rs".to_owned(), String::new(), CellStyle::Normal),
            ("d.rs".to_owned(), "?".to_owned(), CellStyle::Dim),
        ]
    );
    let row = explorer(&editor).row(1).map(|(item, _)| item.cells.clone());
    let row = row.unwrap_or_else(|| panic!("no row"));
    assert_eq!(row[0], Cell::icon(FileIcon::Folder));
    assert_eq!(row[3].style, CellStyle::Git(GitMark::Deleted));
    assert_eq!(explorer(&editor).widths()[3], 1);
    assert_eq!(explorer(&editor).selected(), selected);
    assert_eq!(explorer(&editor).scroll(), scroll);
    assert_eq!(editor.explorer_repo(), Some(&git_repo(ROOT)));

    assert!(editor.explorer_git_status(id, generation, Some(git_status(ROOT, &[]))));
    assert!(git_cells(&editor).iter().all(|(_, git, _)| git.is_empty()));
    assert_eq!(explorer(&editor).widths()[3], 0);
}

#[test]
fn an_older_git_read_or_one_for_a_closed_explorer_is_dropped() {
    let mut editor = on();
    let (id, generation, _) = open_with_git(&mut editor, &["a.rs"]);
    editor.refresh_explorer_git();
    let (git, _) = reads(&mut editor);
    let [(_, newer, _)] = git.as_slice() else {
        panic!("{git:?}");
    };
    let status = || Some(git_status(ROOT, &[(".M", "a.rs")]));
    assert!(!editor.explorer_git_status(id, generation, status()));
    assert_eq!(git_cells(&editor)[0].1, "");
    assert!(editor.explorer_git_status(id, *newer, status()));
    assert_eq!(git_cells(&editor)[0].1, "M");
    keys(&mut editor, "q");
    assert!(!editor.explorer_git_status(id, *newer, status()));
    assert_eq!(editor.explorer_repo(), None);
    let (again, first, _) = open_with_git(&mut editor, &["a.rs"]);
    assert_ne!(again, id);
    assert!(!editor.explorer_git_status(id, first, status()));
    assert_eq!(git_cells(&editor)[0].1, "");
}

#[test]
fn moving_in_the_repository_keeps_the_marks_and_out_of_it_reads_again() {
    let mut editor = on();
    let (id, generation, _) = open_with_git(&mut editor, &["src/", "a.rs"]);
    let status = git_status(ROOT, &[("??", "src/new.rs"), (".M", "src/sub/lib.rs")]);
    assert!(editor.explorer_git_status(id, generation, Some(status)));
    keys(&mut editor, "l");
    let (git, lists) = reads(&mut editor);
    assert_eq!(git, Vec::<Read>::new());
    let [(explorer, listed, dir)] = lists.as_slice() else {
        panic!("{lists:?}");
    };
    assert_eq!(dir, Path::new("/w/src"));
    let entries = ["sub/", "new.rs", "old.rs"].map(entry).to_vec();
    assert!(editor.explorer_listed(*explorer, *listed, entries, true));
    let shown: Vec<String> = git_cells(&editor)
        .into_iter()
        .map(|(_, git, _)| git)
        .collect();
    assert_eq!(shown, ["M", "?", ""]);

    keys(&mut editor, "~");
    let (git, _) = reads(&mut editor);
    let [(_, outside, dir)] = git.as_slice() else {
        panic!("{git:?}");
    };
    assert_eq!(dir, Path::new("/home/u"));
    assert_eq!(editor.explorer_repo(), None);
    assert!(editor.explorer_git_status(id, *outside, None));
    assert_eq!(editor.message(), None);
    keys(&mut editor, "_");
    let (git, _) = reads(&mut editor);
    assert_eq!(git.len(), 1, "{git:?}");
}

#[test]
fn a_directory_below_the_root_takes_marks_relative_to_the_root() {
    let mut editor = on();
    open(&mut editor, "/w/crates/b.rs", "");
    run(&mut editor, "file_explorer_in_current_buffer_directory");
    let (git, lists) = reads(&mut editor);
    let ([(id, generation, dir)], [(explorer, listed, _)]) = (git.as_slice(), lists.as_slice())
    else {
        panic!("{git:?} {lists:?}");
    };
    assert_eq!(dir, Path::new("/w/crates"));
    let entries = ["a.rs", "b.rs"].map(entry).to_vec();
    assert!(editor.explorer_listed(*explorer, *listed, entries, true));
    let status = git_status(ROOT, &[(".M", "crates/b.rs"), (".M", "b.rs")]);
    assert!(editor.explorer_git_status(*id, *generation, Some(status)));
    let shown: Vec<String> = git_cells(&editor)
        .into_iter()
        .map(|(_, git, _)| git)
        .collect();
    assert_eq!(shown, ["", "M"]);
}

#[test]
fn deep_search_rows_take_their_marks() {
    let mut editor = on();
    let (id, generation, _) = open_with_git(&mut editor, &["src/", "a.rs"]);
    let status = git_status(ROOT, &[("??", "src/main.rs")]);
    assert!(editor.explorer_git_status(id, generation, Some(status)));
    keys(&mut editor, "tab");
    let requests = editor.take_requests();
    let [Request::Search(SearchRequest::ListFiles { picker, .. })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    let labels = vec!["a.rs".to_owned(), "src/main.rs".to_owned()];
    assert!(editor.picker_items(*picker, labels, true));
    assert_eq!(
        git_cells(&editor),
        [
            ("a.rs".to_owned(), String::new(), CellStyle::Normal),
            ("src/main.rs".to_owned(), "?".to_owned(), CellStyle::Dim),
        ]
    );
}

#[test]
fn a_save_in_the_repository_reads_the_git_state_again() {
    let mut editor = on();
    let doc = open(&mut editor, "/w/a.rs", "x");
    let other = open(&mut editor, "/elsewhere/b.rs", "x");
    let (id, generation, _) = open_with_git(&mut editor, &["a.rs"]);
    assert!(editor.explorer_git_status(id, generation, Some(git_status(ROOT, &[]))));
    editor
        .mark_saved(other, glyph_core::Revision::ROOT)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(reads(&mut editor).0, Vec::<Read>::new());
    editor
        .mark_saved(doc, glyph_core::Revision::ROOT)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(reads(&mut editor).0.len(), 1);
}

/// Answers every ranking asked for and says how many there were.
fn rank(editor: &mut Editor) -> usize {
    let asked = rankings(editor);
    for (id, generation, _, ranked) in asked.iter().cloned() {
        editor.picker_ranked(id, generation, ranked);
    }
    asked.len()
}

/// The scroll and the selected row.
fn window(editor: &Editor) -> (usize, Option<usize>) {
    (explorer(editor).scroll(), explorer(editor).selected())
}

/// Ten rows, three of them shown.
fn ten_rows() -> Editor {
    let mut editor = on();
    editor.set_picker_room(3, None);
    open_at(
        &mut editor,
        &["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"],
    );
    editor
}

#[test]
fn hidden_says_whether_hidden_entries_are_listed() {
    let mut editor = on();
    open_at(&mut editor, &["a"]);
    assert!(!explorer(&editor).hidden());
    keys(&mut editor, ".");
    assert!(explorer(&editor).hidden());
    keys(&mut editor, ".");
    assert!(!explorer(&editor).hidden());
}

#[test]
fn rows_are_stale_until_listed_and_ranked_for_the_filter() {
    let mut editor = on();
    run(&mut editor, "file_explorer");
    assert!(explorer(&editor).is_stale());
    answer(&mut editor, &["alpha", "beta", "xyz"]);
    assert!(!explorer(&editor).is_stale());
    assert_eq!(explorer(&editor).matched(), 3);
    keys(&mut editor, "/ a");
    assert!(explorer(&editor).is_stale());
    assert_eq!(rank(&mut editor), 1);
    assert!(!explorer(&editor).is_stale());
    assert_eq!(explorer(&editor).matched(), 2);
    keys(&mut editor, "esc");
    assert!(!explorer(&editor).is_stale());
    assert_eq!(explorer(&editor).matched(), 3);
}

#[test]
fn an_empty_directory_is_not_an_unread_one_or_a_filter_without_matches() {
    let empty = |editor: &Editor| (explorer(editor).is_empty(), explorer(editor).is_empty_dir());
    let mut editor = on();
    run(&mut editor, "file_explorer");
    assert_eq!(empty(&editor), (true, false));
    answer(&mut editor, &[]);
    assert_eq!(empty(&editor), (true, true));
    assert_eq!(explorer(&editor).selected(), None);
    editor.refresh_explorer();
    answer(&mut editor, &["a"]);
    assert_eq!(empty(&editor), (false, false));
    assert_eq!(explorer(&editor).item_of(0), Some(0));
    assert_eq!(explorer(&editor).item_of(1), None);
    keys(&mut editor, "/ z");
    rank(&mut editor);
    assert_eq!(empty(&editor), (true, false));
    keys(&mut editor, "esc _");
    let (id, generation, _) = listing(&mut editor);
    assert!(editor.explorer_list_failed(id, generation, "gone"));
    assert_eq!(empty(&editor), (true, false));
}

#[test]
fn a_ranking_keeps_the_selection_on_its_item() {
    let mut editor = on();
    open_at(&mut editor, &["alpha", "beta", "gamma"]);
    keys(&mut editor, "/ a down");
    assert_eq!(selected_name(&editor).as_deref(), Some("beta"));
    let asked = rankings(&mut editor);
    let [(id, generation, ..)] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    let row = |item| Row {
        item,
        indices: Vec::new(),
    };
    let ranked = Ranked {
        rows: vec![row(2), row(1), row(0)].into(),
        total: 3,
        ..Ranked::default()
    };
    assert!(editor.picker_ranked(*id, *generation, ranked));
    assert_eq!(names(&editor), ["gamma", "beta", "alpha"]);
    assert_eq!(selected_name(&editor).as_deref(), Some("beta"));
}

#[test]
fn a_ranking_for_a_closed_explorer_is_refused() {
    let mut editor = on();
    open_at(&mut editor, &["a"]);
    keys(&mut editor, "/ a");
    let asked = rankings(&mut editor);
    let [(id, generation, _, ranked)] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    run(&mut editor, "file_explorer");
    answer(&mut editor, &["b", "a"]);
    keys(&mut editor, "/ a");
    assert!(!editor.picker_ranked(*id, *generation, ranked.clone()));
    assert!(explorer(&editor).is_stale());
}

#[test]
fn rows_added_to_a_filtered_listing_are_ranked_again() {
    let mut editor = on();
    run(&mut editor, "file_explorer");
    let (id, generation, _) = listing(&mut editor);
    assert!(editor.explorer_listed(id, generation, vec![entry("alpha")], false));
    keys(&mut editor, "/ a");
    assert_eq!(rank(&mut editor), 1);
    assert!(editor.explorer_listed(id, generation, vec![entry("gamma")], false));
    assert_eq!(rank(&mut editor), 1);
    let mut shown = names(&editor);
    shown.sort_unstable();
    assert_eq!(shown, ["alpha", "gamma"]);
    assert!(editor.explorer_listed(id, generation, Vec::new(), true));
    assert_eq!(rank(&mut editor), 0);
    assert!(!explorer(&editor).is_stale());
}

#[test]
fn a_filter_kept_over_new_rows_is_ranked_again_when_none_come() {
    let mut editor = on();
    open_at(&mut editor, &["alpha"]);
    keys(&mut editor, "/ a");
    assert_eq!(rank(&mut editor), 1);
    editor.refresh_explorer();
    let (id, generation, _) = listing(&mut editor);
    assert!(editor.explorer_listed(id, generation, Vec::new(), true));
    assert_eq!(rank(&mut editor), 1);
    assert!(!explorer(&editor).is_stale());

    let mut editor = on();
    open_at(&mut editor, &["alpha"]);
    keys(&mut editor, "/ a");
    assert_eq!(rank(&mut editor), 1);
    keys(&mut editor, "tab");
    let id = editor.listing_id().unwrap_or_else(|| panic!("no listing"));
    assert_eq!(rank(&mut editor), 1);
    assert!(editor.picker_items(id, Vec::new(), true));
    assert!(!explorer(&editor).is_stale());
}

#[test]
fn a_filter_typed_after_one_was_cleared_is_ranked() {
    let mut editor = on();
    open_at(&mut editor, &["alpha", "beta"]);
    keys(&mut editor, "/ l");
    assert_eq!(rank(&mut editor), 1);
    keys(&mut editor, "esc / b");
    assert_eq!(rank(&mut editor), 1);
    assert_eq!(names(&editor), ["beta"]);
    assert!(!explorer(&editor).is_stale());
}

#[test]
fn stepping_past_the_rows_shown_scrolls_by_one() {
    let mut editor = ten_rows();
    let mut seen = Vec::new();
    for key in ["j", "j", "j", "j", "k", "k", "k", "k"] {
        keys(&mut editor, key);
        seen.push(window(&editor));
    }
    let rows = [
        (0, 1),
        (0, 2),
        (1, 3),
        (2, 4),
        (2, 3),
        (2, 2),
        (1, 1),
        (0, 0),
    ];
    assert_eq!(seen, rows.map(|(scroll, row)| (scroll, Some(row))));
}

#[test]
fn less_room_keeps_the_selection_in_view() {
    let mut editor = ten_rows();
    editor.set_picker_room(10, None);
    keys(&mut editor, "end k");
    assert_eq!(window(&editor), (0, Some(8)));
    editor.set_picker_room(3, None);
    assert_eq!(window(&editor), (6, Some(8)));
}

#[test]
fn scrolling_moves_the_selection_no_further_than_the_rows_shown() {
    let mut editor = ten_rows();
    assert!(editor.scroll_picker(2));
    assert_eq!(window(&editor), (2, Some(2)));
    keys(&mut editor, "end");
    assert_eq!(window(&editor), (7, Some(9)));
    assert!(editor.scroll_picker(-3));
    assert_eq!(window(&editor), (4, Some(6)));
    assert!(editor.scroll_picker(-1));
    assert_eq!(window(&editor), (3, Some(5)));
    assert!(editor.scroll_picker(100));
    assert_eq!(window(&editor), (7, Some(7)));

    let mut editor = on();
    open_at(&mut editor, &["a", "b"]);
    keys(&mut editor, "j");
    assert!(!editor.scroll_picker(3));
    assert!(!editor.scroll_picker(-3));
    assert_eq!(window(&editor), (0, Some(1)));
}

#[test]
fn the_row_to_select_is_waited_for_until_the_listing_ends() {
    let mut editor = on();
    open(&mut editor, "/w/src/c.rs", "");
    run(&mut editor, "file_explorer_in_current_buffer_directory");
    let (id, generation, _) = listing(&mut editor);
    assert!(editor.explorer_listed(id, generation, vec![entry("a.rs"), entry("b.rs")], false));
    assert_eq!(selected_name(&editor).as_deref(), Some("a.rs"));
    assert!(editor.explorer_listed(id, generation, vec![entry("c.rs")], true));
    assert_eq!(selected_name(&editor).as_deref(), Some("c.rs"));
}

#[test]
fn a_directory_does_not_open_in_a_split() {
    let mut editor = on();
    open_at(&mut editor, &["src/"]);
    keys(&mut editor, "C-v C-s");
    assert_eq!(listings(&mut editor), []);
    assert_eq!(explorer(&editor).dir(), Path::new(ROOT));
}

#[test]
fn shift_scrolls_the_preview_of_the_selected_row_only() {
    let top = |editor: &Editor| match editor.picker_preview().map(|pane| pane.body) {
        Some(PreviewBody::Text { top, .. }) => top,
        body => panic!("{body:?}"),
    };
    let mut editor = on();
    editor.set_picker_room(10, Some(5));
    let text = "line\n".repeat(50);
    open(&mut editor, "/w/a.rs", &text);
    open(&mut editor, "/w/b.rs", &text);
    open_at(&mut editor, &["a.rs", "b.rs"]);
    assert_eq!(top(&editor), 0);
    for (key, expected) in [
        ("S-down", 1),
        ("S-pagedown", 6),
        ("S-down", 7),
        ("S-up", 6),
        ("S-pageup", 1),
    ] {
        keys(&mut editor, key);
        assert_eq!(top(&editor), expected, "{key}");
        assert_eq!(selected_name(&editor).as_deref(), Some("a.rs"), "{key}");
    }
    keys(&mut editor, "down");
    assert_eq!(selected_name(&editor).as_deref(), Some("b.rs"));
    assert_eq!(top(&editor), 0);
    keys(&mut editor, "up");
    assert_eq!(selected_name(&editor).as_deref(), Some("a.rs"));
    assert_eq!(top(&editor), 1);
}

#[test]
fn moving_keys_take_their_modifier_only() {
    let mut editor = on();
    editor.set_picker_room(4, None);
    open_at(&mut editor, &["0", "1", "2", "3", "4", "5", "6", "7", "8"]);
    for (key, row) in [
        ("down", 5),
        ("C-n", 5),
        ("j", 5),
        ("up", 3),
        ("C-p", 3),
        ("k", 3),
        ("C-d", 6),
        ("C-u", 2),
        ("pagedown", 8),
        ("pageup", 0),
        ("home", 0),
        ("end", 8),
        ("G", 8),
        ("g", 4),
        ("n", 4),
        ("u", 4),
        ("C-down", 4),
        ("A-down", 4),
        ("S-down", 4),
        ("C-up", 4),
        ("A-up", 4),
        ("S-up", 4),
        ("C-pagedown", 4),
        ("C-pageup", 4),
        ("S-pagedown", 4),
        ("S-pageup", 4),
        ("A-n", 4),
        ("A-d", 4),
        ("A-u", 4),
        ("C-home", 4),
        ("C-end", 4),
    ] {
        keys(&mut editor, "home j j j j");
        keys(&mut editor, key);
        assert_eq!(explorer(&editor).selected(), Some(row), "{key}");
    }
    keys(&mut editor, "end g j g");
    assert_eq!(explorer(&editor).selected(), Some(8));
    keys(&mut editor, "g");
    assert_eq!(explorer(&editor).selected(), Some(0));
}

/// The mode, the text typed and the cursor in it.
type Line = (ExplorerMode, Option<String>, usize);

fn filter_line(editor: &Editor) -> Line {
    let explorer = explorer(editor);
    (
        explorer.mode(),
        explorer.filter().map(str::to_owned),
        explorer.filter_cursor(),
    )
}

fn edit_line(editor: &Editor) -> Line {
    let explorer = explorer(editor);
    let edit = explorer.edit_row();
    (
        explorer.mode(),
        edit.map(|edit| edit.text.to_owned()),
        edit.map_or(0, |edit| edit.cursor),
    )
}

/// What the keys of a typed line do to `ab cde` with the cursor before
/// the `e`; a key with a modifier it does not take does nothing.
const LINE_KEYS: &[(&str, &str, usize)] = &[
    ("backspace", "ab ce", 4),
    ("del", "ab cd", 5),
    ("left", "ab cde", 4),
    ("right", "ab cde", 6),
    ("home", "ab cde", 0),
    ("end", "ab cde", 6),
    ("C-a", "ab cde", 0),
    ("C-e", "ab cde", 6),
    ("C-u", "e", 0),
    ("C-w", "ab e", 3),
    ("a", "ab cdae", 6),
    ("e", "ab cdee", 6),
    ("u", "ab cdue", 6),
    ("w", "ab cdwe", 6),
    ("c", "ab cdce", 6),
    ("C-esc", "ab cde", 5),
    ("A-esc", "ab cde", 5),
    ("S-esc", "ab cde", 5),
    ("C-ret", "ab cde", 5),
    ("A-ret", "ab cde", 5),
    ("S-ret", "ab cde", 5),
    ("C-backspace", "ab cde", 5),
    ("A-backspace", "ab cde", 5),
    ("S-backspace", "ab cde", 5),
    ("C-del", "ab cde", 5),
    ("A-del", "ab cde", 5),
    ("S-del", "ab cde", 5),
    ("C-left", "ab cde", 5),
    ("A-left", "ab cde", 5),
    ("S-left", "ab cde", 5),
    ("C-right", "ab cde", 5),
    ("A-right", "ab cde", 5),
    ("S-right", "ab cde", 5),
    ("C-home", "ab cde", 5),
    ("A-home", "ab cde", 5),
    ("S-home", "ab cde", 5),
    ("C-end", "ab cde", 5),
    ("A-end", "ab cde", 5),
    ("S-end", "ab cde", 5),
    ("A-a", "ab cde", 5),
    ("A-e", "ab cde", 5),
    ("A-u", "ab cde", 5),
    ("A-w", "ab cde", 5),
    ("A-c", "ab cde", 5),
];

#[test]
fn filter_keys_take_their_modifier_only() {
    let mut editor = on();
    open_at(&mut editor, &["a", "b"]);
    let start = |editor: &mut Editor| {
        keys(editor, "/ C-u a b space c d e left");
        assert_eq!(
            filter_line(editor),
            (ExplorerMode::Filter, Some("ab cde".to_owned()), 5)
        );
    };
    for &(key, text, cursor) in LINE_KEYS {
        start(&mut editor);
        keys(&mut editor, key);
        assert_eq!(
            filter_line(&editor),
            (ExplorerMode::Filter, Some(text.to_owned()), cursor),
            "{key}"
        );
        keys(&mut editor, "esc");
    }
    start(&mut editor);
    keys(&mut editor, "ret");
    assert_eq!(
        filter_line(&editor),
        (ExplorerMode::Rows, Some("ab cde".to_owned()), 5)
    );
    start(&mut editor);
    keys(&mut editor, "esc");
    assert_eq!(filter_line(&editor), (ExplorerMode::Rows, None, 0));
    keys(&mut editor, "/ C-backspace");
    assert_eq!(
        filter_line(&editor),
        (ExplorerMode::Filter, Some(String::new()), 0)
    );
    keys(&mut editor, "backspace");
    assert_eq!(filter_line(&editor), (ExplorerMode::Rows, None, 0));
}

#[test]
fn name_keys_take_their_modifier_only() {
    let mut editor = on();
    open_at(&mut editor, &["ab cde"]);
    let start = |editor: &mut Editor| {
        keys(editor, "R left");
        assert_eq!(
            edit_line(editor),
            (ExplorerMode::Edit, Some("ab cde".to_owned()), 5)
        );
    };
    for &(key, text, cursor) in LINE_KEYS {
        start(&mut editor);
        keys(&mut editor, key);
        assert_eq!(
            edit_line(&editor),
            (ExplorerMode::Edit, Some(text.to_owned()), cursor),
            "{key}"
        );
        keys(&mut editor, "esc");
    }
    for key in ["ret", "esc", "C-c"] {
        start(&mut editor);
        keys(&mut editor, key);
        assert_eq!(edit_line(&editor), (ExplorerMode::Rows, None, 0), "{key}");
    }
}

#[test]
fn esc_clears_marks_or_what_was_taken_before_it_closes() {
    let mut editor = on();
    open_at(&mut editor, &["a", "b"]);
    keys(&mut editor, "space esc");
    assert_eq!(explorer(&editor).marked_count(), 0);
    keys(&mut editor, "y esc");
    assert_eq!(editor.explorer_taken(), None);
    assert!(editor.explorer().is_some());
    keys(&mut editor, "esc");
    assert!(editor.explorer().is_none());
}

#[test]
fn an_older_failed_listing_or_one_a_deep_search_replaced_is_dropped() {
    let mut editor = on();
    run(&mut editor, "file_explorer");
    let (id, old, _) = listing(&mut editor);
    editor.refresh_explorer();
    let (_, new, _) = listing(&mut editor);
    assert!(!editor.explorer_list_failed(id, old, "gone"));
    assert_eq!(explorer(&editor).error(), None);
    keys(&mut editor, "tab");
    assert!(!editor.explorer_list_failed(id, new, "gone"));
    assert_eq!(explorer(&editor).error(), None);
}

#[test]
fn a_failed_deep_listing_ends_it_and_says_so() {
    let mut editor = on();
    open_at(&mut editor, &["a"]);
    keys(&mut editor, "tab");
    let old = editor.listing_id().unwrap_or_else(|| panic!("no listing"));
    keys(&mut editor, "h tab");
    let id = editor.listing_id().unwrap_or_else(|| panic!("no listing"));
    assert!(!editor.picker_error(old, "gone"));
    assert!(explorer(&editor).is_stale());
    assert_eq!(editor.message(), None);
    assert!(editor.picker_error(id, "gone"));
    assert!(!explorer(&editor).is_stale());
    assert_eq!(editor.message(), Some("cannot list files: gone"));
}

#[test]
fn an_empty_directory_previews_as_empty() {
    let mut editor = on();
    editor.set_picker_room(10, Some(9));
    open_at(&mut editor, &["src/"]);
    let (picker, generation, path) = editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::File(FileRequest::PreviewDir {
                picker,
                generation,
                path,
                ..
            }) => Some((picker, generation, path)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no preview asked"));
    let listing = PreviewFile::Listing(String::new());
    assert!(editor.preview_result(picker, generation, path, listing));
    assert!(matches!(
        editor.picker_preview().map(|pane| pane.body),
        Some(PreviewBody::Message("empty"))
    ));
}

#[test]
fn a_directory_that_was_a_file_asks_for_no_colors() {
    let mut editor = on();
    editor.set_languages(glyph_config::Languages::builtin());
    editor.set_picker_room(10, Some(9));
    open_at(&mut editor, &["x.rs"]);
    editor.refresh_explorer();
    let requests = editor.take_requests();
    let [
        Request::File(FileRequest::ListDir {
            explorer,
            generation: listed,
            ..
        }),
        Request::File(FileRequest::Preview {
            picker,
            generation,
            path,
            ..
        }),
    ] = requests.as_slice()
    else {
        panic!("{requests:?}");
    };
    let text = PreviewFile::Text {
        text: Rope::from_str("fn a"),
        syntax: None,
    };
    assert!(editor.preview_result(*picker, *generation, path.clone(), text));
    assert!(!editor.preview_colors(*picker, *generation, path, None));
    assert!(editor.explorer_listed(*explorer, *listed, vec![entry("x.rs/")], true));
    editor.set_picker_room(10, Some(9));
    let asked = editor.take_requests();
    assert!(
        !asked
            .iter()
            .any(|request| matches!(request, Request::File(FileRequest::PreviewColors { .. }))),
        "{asked:?}"
    );
}
