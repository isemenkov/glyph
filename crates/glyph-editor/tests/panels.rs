use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::common::{EditorBuilder, keys};
use glyph_config::{Key, KeyCode, Modifiers, keymap};
use glyph_core::{Rope, Selection};
use glyph_editor::{
    Diagnostic, DockSide, DocumentId, Editor, FileRequest, FileText, Focus, KeyPress, Keymap, Mode,
    PanelKind, PanelSettings, Place, Request, SavedDocks, Severity, ViewId, Where, cursor_position,
};

const TEXT: &str = "zero\none\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\n";

fn file(text: &str) -> FileText {
    FileText::new(Rope::from_str(text))
}

fn open(editor: &mut Editor, path: &str, text: &str) -> DocumentId {
    editor.open_file(PathBuf::from(path), file(text), Place::Focused)
}

/// `/t/a.txt` holding `TEXT` in the only view, with the built-in keymap.
fn editor() -> (Editor, DocumentId) {
    let mut editor = EditorBuilder::new().default_keymap().dirs("/t").build();
    let doc = open(&mut editor, "/t/a.txt", TEXT);
    let view = editor.focused();
    editor
        .set_view_size(view, 6, 80)
        .unwrap_or_else(|err| panic!("{err}"));
    editor.take_requests();
    (editor, doc)
}

fn line(editor: &Editor) -> usize {
    let text = editor.focused_document().text().slice(..);
    text.char_to_line(cursor_position(
        text,
        editor.focused_view().selection().primary(),
    ))
}

fn go(editor: &mut Editor, line: usize) {
    let at = editor.focused_document().text().line_to_char(line);
    let view = editor.focused();
    editor
        .set_selection(view, Selection::single(at, at + 1))
        .unwrap_or_else(|err| panic!("{err}"));
}

fn panel_focused(editor: &Editor, kind: PanelKind) -> bool {
    let id = editor.panel_of(kind).map(glyph_editor::Panel::id);
    matches!(editor.focused_on(), Focus::Panel(panel) if Some(panel) == id)
}

fn rows(editor: &Editor, kind: PanelKind) -> Vec<String> {
    editor.panel_of(kind).map_or_default(|panel| {
        panel
            .list()
            .rows()
            .iter()
            .map(|row| {
                let mut text = format!("{}{}", "  ".repeat(usize::from(row.depth)), row.label);
                if !row.right.is_empty() {
                    text.push_str(" | ");
                    text.push_str(&row.right);
                }
                text
            })
            .collect()
    })
}

fn selected(editor: &Editor, kind: PanelKind) -> usize {
    editor
        .panel_of(kind)
        .map_or(usize::MAX, |panel| panel.list().selected())
}

fn diagnostic(start: usize, end: usize, severity: Severity, message: &str) -> Diagnostic {
    Diagnostic {
        start,
        end,
        severity,
        message: message.to_owned(),
        source: Some("rustc".to_owned()),
        code: None,
        docs: None,
        server: 0,
    }
}

fn set_diagnostics(editor: &mut Editor, doc: DocumentId, items: Vec<Diagnostic>) {
    editor
        .set_diagnostics(doc, items)
        .unwrap_or_else(|err| panic!("{err}"));
    editor.settle_panels();
}

#[test]
fn a_toggle_opens_and_focuses_then_closes_and_returns() {
    let (mut editor, _) = editor();
    let view = editor.focused();
    keys(&mut editor, "space -");
    assert!(panel_focused(&editor, PanelKind::Problems));
    assert!(editor.docks().get(DockSide::Bottom).is_open());
    assert_eq!(editor.focused(), view);
    keys(&mut editor, "space -");
    assert_eq!(editor.focused_on(), Focus::View(view));
    assert!(!editor.docks().get(DockSide::Bottom).is_open());
}

#[test]
fn an_empty_dock_is_never_shown() {
    let (mut editor, _) = editor();
    keys(&mut editor, "space [");
    assert_eq!(editor.message(), Some("no panels in the left dock"));
    assert!(!editor.docks().get(DockSide::Left).is_shown());
    assert!(matches!(editor.focused_on(), Focus::View(_)));
    keys(&mut editor, "C-w h");
    assert!(matches!(editor.focused_on(), Focus::View(_)));
}

#[test]
fn the_panel_key_goes_there_and_back() {
    let (mut editor, _) = editor();
    keys(&mut editor, "space d");
    assert!(panel_focused(&editor, PanelKind::Problems));
    keys(&mut editor, "space d");
    assert!(matches!(editor.focused_on(), Focus::View(_)));
    keys(&mut editor, "space l");
    assert!(panel_focused(&editor, PanelKind::Locations));
    keys(&mut editor, "esc");
    assert!(matches!(editor.focused_on(), Focus::View(_)));
    assert!(editor.docks().get(DockSide::Bottom).is_open());
    keys(&mut editor, "space l q");
    assert!(!editor.docks().get(DockSide::Bottom).is_open());
    assert!(matches!(editor.focused_on(), Focus::View(_)));
}

#[test]
fn entering_a_panel_ends_insert_mode() {
    let (mut editor, _) = editor();
    keys(&mut editor, "i");
    assert_eq!(editor.mode(), Mode::Insert);
    editor.run_typed("problems", Instant::now()).ok();
    assert_eq!(editor.mode(), Mode::Normal);
    assert!(panel_focused(&editor, PanelKind::Problems));
}

/// `a` above `b`, `b` focused, the bottom dock open and unfocused.
fn stacked() -> (Editor, ViewId, ViewId) {
    let (mut editor, _) = editor();
    let a = editor.focused();
    keys(&mut editor, "C-w s");
    let b = editor.focused();
    keys(&mut editor, "space - esc");
    (editor, a, b)
}

#[test]
fn c_w_j_from_the_bottom_view_enters_the_bottom_dock_and_c_w_k_returns() {
    let (mut editor, a, b) = stacked();
    keys(&mut editor, "C-w k");
    assert_eq!(editor.focused_on(), Focus::View(a));
    keys(&mut editor, "C-w j");
    assert_eq!(editor.focused_on(), Focus::View(b));
    keys(&mut editor, "C-w j");
    assert!(panel_focused(&editor, PanelKind::Problems));
    keys(&mut editor, "C-w k");
    assert_eq!(editor.focused_on(), Focus::View(b));
}

#[test]
fn side_docks_are_entered_from_the_edge_views() {
    let (mut editor, _) = editor();
    editor.set_panel_settings(PanelSettings {
        problems: DockSide::Left,
        locations: DockSide::Right,
        ..PanelSettings::default()
    });
    let left = editor.focused();
    keys(&mut editor, "C-w v");
    let right = editor.focused();
    keys(&mut editor, "C-w l");
    assert_eq!(editor.focused_on(), Focus::View(right));
    keys(&mut editor, "space [ esc space ] esc");
    keys(&mut editor, "C-w l");
    assert!(panel_focused(&editor, PanelKind::Locations));
    keys(&mut editor, "C-w h");
    assert_eq!(editor.focused_on(), Focus::View(right));
    keys(&mut editor, "C-w h C-w h");
    assert!(panel_focused(&editor, PanelKind::Problems));
    keys(&mut editor, "C-w j");
    assert!(panel_focused(&editor, PanelKind::Problems));
    keys(&mut editor, "C-w l");
    assert_eq!(editor.focused_on(), Focus::View(left));
}

#[test]
fn c_w_w_cycles_views_only() {
    let (mut editor, a, b) = stacked();
    keys(&mut editor, "C-w w");
    assert_eq!(editor.focused_on(), Focus::View(a));
    keys(&mut editor, "C-w w");
    assert_eq!(editor.focused_on(), Focus::View(b));
    keys(&mut editor, "C-w j C-w w");
    assert_eq!(editor.focused_on(), Focus::View(b));
}

#[test]
fn no_room_to_draw_drops_the_focus_to_the_view() {
    let (mut editor, _) = editor();
    keys(&mut editor, "space d");
    editor.set_dock_size(DockSide::Bottom, 0, 80);
    assert!(matches!(editor.focused_on(), Focus::View(_)));
    keys(&mut editor, "C-w j");
    assert!(matches!(editor.focused_on(), Focus::View(_)));
    editor.set_dock_size(DockSide::Bottom, 5, 80);
    keys(&mut editor, "C-w j");
    assert!(panel_focused(&editor, PanelKind::Problems));
}

#[test]
fn text_commands_never_run_from_a_panel() {
    let (mut editor, doc) = editor();
    keys(&mut editor, "space d d x i");
    assert!(panel_focused(&editor, PanelKind::Problems));
    let text = editor
        .document(doc)
        .map_or_default(|doc| doc.text().to_string());
    assert_eq!(text, TEXT);
    assert_eq!(editor.mode(), Mode::Normal);
}

#[test]
fn global_commands_run_from_a_panel() {
    let (mut editor, _) = editor();
    keys(&mut editor, "space d space b");
    assert!(editor.picker().is_some());
    keys(&mut editor, "esc");
    keys(&mut editor, ":");
    assert!(editor.prompt().is_some());
}

#[test]
fn a_text_command_from_the_palette_returns_to_the_view_first() {
    let (mut editor, _) = editor();
    keys(&mut editor, "space d");
    editor
        .run(
            "goto_last_line",
            glyph_editor::Invocation::new(Instant::now()),
        )
        .unwrap_or_else(|err| panic!("{err}"));
    assert!(matches!(editor.focused_on(), Focus::View(_)));
    assert!(line(&editor) > 0);
}

#[test]
fn a_panel_binding_to_a_text_command_is_an_error() {
    let editor = Editor::with_builtin_commands();
    let user = keymap::parse(
        "[panel]\nj = \"panel_down\"\n\nd = \"delete_selection\"\n",
        Path::new("/c/glyph/keymap.toml"),
    )
    .unwrap_or_else(|err| panic!("{err:?}"));
    let errors = Keymap::resolve(&keymap::defaults(), &user, editor.registry())
        .err()
        .unwrap_or_default();
    let shown: Vec<String> = errors.iter().map(ToString::to_string).collect();
    assert_eq!(
        shown,
        ["/c/glyph/keymap.toml:4: delete_selection edits text and cannot run in a panel"]
    );
}

#[test]
fn grow_and_shrink_the_last_focused_dock_by_count() {
    let (mut editor, _) = editor();
    keys(&mut editor, "C-w >");
    assert_eq!(editor.message(), Some("no dock to resize"));
    keys(&mut editor, "space d C-w + esc");
    assert_eq!(editor.docks().get(DockSide::Bottom).size(), 14);
    keys(&mut editor, "3 C-w -");
    assert_eq!(editor.docks().get(DockSide::Bottom).size(), 8);
    keys(&mut editor, "9 C-w <");
    assert_eq!(editor.docks().get(DockSide::Bottom).size(), 3);
    assert!(editor.resize_dock(DockSide::Bottom, 500));
    assert_eq!(editor.docks().get(DockSide::Bottom).size(), 100);
}

/// `a.txt` with two problems, `b.rs` with one, both open.
fn with_problems() -> (Editor, DocumentId, DocumentId) {
    let (mut editor, a) = editor();
    let b = open(&mut editor, "/t/src/b.rs", "fn main() {}\nlet x;\n");
    editor.show_document(a).ok();
    set_diagnostics(
        &mut editor,
        a,
        vec![
            diagnostic(5, 8, Severity::Warning, "unused\nmore"),
            diagnostic(13, 14, Severity::Error, "bad"),
        ],
    );
    set_diagnostics(
        &mut editor,
        b,
        vec![diagnostic(17, 18, Severity::Error, "type")],
    );
    (editor, a, b)
}

#[test]
fn problems_are_grouped_by_file_and_ordered_by_severity() {
    let (editor, _, _) = with_problems();
    assert_eq!(
        rows(&editor, PanelKind::Problems),
        [
            "a.txt | E1 W1",
            "  bad | 4:1",
            "  unused | 2:1",
            "b.rs | E1",
            "  type | 2:5",
        ]
    );
    let panel = editor
        .panel_of(PanelKind::Problems)
        .unwrap_or_else(|| panic!("no panel"));
    assert_eq!(panel.count(), "E2 W1");
    assert_eq!(panel.list().rows()[1].detail, "rustc");
    assert_eq!(panel.list().rows()[3].detail, "src");
}

#[test]
fn problems_rebuild_only_when_diagnostics_change() {
    let (mut editor, a, _) = with_problems();
    keys(&mut editor, "space d j j j");
    assert_eq!(selected(&editor, PanelKind::Problems), 3);
    set_diagnostics(&mut editor, a, Vec::new());
    assert_eq!(
        rows(&editor, PanelKind::Problems),
        ["b.rs | E1", "  type | 2:5"]
    );
    assert_eq!(selected(&editor, PanelKind::Problems), 0);
    set_diagnostics(&mut editor, a, vec![diagnostic(0, 1, Severity::Hint, "h")]);
    assert_eq!(rows(&editor, PanelKind::Problems)[0], "a.txt");
    assert_eq!(
        rows(&editor, PanelKind::Problems)[selected(&editor, PanelKind::Problems)],
        "b.rs | E1"
    );
}

#[test]
fn no_problems_is_one_row() {
    let (mut editor, _) = editor();
    editor.settle_panels();
    assert_eq!(
        rows(&editor, PanelKind::Problems),
        ["No problems in open files"]
    );
    let panel = editor
        .panel_of(PanelKind::Problems)
        .unwrap_or_else(|| panic!("no panel"));
    assert_eq!(panel.count(), "");
}

#[test]
fn moving_in_problems_previews_and_ret_goes_there() {
    let (mut editor, a, b) = with_problems();
    let before = editor.focused_view().jumps().entries().len();
    keys(&mut editor, "space d j");
    assert!(panel_focused(&editor, PanelKind::Problems));
    assert_eq!(line(&editor), 3);
    assert_eq!(editor.focused_view().jumps().entries().len(), before);
    keys(&mut editor, "j");
    assert_eq!(line(&editor), 1);
    keys(&mut editor, "j j");
    assert_eq!(editor.focused_view().document(), b);
    keys(&mut editor, "ret");
    assert!(matches!(editor.focused_on(), Focus::View(_)));
    assert_eq!(editor.focused_view().document(), b);
    let entries = editor.focused_view().jumps().entries();
    let last = entries.last().unwrap_or_else(|| panic!("no jump"));
    assert_eq!(last.at(), &Where::Open(a));
    assert_eq!(cursor_position(TEXT.into(), last.selection().primary()), 0);
}

#[test]
fn preview_can_be_turned_off() {
    let (mut editor, _, _) = with_problems();
    editor.set_panel_settings(PanelSettings {
        preview: false,
        ..PanelSettings::default()
    });
    keys(&mut editor, "space d j j");
    assert_eq!(line(&editor), 0);
    keys(&mut editor, "ret");
    assert_eq!(line(&editor), 1);
}

#[test]
fn ret_on_a_group_folds_it_and_h_l_too() {
    let (mut editor, _, _) = with_problems();
    keys(&mut editor, "space d ret");
    assert_eq!(rows(&editor, PanelKind::Problems).len(), 3);
    keys(&mut editor, "l");
    assert_eq!(rows(&editor, PanelKind::Problems).len(), 5);
    keys(&mut editor, "j h");
    assert_eq!(rows(&editor, PanelKind::Problems).len(), 3);
    assert_eq!(selected(&editor, PanelKind::Problems), 0);
    keys(&mut editor, "G");
    assert_eq!(selected(&editor, PanelKind::Problems), 2);
    keys(&mut editor, "g g");
    assert_eq!(selected(&editor, PanelKind::Problems), 0);
}

#[test]
fn the_filter_narrows_rows_and_keeps_or_clears() {
    let (mut editor, _, _) = with_problems();
    keys(&mut editor, "space d / t y");
    assert_eq!(
        rows(&editor, PanelKind::Problems),
        ["b.rs | E1", "  type | 2:5"]
    );
    let list = editor
        .panel_of(PanelKind::Problems)
        .map_or_else(|| panic!("no panel"), |panel| panel.list().clone());
    assert_eq!(list.filter(), Some("ty"));
    assert_eq!(list.filter_cursor(), Some(2));
    keys(&mut editor, "ret");
    assert!(panel_focused(&editor, PanelKind::Problems));
    assert_eq!(rows(&editor, PanelKind::Problems).len(), 2);
    keys(&mut editor, "/ esc");
    assert_eq!(rows(&editor, PanelKind::Problems).len(), 5);
    let at = selected(&editor, PanelKind::Problems);
    keys(&mut editor, "/ C-n");
    assert_ne!(selected(&editor, PanelKind::Problems), at);
    keys(&mut editor, "C-p");
    assert_eq!(selected(&editor, PanelKind::Problems), at);
}

#[test]
fn tab_switches_the_panels_of_a_dock() {
    let (mut editor, _) = editor();
    keys(&mut editor, "space d tab");
    assert!(panel_focused(&editor, PanelKind::Locations));
    keys(&mut editor, "S-tab");
    assert!(panel_focused(&editor, PanelKind::Problems));
}

/// Marks `a`, `b`, `c` on lines 2, 5 and 8.
fn marked() -> (Editor, DocumentId) {
    let (mut editor, doc) = editor();
    for (name, line) in [('a', 2), ('b', 5), ('c', 8)] {
        go(&mut editor, line);
        keys(&mut editor, &format!("M {name}"));
    }
    go(&mut editor, 0);
    (editor, doc)
}

#[test]
fn c_q_keeps_every_matched_row_and_stays_in_the_view() {
    let (mut editor, _) = marked();
    keys(&mut editor, "space ' C-q");
    assert!(editor.picker().is_none());
    assert!(matches!(editor.focused_on(), Focus::View(_)));
    assert_eq!(
        rows(&editor, PanelKind::Locations),
        ["a.txt | 3", "  two | 3:1", "  five | 6:1", "  eight | 9:1"]
    );
    assert_eq!(selected(&editor, PanelKind::Locations), 1);
    let panel = editor
        .panel_of(PanelKind::Locations)
        .unwrap_or_else(|| panic!("no panel"));
    assert_eq!(panel.title(), "Marks");
    assert_eq!(panel.count(), "3");
    let bottom = editor.docks().get(DockSide::Bottom);
    assert!(bottom.is_open());
    assert_eq!(bottom.active(), Some(panel.id()));
}

#[test]
fn c_q_takes_the_marked_rows_in_item_order() {
    let (mut editor, _) = marked();
    keys(&mut editor, "space ' tab down tab C-q");
    assert_eq!(
        rows(&editor, PanelKind::Locations),
        ["a.txt | 2", "  two | 3:1", "  eight | 9:1"]
    );
}

#[test]
fn c_q_takes_the_matched_rows_in_rank_order() {
    let (mut editor, _) = marked();
    keys(&mut editor, "space ' f i v");
    crate::picker::answer(&mut editor);
    keys(&mut editor, "C-q");
    assert_eq!(
        rows(&editor, PanelKind::Locations),
        ["a.txt | 1", "  five | 6:1"]
    );
}

#[test]
fn bracket_q_steps_through_the_locations_wrapping() {
    let (mut editor, _) = marked();
    keys(&mut editor, "] l");
    assert_eq!(editor.message(), Some("no locations"));
    keys(&mut editor, "space ' C-q ] l");
    assert_eq!(line(&editor), 2);
    assert_eq!(editor.message(), Some("location 1 of 3"));
    keys(&mut editor, "] l ] l");
    assert_eq!(line(&editor), 8);
    keys(&mut editor, "] l");
    assert_eq!(
        (line(&editor), editor.message()),
        (2, Some("location 1 of 3"))
    );
    keys(&mut editor, "[ l");
    assert_eq!(
        (line(&editor), editor.message()),
        (8, Some("location 3 of 3"))
    );
    assert_eq!(selected(&editor, PanelKind::Locations), 3);
    keys(&mut editor, "C-o");
    assert_eq!(line(&editor), 2);
}

#[test]
fn locations_follow_edits() {
    let (mut editor, doc) = marked();
    keys(&mut editor, "space ' C-q");
    go(&mut editor, 0);
    keys(&mut editor, "i n e w ret esc");
    keys(&mut editor, "] l");
    assert_eq!(line(&editor), 3);
    editor.settle_panels();
    assert_eq!(rows(&editor, PanelKind::Locations)[1], "  two | 4:1");
    go(&mut editor, 6);
    keys(&mut editor, "x d");
    let text = editor
        .document(doc)
        .map_or_default(|doc| doc.text().to_string());
    assert!(!text.contains("five"), "{text}");
    keys(&mut editor, "] l");
    assert_eq!(line(&editor), 6);
}

#[test]
fn a_closed_file_previews_as_one_preview_document() {
    let (mut editor, a) = editor();
    let b = open(&mut editor, "/t/b.txt", "bee\none\n");
    let c = open(&mut editor, "/t/c.txt", "sea\none\ntwo\n");
    go(&mut editor, 1);
    keys(&mut editor, "M c");
    editor.show_document(b).ok();
    go(&mut editor, 1);
    keys(&mut editor, "M b");
    editor.show_document(a).ok();
    editor.close_document(b).ok();
    editor.close_document(c).ok();
    editor.take_requests();
    keys(&mut editor, "space ' C-q space l k");
    let opened = |editor: &mut Editor| -> Vec<PathBuf> {
        editor
            .take_requests()
            .into_iter()
            .filter_map(|request| match request {
                Request::File(FileRequest::Open { path, .. }) => Some(path),
                _ => None,
            })
            .collect()
    };
    keys(&mut editor, "j");
    assert_eq!(opened(&mut editor), [PathBuf::from("/t/b.txt")]);
    let b = open(&mut editor, "/t/b.txt", "bee\none\n");
    assert_eq!(editor.preview_document(), Some(b));
    assert_eq!(line(&editor), 1);
    keys(&mut editor, "j j");
    assert_eq!(opened(&mut editor), [PathBuf::from("/t/c.txt")]);
    let c = open(&mut editor, "/t/c.txt", "sea\none\ntwo\n");
    assert_eq!(editor.preview_document(), Some(c));
    assert!(editor.document(b).is_err());
    assert!(editor.dashboard().is_none());
    keys(&mut editor, "ret");
    assert_eq!(editor.preview_document(), None);
    assert!(editor.document(c).is_ok());
}

#[test]
fn an_edit_makes_the_preview_document_ordinary() {
    let (mut editor, a) = editor();
    let b = open(&mut editor, "/t/b.txt", "bee\none\n");
    go(&mut editor, 1);
    keys(&mut editor, "M b");
    editor.show_document(a).ok();
    editor.close_document(b).ok();
    keys(&mut editor, "space ' C-q space l k j");
    let b = open(&mut editor, "/t/b.txt", "bee\none\n");
    assert_eq!(editor.preview_document(), Some(b));
    keys(&mut editor, "esc i x esc");
    assert_eq!(editor.preview_document(), None);
}

#[test]
fn docks_come_back_with_the_session() {
    let (mut editor, _) = editor();
    keys(&mut editor, "space l C-w + C-w +");
    let workspace = editor.session().unwrap_or_else(|| panic!("no session"));
    let docks = &workspace.windows[0].docks;
    assert!(docks.bottom.open);
    assert_eq!(docks.bottom.size, Some(16));
    assert_eq!(docks.bottom.active.as_deref(), Some("locations"));
    assert_eq!(
        docks.bottom.panels,
        ["problems", "locations", "comments"].map(str::to_owned)
    );
    let mut restored = Editor::with_builtin_commands();
    restored.restore_session(workspace);
    assert!(panel_focused(&restored, PanelKind::Locations));
    assert_eq!(restored.docks().get(DockSide::Bottom).size(), 16);
}

#[test]
fn a_session_without_docks_loads_with_closed_docks() {
    let (editor, _) = editor();
    let mut workspace = editor.session().unwrap_or_else(|| panic!("no session"));
    workspace.windows[0].docks = SavedDocks::default();
    workspace.windows[0].focus_panel = None;
    let mut value = serde_json::to_value(&workspace).unwrap_or_else(|err| panic!("{err}"));
    if let Some(object) = value["windows"][0].as_object_mut() {
        assert!(object.remove("docks").is_some());
        assert!(object.remove("focus-panel").is_some());
    }
    let back: glyph_editor::Workspace =
        serde_json::from_value(value).unwrap_or_else(|err| panic!("{err}"));
    let mut restored = Editor::with_builtin_commands();
    restored.restore_session(back);
    for side in DockSide::ALL {
        assert!(!restored.docks().get(side).is_open());
    }
    assert_eq!(restored.docks().get(DockSide::Bottom).size(), 12);
    assert!(matches!(restored.focused_on(), Focus::View(_)));
}

#[test]
fn clicks_select_focus_and_open() {
    let (mut editor, _, b) = with_problems();
    keys(&mut editor, "space - esc");
    editor.set_dock_size(DockSide::Bottom, 10, 80);
    assert_eq!(editor.click_panel(DockSide::Bottom, 4, 1), Ok(true));
    assert!(panel_focused(&editor, PanelKind::Problems));
    assert_eq!(selected(&editor, PanelKind::Problems), 4);
    assert_eq!(editor.click_panel(DockSide::Bottom, 4, 2), Ok(true));
    assert_eq!(editor.focused_view().document(), b);
    assert!(matches!(editor.focused_on(), Focus::View(_)));
    let locations = editor
        .panel_of(PanelKind::Locations)
        .map_or_else(|| panic!("no panel"), glyph_editor::Panel::id);
    assert!(editor.click_panel_tab(locations));
    assert!(panel_focused(&editor, PanelKind::Locations));
}

#[test]
fn a_panel_is_found_by_its_id() {
    let (editor, _) = editor();
    for kind in PanelKind::ALL {
        let id = editor
            .panel_of(kind)
            .map_or_else(|| panic!("no panel"), glyph_editor::Panel::id);
        assert_eq!(editor.panel(id).map(glyph_editor::Panel::kind), Some(kind));
    }
}

#[test]
fn a_new_size_setting_resizes_only_its_side() {
    let (mut editor, _) = editor();
    assert!(editor.resize_dock(DockSide::Bottom, 20));
    editor.set_panel_settings(PanelSettings {
        left_size: 50,
        ..PanelSettings::default()
    });
    assert_eq!(editor.docks().get(DockSide::Left).size(), 50);
    assert_eq!(editor.docks().get(DockSide::Bottom).size(), 20);
}

#[test]
fn the_focus_leaves_a_panel_moved_out_of_sight_only() {
    let (mut editor, _) = editor();
    keys(&mut editor, "space d");
    editor.set_panel_settings(PanelSettings::default());
    assert!(panel_focused(&editor, PanelKind::Problems));
    editor.set_panel_settings(PanelSettings {
        problems: DockSide::Left,
        ..PanelSettings::default()
    });
    assert!(matches!(editor.focused_on(), Focus::View(_)));
}

#[test]
fn the_filter_takes_the_us_key_of_one_it_does_not_know() {
    let (mut editor, _, _) = with_problems();
    keys(&mut editor, "space d /");
    keys(&mut editor, "C-n");
    let at = selected(&editor, PanelKind::Problems);
    let ctrl = |c| Key::new(KeyCode::Char(c), Modifiers::CTRL);
    let press = |key, fallback| KeyPress {
        key,
        fallback: Some(fallback),
        text: None,
    };
    let now = Instant::now();
    assert_eq!(editor.key(&press(ctrl('т'), ctrl('n')), now), Ok(()));
    assert_eq!(selected(&editor, PanelKind::Problems), at + 1);
    assert_eq!(editor.key(&press(ctrl('p'), ctrl('p')), now), Ok(()));
    assert_eq!(selected(&editor, PanelKind::Problems), at);
}

#[test]
fn only_a_new_selection_in_the_filter_previews_its_place() {
    let (mut editor, _, _) = with_problems();
    keys(&mut editor, "space d j");
    assert_eq!(line(&editor), 3);
    go(&mut editor, 7);
    keys(&mut editor, "/ b");
    assert_eq!(selected(&editor, PanelKind::Problems), 1);
    assert_eq!(line(&editor), 7);
    keys(&mut editor, "backspace C-n");
    assert_eq!(selected(&editor, PanelKind::Problems), 2);
    assert_eq!(line(&editor), 1);
}

#[test]
fn opening_a_location_makes_it_the_current_one_and_a_problem_does_not() {
    let (mut editor, doc) = marked();
    keys(&mut editor, "space ' C-q space l j ret");
    assert_eq!(line(&editor), 5);
    keys(&mut editor, "] l");
    assert_eq!(editor.message(), Some("location 3 of 3"));
    set_diagnostics(
        &mut editor,
        doc,
        vec![diagnostic(5, 8, Severity::Error, "bad")],
    );
    keys(&mut editor, "space d j ret");
    assert_eq!(line(&editor), 1);
    keys(&mut editor, "[ l");
    assert_eq!(editor.message(), Some("location 2 of 3"));
}

#[test]
fn the_first_step_through_the_locations_counts_from_the_end_it_starts_at() {
    for (typed, place) in [
        ("] l", 1),
        ("2 ] l", 2),
        ("3 ] l", 3),
        ("[ l", 3),
        ("2 [ l", 2),
        ("3 [ l", 1),
    ] {
        let (mut editor, _) = marked();
        keys(&mut editor, "space ' C-q");
        keys(&mut editor, typed);
        let want = format!("location {place} of 3");
        assert_eq!(editor.message(), Some(&want[..]), "{typed}");
    }
}

#[test]
fn the_wheel_over_a_dock_says_whether_its_list_moved() {
    let (mut editor, _, _) = with_problems();
    editor.set_dock_size(DockSide::Bottom, 2, 80);
    assert!(editor.scroll_panel(DockSide::Bottom, 2));
    let scroll = |editor: &Editor| {
        editor
            .panel_of(PanelKind::Problems)
            .map(|panel| panel.list().scroll())
    };
    assert_eq!(scroll(&editor), Some(2));
    assert!(editor.scroll_panel(DockSide::Bottom, 9));
    assert!(!editor.scroll_panel(DockSide::Bottom, 1));
    assert!(!editor.scroll_panel(DockSide::Left, 1));
}

#[test]
fn a_dock_tells_what_the_last_frame_drew() {
    let (mut editor, _) = editor();
    assert_eq!(editor.docks().get(DockSide::Bottom).drawn(), None);
    editor.set_dock_size(DockSide::Bottom, 7, 80);
    assert_eq!(editor.docks().get(DockSide::Bottom).drawn(), Some((7, 80)));
    let height = editor
        .panel_of(PanelKind::Problems)
        .map(|panel| panel.list().height());
    assert_eq!(height, Some(7));
}

#[test]
fn a_page_moves_the_selection_by_the_rows_shown() {
    let (mut editor, _, _) = with_problems();
    editor.set_dock_size(DockSide::Bottom, 3, 80);
    keys(&mut editor, "space d pagedown");
    assert_eq!(selected(&editor, PanelKind::Problems), 3);
    keys(&mut editor, "down pageup");
    assert_eq!(selected(&editor, PanelKind::Problems), 1);
}

#[test]
fn places_of_two_files_in_turns_make_two_groups() {
    let (mut editor, a) = editor();
    let b = open(&mut editor, "/t/b.txt", "bee\none\n");
    for (doc, at, name) in [(a, 1, "a"), (b, 0, "b"), (a, 3, "c")] {
        editor.show_document(doc).ok();
        go(&mut editor, at);
        keys(&mut editor, &format!("M {name}"));
    }
    keys(&mut editor, "space ' C-q");
    assert_eq!(
        rows(&editor, PanelKind::Locations),
        [
            "a.txt | 2",
            "  one | 2:1",
            "  three | 4:1",
            "b.txt | 1",
            "  bee | 1:1",
        ]
    );
}

#[test]
fn locations_are_grouped_by_open_and_closed_file() {
    let (mut editor, a) = editor();
    let b = open(&mut editor, "/t/src/b.txt", "bee\none\n");
    go(&mut editor, 1);
    keys(&mut editor, "M b");
    editor.show_document(a).ok();
    go(&mut editor, 2);
    keys(&mut editor, "M a");
    editor.close_document(b).ok();
    keys(&mut editor, "space ' C-q");
    let shown = rows(&editor, PanelKind::Locations);
    assert_eq!(shown.len(), 4, "{shown:?}");
    assert!(shown.contains(&"a.txt | 1".to_owned()), "{shown:?}");
    assert!(shown.contains(&"b.txt | 1".to_owned()), "{shown:?}");
}

#[test]
fn a_restored_dock_shows_the_panel_that_was_in_front() {
    let (mut editor, _) = editor();
    keys(&mut editor, "space l");
    let mut workspace = editor.session().unwrap_or_else(|| panic!("no session"));
    workspace.windows[0].focus_panel = None;
    let mut restored = Editor::with_builtin_commands();
    restored.restore_session(workspace);
    let locations = restored
        .panel_of(PanelKind::Locations)
        .map(glyph_editor::Panel::id);
    assert!(locations.is_some());
    assert_eq!(restored.docks().get(DockSide::Bottom).active(), locations);
}

#[test]
fn locations_open_from_the_command_line() {
    let (mut editor, _) = editor();
    assert_eq!(editor.run_typed("locations", Instant::now()), Ok(()));
    assert!(panel_focused(&editor, PanelKind::Locations));
}

/// `/t/a.txt` shown and `/t/b.txt` and `/t/c.txt` closed with a mark in
/// each.
fn located() -> (Editor, DocumentId) {
    let (mut editor, a) = editor();
    for (path, name) in [("/t/b.txt", "b"), ("/t/c.txt", "c")] {
        let doc = open(&mut editor, path, "one\ntwo\n");
        keys(&mut editor, &format!("M {name}"));
        editor.show_document(a).ok();
        editor.close_document(doc).ok();
    }
    (editor, a)
}

/// Previews the location in `/t/b.txt` from the panel and opens the file.
fn preview_b(editor: &mut Editor) -> DocumentId {
    keys(editor, "space ' C-q space l k j");
    let b = open(editor, "/t/b.txt", "one\ntwo\n");
    assert_eq!(editor.preview_document(), Some(b));
    b
}

#[test]
fn a_preview_document_shown_elsewhere_too_stays_open() {
    let (mut editor, _) = located();
    let b = preview_b(&mut editor);
    editor.new_window();
    keys(&mut editor, "j j");
    let c = open(&mut editor, "/t/c.txt", "one\ntwo\n");
    assert_eq!(editor.preview_document(), Some(c));
    assert!(editor.document(b).is_ok());
}

#[test]
fn a_preview_document_stays_one_until_it_is_shown_again() {
    let (mut editor, a) = located();
    let b = preview_b(&mut editor);
    assert_eq!(editor.show_document(a), Ok(()));
    assert_eq!(editor.preview_document(), Some(b));
    assert_eq!(editor.show_document(b), Ok(()));
    assert_eq!(editor.preview_document(), None);
}

#[test]
fn closing_a_window_closes_its_preview_document_unless_shown_elsewhere() {
    for elsewhere in [false, true] {
        let (mut editor, _) = located();
        let window = editor.new_window();
        assert_eq!(editor.activate(window), Ok(()));
        let b = preview_b(&mut editor);
        if elsewhere {
            editor.new_window();
        }
        assert_eq!(editor.close_window(window), Ok(()));
        assert_eq!(editor.document(b).is_ok(), elsewhere);
    }
}

#[test]
fn closing_a_document_without_a_location_keeps_the_current_one() {
    let step = |editor: &mut Editor| {
        keys(editor, "] l");
        editor.message().map(str::to_owned)
    };
    let (mut editor, _) = marked();
    keys(&mut editor, "space ' C-q");
    assert_eq!(step(&mut editor).as_deref(), Some("location 1 of 3"));
    let other = editor.open_document(Rope::from_str("x\n"), Some(PathBuf::from("/t/x.txt")));
    assert_eq!(editor.close_document(other), Ok(()));
    assert_eq!(step(&mut editor).as_deref(), Some("location 2 of 3"));

    let (mut editor, a) = editor_with_open_location();
    assert_eq!(step(&mut editor).as_deref(), Some("location 1 of 2"));
    let b = editor.document_at(Path::new("/t/b.txt"));
    let b = b.unwrap_or_else(|| panic!("b.txt is not open"));
    assert_eq!(editor.focused_view().document(), a);
    assert_eq!(editor.close_document(b), Ok(()));
    assert_eq!(step(&mut editor).as_deref(), Some("location 1 of 2"));
}

/// A location in the document shown, then one in another open document.
fn editor_with_open_location() -> (Editor, DocumentId) {
    let (mut editor, a) = editor();
    keys(&mut editor, "M a");
    open(&mut editor, "/t/b.txt", "one\n");
    keys(&mut editor, "M b");
    editor.show_document(a).ok();
    keys(&mut editor, "space ' C-q");
    (editor, a)
}
