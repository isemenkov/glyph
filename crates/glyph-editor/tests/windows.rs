use std::path::PathBuf;
use std::time::Instant;

use glyph_core::Selection;
use glyph_editor::{
    Editor, EditorError, FileRequest, Invocation, Mode, PasteError, PromptKind, Request,
    SearchRequest, UiRequest, WindowId,
};

use crate::common::{keys, taken};
use crate::explorer::{answer, names, on, open_at};
use crate::picker::{file_picker, listed, open, rankings, type_text};

/// `/w/a.rs` and `/w/b.rs` open, `b.rs` shown with its second char
/// selected.
fn editor() -> Editor {
    let mut editor = on();
    open(&mut editor, "a.rs", "alpha\n");
    open(&mut editor, "b.rs", "beta\ngamma\n");
    let view = editor.focused();
    editor
        .set_selection(view, Selection::single(1, 2))
        .unwrap_or_else(|err| panic!("{err}"));
    editor.take_requests();
    editor
}

/// A second window made with `C-w n` and made active.
fn second(editor: &mut Editor) -> (WindowId, WindowId) {
    let first = editor.active_window();
    keys(editor, "C-w n");
    let requests = taken(editor);
    let [Request::Ui(UiRequest::NewWindow { window })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    assert_eq!(editor.active_window(), first);
    activate(editor, *window);
    (first, *window)
}

fn activate(editor: &mut Editor, id: WindowId) {
    editor.activate(id).unwrap_or_else(|err| panic!("{err}"));
}

fn text(editor: &Editor) -> String {
    editor.focused_document().text().to_string()
}

#[test]
fn both_keys_open_a_window_and_the_palette_lists_it() {
    let mut editor = editor();
    for sequence in ["C-w n", "C-w C-n"] {
        keys(&mut editor, sequence);
        let requests = taken(&mut editor);
        assert!(
            matches!(
                requests.as_slice(),
                [Request::Ui(UiRequest::NewWindow { .. })]
            ),
            "{sequence}: {requests:?}"
        );
    }
    assert_eq!(editor.windows().len(), 3);
    let opened = editor.run("command_palette", Invocation::new(Instant::now()));
    assert_eq!(opened, Ok(()));
    let listed = editor.picker().is_some_and(|picker| {
        picker
            .items()
            .iter()
            .any(|item| &*item.cells[0].text == "new_window")
    });
    assert!(listed);
}

#[test]
fn a_new_window_shows_the_focused_document_as_a_split_would() {
    let mut editor = editor();
    let document = editor.focused_view().document();
    let tabs = editor.tabs();
    let (first, window) = second(&mut editor);
    assert_ne!(first, window);
    assert_eq!(editor.focused_view().document(), document);
    assert_eq!(editor.focused_view().selection(), &Selection::single(1, 2));
    assert_eq!(editor.tabs(), tabs);
    assert_eq!(editor.mode(), Mode::Normal);
    assert_eq!(editor.layout().leaves(), [editor.focused()]);
    assert_eq!(editor.window_of_view(editor.focused()), Some(window));
}

#[test]
fn edits_and_undo_are_shared_and_modes_are_not() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    activate(&mut editor, first);
    keys(&mut editor, "i x");
    assert_eq!(editor.mode(), Mode::Insert);
    activate(&mut editor, window);
    assert_eq!(editor.mode(), Mode::Normal);
    assert_eq!(text(&editor), "bxeta\ngamma\n");
    keys(&mut editor, "u");
    assert_eq!(text(&editor), "beta\ngamma\n");
    activate(&mut editor, first);
    assert_eq!(editor.mode(), Mode::Insert);
    assert_eq!(text(&editor), "beta\ngamma\n");
}

#[test]
fn closing_the_last_buffer_shows_the_dashboard_in_that_window_only() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    keys(&mut editor, "i");
    activate(&mut editor, first);
    keys(&mut editor, ": b c ret : b c ret");
    assert!(editor.dashboard().is_some());
    let scratch = editor.focused_view().document();
    activate(&mut editor, window);
    assert!(editor.dashboard().is_none());
    assert_eq!(editor.mode(), Mode::Insert);
    assert_eq!(editor.focused_view().document(), scratch);
}

#[test]
fn activating_another_window_seals_the_typing_left() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    activate(&mut editor, first);
    keys(&mut editor, "i x");
    activate(&mut editor, window);
    keys(&mut editor, "i y esc");
    activate(&mut editor, first);
    keys(&mut editor, "z esc");
    assert_eq!(text(&editor), "bxyzeta\ngamma\n");
    keys(&mut editor, "u");
    assert_eq!(text(&editor), "bxyeta\ngamma\n");
    keys(&mut editor, "u u");
    assert_eq!(text(&editor), "beta\ngamma\n");
}

#[test]
fn prompts_pickers_and_explorers_stay_in_their_window() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    activate(&mut editor, first);
    keys(&mut editor, ":");
    assert!(editor.prompt().is_some());
    activate(&mut editor, window);
    assert!(editor.prompt().is_none());
    let picker = file_picker(&mut editor);
    assert_eq!(editor.window_of_picker(picker), Some(window));
    activate(&mut editor, first);
    assert!(editor.picker().is_none());
    assert_eq!(editor.window_of_picker(picker), Some(window));
    assert!(editor.picker_items(picker, vec!["a.rs".to_owned()], true));
    activate(&mut editor, window);
    assert_eq!(editor.picker().map(glyph_editor::Picker::total), Some(1));
}

#[test]
fn a_ranking_not_taken_is_asked_again_when_its_window_is_active_again() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    let picker = listed(&mut editor, &["a.rs", "b.rs"], true);
    type_text(&mut editor, "a");
    let asked = rankings(&mut editor);
    assert!(matches!(asked.as_slice(), [(id, _, query, _)] if *id == picker && query == "a"));
    activate(&mut editor, first);
    assert_eq!(rankings(&mut editor).len(), 0);
    activate(&mut editor, window);
    let again = rankings(&mut editor);
    assert!(matches!(again.as_slice(), [(id, _, query, _)] if *id == picker && query == "a"));
    let (id, generation, _, ranked) = again.into_iter().next().unwrap_or_else(|| panic!());
    assert!(editor.picker_ranked(id, generation, ranked));
    activate(&mut editor, first);
    activate(&mut editor, window);
    assert_eq!(rankings(&mut editor).len(), 0);
}

#[test]
fn rows_taken_in_one_explorer_paste_in_another_and_both_refresh() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    activate(&mut editor, first);
    open_at(&mut editor, &["sub/", "a.rs", "b.rs"]);
    keys(&mut editor, "j y");
    assert_eq!(editor.explorer_taken(), Some((1, true)));
    activate(&mut editor, window);
    assert!(editor.explorer().is_none());
    open_at(&mut editor, &["sub/", "a.rs", "b.rs"]);
    keys(&mut editor, "g g l");
    answer(&mut editor, &[]);
    assert_eq!(names(&editor), Vec::<String>::new());
    keys(&mut editor, "p");
    assert_eq!(editor.explorer_taken(), None);
    let requests: Vec<Request> = editor
        .take_requests()
        .into_iter()
        .filter(|request| matches!(request, Request::File(FileRequest::FileOp { .. })))
        .collect();
    let [Request::File(FileRequest::FileOp { op, ops })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    let outcome = glyph_editor::FileOpsOutcome {
        done: ops.clone(),
        ..glyph_editor::FileOpsOutcome::default()
    };
    editor.file_ops_done(*op, outcome);
    let dirs: Vec<PathBuf> = editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::File(FileRequest::ListDir { dir, .. }) => Some(dir),
            _ => None,
        })
        .collect();
    assert_eq!(dirs, [PathBuf::from("/w"), PathBuf::from("/w/sub")]);
}

#[test]
fn registers_and_marks_are_shared() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    activate(&mut editor, first);
    keys(&mut editor, "y M a");
    activate(&mut editor, window);
    keys(&mut editor, "g g p");
    assert_eq!(text(&editor), "beeta\ngamma\n");
    keys(&mut editor, "j ' a");
    assert_eq!(editor.focused_view().selection().primary().from(), 2);
}

#[test]
fn quit_on_a_window_s_last_view_closes_the_window() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    keys(&mut editor, "i x esc");
    let view = editor.focused();
    keys(&mut editor, ": q ret");
    assert_eq!(editor.active_window(), first);
    assert_eq!(editor.windows(), [first]);
    assert!(editor.view(view).is_err());
    assert_eq!(editor.window_of_view(view), None);
    assert!(editor.focused_document().is_modified());
    assert!(editor.prompt().is_none());
    let requests = taken(&mut editor);
    assert!(requests.contains(&Request::Ui(UiRequest::CloseWindow { window })));
    assert!(
        !requests
            .iter()
            .any(|request| matches!(request, Request::Ui(UiRequest::Quit { .. })))
    );
}

#[test]
fn quit_on_the_last_window_asks_first() {
    let mut editor = editor();
    let (_, window) = second(&mut editor);
    keys(&mut editor, "i x esc");
    keys(&mut editor, ": q ret");
    assert_ne!(editor.active_window(), window);
    keys(&mut editor, ": q ret");
    assert!(matches!(
        editor.prompt().map(glyph_editor::Prompt::kind),
        Some(PromptKind::Quit { .. })
    ));
}

#[test]
fn quit_all_from_any_window_asks_first() {
    let mut editor = editor();
    second(&mut editor);
    keys(&mut editor, "i x esc");
    keys(&mut editor, ": q a ret");
    assert!(matches!(
        editor.prompt().map(glyph_editor::Prompt::kind),
        Some(PromptKind::Quit { .. })
    ));
    assert_eq!(editor.windows().len(), 2);
}

#[test]
fn the_last_window_cannot_be_closed() {
    let mut editor = editor();
    let only = editor.active_window();
    assert_eq!(editor.close_window(only), Err(EditorError::LastWindow));
    assert_eq!(editor.windows(), [only]);
}

#[test]
fn results_for_a_closed_window_are_dropped() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    let picker = file_picker(&mut editor);
    editor
        .close_window(window)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.active_window(), first);
    assert_eq!(editor.window_of_picker(picker), None);
    assert!(!editor.picker_items(picker, vec!["a.rs".to_owned()], true));
    assert!(editor.picker().is_none());
}

#[test]
fn windows_are_numbered_in_opening_order_and_ids_never_come_back() {
    let mut editor = editor();
    let first = editor.active_window();
    assert_eq!(editor.window_number(first), Some((1, 1)));
    let a = editor.new_window();
    let b = editor.new_window();
    assert_eq!(editor.window_number(a), Some((2, 3)));
    assert_eq!(editor.window_number(b), Some((3, 3)));
    editor.close_window(a).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(editor.window_number(b), Some((2, 2)));
    assert_eq!(editor.window_number(a), None);
    let c = editor.new_window();
    assert!(c > b);
    assert_eq!(editor.activate(a), Err(EditorError::UnknownWindow(a)));
}

#[test]
fn a_search_answer_reaches_the_window_that_asked() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    keys(&mut editor, "/ e t ret");
    let requests = editor.take_requests();
    let Some((document, version, generation)) = requests.iter().find_map(|request| match request {
        Request::Search(SearchRequest::FindAll {
            document,
            version,
            generation,
            ..
        }) => Some((*document, *version, *generation)),
        _ => None,
    }) else {
        panic!("{requests:?}");
    };
    activate(&mut editor, first);
    let ranges = vec![glyph_core::Range::new(1, 3)];
    assert!(editor.search_result(document, version, generation, ranges, false));
    assert!(editor.search_hits().is_none());
    activate(&mut editor, window);
    assert!(editor.search_hits().is_some());
}

#[test]
fn a_prompt_answer_reaches_the_window_that_asked() {
    let mut editor = editor();
    let text = format!("start\n{}far", "......\n".repeat(1 << 20));
    let file = glyph_editor::FileText::new(glyph_core::Rope::from_str(&text));
    editor.open_file("/far".into(), file, glyph_editor::Place::Focused);
    let (first, window) = second(&mut editor);
    keys(&mut editor, "/ f a r");
    let requests = editor.take_requests();
    let Some(generation) = requests.iter().find_map(|request| match request {
        Request::Search(SearchRequest::FindPrompt { generation, .. }) => Some(*generation),
        _ => None,
    }) else {
        panic!("{requests:?}");
    };
    activate(&mut editor, first);
    let before = editor.focused_view().selection().clone();
    assert_eq!(editor.prompt_searches(), [generation]);
    let end = text.len();
    let range = glyph_core::Range::new(end - 3, end);
    let found = glyph_core::search::Found {
        range,
        wrapped: false,
    };
    assert!(editor.prompt_result(generation, Some(found)));
    assert_eq!(*editor.focused_view().selection(), before);
    activate(&mut editor, window);
    assert_eq!(editor.focused_view().selection().primary(), range);
}

#[test]
fn drawing_another_window_seals_nothing() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    activate(&mut editor, first);
    keys(&mut editor, "i x");
    assert_eq!(editor.show_window(window), Ok(()));
    assert_eq!(editor.show_window(first), Ok(()));
    keys(&mut editor, "y esc u");
    assert_eq!(text(&editor), "beta\ngamma\n");
}

#[test]
fn a_paste_timeout_reaches_the_window_that_waits() {
    let mut editor = editor();
    editor.set_clipboard_available(true);
    let (first, window) = second(&mut editor);
    keys(&mut editor, "space p");
    let requests = taken(&mut editor);
    let [Request::Ui(UiRequest::Paste { seq, .. })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    activate(&mut editor, first);
    assert_eq!(
        editor.paste_timeout(*seq),
        Err(EditorError::Paste(PasteError::TimedOut))
    );
    activate(&mut editor, window);
    assert_eq!(editor.waiting_paste(), None);
}

#[test]
fn a_new_window_takes_the_size_and_the_jumps_along() {
    let mut editor = editor();
    let view = editor.focused();
    assert_eq!(editor.set_view_size(view, 20, 90), Ok(()));
    keys(&mut editor, "g e g g");
    let jumps = editor.focused_view().jumps().clone();
    assert_ne!(jumps.entries().len(), 0);
    second(&mut editor);
    let view = editor.focused_view();
    assert_eq!((view.height(), view.width()), (20, 90));
    assert_eq!(view.jumps(), &jumps);
}

#[test]
fn going_to_a_window_on_another_document_ends_the_undo_step_too() {
    let mut editor = editor();
    let (first, window) = second(&mut editor);
    open(&mut editor, "c.rs", "sea\n");
    activate(&mut editor, first);
    keys(&mut editor, "i x");
    activate(&mut editor, window);
    assert_eq!(editor.show_window(first), Ok(()));
    keys(&mut editor, "y esc u");
    assert_eq!(text(&editor), "bxeta\ngamma\n");
}

#[test]
fn the_listings_of_every_window_are_wanted() {
    let mut editor = editor();
    assert_eq!(editor.listing_ids(), []);
    let here = file_picker(&mut editor);
    let window = editor.new_window();
    activate(&mut editor, window);
    taken(&mut editor);
    let there = file_picker(&mut editor);
    let mut ids = editor.listing_ids();
    ids.sort_unstable();
    assert_eq!(ids, [here, there]);
}

#[test]
fn the_command_line_opens_a_window() {
    let mut editor = editor();
    assert_eq!(editor.run_typed("new-window", Instant::now()), Ok(()));
    assert_eq!(editor.windows().len(), 2);
}

#[test]
fn a_paste_goes_to_the_window_that_waits() {
    let mut editor = editor();
    editor.set_clipboard_available(true);
    let (first, window) = second(&mut editor);
    keys(&mut editor, "space p");
    let requests = taken(&mut editor);
    let [Request::Ui(UiRequest::Paste { seq, target })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    activate(&mut editor, first);
    let pasted = editor.paste_result(*seq, *target, Ok("XY".to_owned()), Instant::now());
    assert_eq!(pasted, Ok(()));
    assert_eq!(text(&editor), "beXYta\ngamma\n");
    activate(&mut editor, window);
    assert_eq!(editor.waiting_paste(), None);
}

#[test]
fn the_overlays_of_every_window_are_named() {
    let mut editor = editor();
    assert_eq!(editor.overlay_ids(), []);
    open_at(&mut editor, &["a.rs"]);
    let explorer = crate::explorer::explorer(&editor).id();
    let window = editor.new_window();
    activate(&mut editor, window);
    taken(&mut editor);
    let picker = file_picker(&mut editor);
    let mut ids = editor.overlay_ids();
    ids.sort_unstable();
    assert_eq!(ids, [explorer, picker]);
}

#[test]
fn closing_a_window_only_drawn_keeps_the_typing_where_it_was() {
    let mut editor = editor();
    let first = editor.active_window();
    let drawn = editor.new_window();
    editor.new_window();
    keys(&mut editor, "i x");
    assert_eq!(editor.show_window(drawn), Ok(()));
    assert_eq!(editor.close_window(drawn), Ok(()));
    activate(&mut editor, first);
    keys(&mut editor, "y esc u");
    assert_eq!(text(&editor), "beta\ngamma\n");
}
