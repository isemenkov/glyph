//! The pointer: what each place of the window does when pressed, dragged
//! or scrolled over.

use std::fmt::Write as _;

use glyph_editor::{DockSide, PromptKind};
use glyph_ui::{Bar, HBar, Hit};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::ModifiersState;

use super::super::window::Event;
use super::harness::{Bench, Setup};
use crate::mouse::Shape;

fn long() -> Setup {
    let lines = (0..300).fold(String::new(), |mut text, n| {
        writeln!(text, "line {n} {}", "wide ".repeat(40)).ok();
        text
    });
    Setup::new().write("long.txt", &lines).file("long.txt")
}

fn notch(y: f32) -> Event {
    Event::Wheel(MouseScrollDelta::LineDelta(0.0, y))
}

fn at_char(bench: &Bench, wanted: usize) -> (f32, f32) {
    let (x, y) = bench.find(|hit| matches!(hit, Hit::Text { pos, .. } if pos == wanted));
    (x + 1.0, y + 3.0)
}

fn selected(bench: &Bench) -> String {
    let view = bench.app.editor.focused_view();
    let range = view.selection().primary();
    let doc = bench.doc().text();
    doc.slice(range.from()..range.to()).to_string()
}

fn top(bench: &Bench) -> usize {
    bench.app.editor.focused_view().top()
}

fn left(bench: &Bench) -> f32 {
    bench.app.editor.focused_view().left()
}

#[test]
fn a_click_moves_the_cursor_two_take_the_word_three_the_line() {
    let mut bench = Bench::with_file();
    let at = at_char(&bench, 5);
    bench.click(at);
    assert_eq!(selected(&bench), "w");
    bench.click(at);
    assert_eq!(selected(&bench), "two");
    bench.click(at);
    assert_eq!(selected(&bench), "two\n");
}

#[test]
fn a_drag_selects_and_shift_extends() {
    let mut bench = Bench::with_file();
    let (from, to) = (at_char(&bench, 0), at_char(&bench, 5));
    bench.press(from);
    bench.point(to);
    bench.release();
    assert!(
        selected(&bench).starts_with("one\nt"),
        "{}",
        selected(&bench)
    );
    bench.point(at_char(&bench, 2));
    assert!(
        selected(&bench).starts_with("one\nt"),
        "{}",
        selected(&bench)
    );
    bench.click(at_char(&bench, 0));
    bench.hold(ModifiersState::SHIFT);
    bench.click(at_char(&bench, 9));
    assert!(selected(&bench).starts_with("one\ntwo\n"));
}

#[test]
fn the_gutter_selects_lines() {
    let mut bench = Bench::with_file();
    let at = bench.find(|hit| matches!(hit, Hit::Gutter { line: 1, .. }));
    bench.click(at);
    assert_eq!(selected(&bench), "two\n");
}

#[test]
fn the_pointer_does_nothing_with_the_mouse_off() {
    let mut bench = long().config("mouse = false\n").opened("long.txt");
    let at = at_char(&bench, 5);
    bench.click(at);
    bench.event(notch(-1.0));
    assert_eq!((selected(&bench).as_str(), top(&bench)), ("l", 0));
}

#[test]
fn a_press_before_the_pointer_moved_does_nothing() {
    let mut bench = Bench::with_file();
    bench.event(Event::Button(MouseButton::Left, ElementState::Pressed));
    assert!(bench.app.pointer.held.is_none());
}

#[test]
fn the_shape_tells_what_is_under_the_pointer() {
    let mut bench = Bench::with_file();
    bench.point(at_char(&bench, 5));
    assert_eq!(bench.window(1).shape, Shape::Text);
    let status = bench.find(|hit| matches!(hit, Hit::Status { .. }));
    bench.point(status);
    assert_eq!(bench.window(1).shape, Shape::Arrow);
    bench.keys("C-w v");
    let edge = bench.find(|hit| matches!(hit, Hit::ViewEdge { .. }));
    bench.point(edge);
    assert_eq!(bench.window(1).shape, Shape::ColumnResize);
    bench.keys("C-w o");
    bench.keys("C-w s");
    let edge = bench.find(|hit| matches!(hit, Hit::ViewEdge { .. }));
    bench.point(edge);
    assert_eq!(bench.window(1).shape, Shape::RowResize);
}

#[test]
fn leaving_the_window_forgets_the_pointer_unless_it_drags() {
    let mut bench = Bench::with_file();
    bench.press(at_char(&bench, 5));
    bench.event(Event::PointerLeft);
    assert!(bench.app.pointer.at.is_some());
    bench.release();
    bench.event(Event::PointerLeft);
    assert!(bench.app.pointer.at.is_none());
}

#[test]
fn the_wheel_scrolls_the_text_and_with_shift_sideways() {
    let mut bench = long().config("soft-wrap = false\n").opened("long.txt");
    bench.point(at_char(&bench, 5));
    bench.event(notch(-1.0));
    assert_eq!(top(&bench), 3);
    bench.event(notch(1.0));
    assert_eq!(top(&bench), 0);
    bench.event(Event::Wheel(MouseScrollDelta::PixelDelta(
        PhysicalPosition::new(0.0, -100.0),
    )));
    assert!(top(&bench) > 0);
    bench.hold(ModifiersState::SHIFT);
    let before = top(&bench);
    bench.event(notch(-1.0));
    assert!(left(&bench) > 0.0);
    assert_eq!(top(&bench), before);
}

#[test]
fn the_wheel_away_from_any_view_does_nothing() {
    let mut bench = long().opened("long.txt");
    let at = bench.find(|hit| hit == Hit::Minibuffer);
    bench.point(at);
    bench.event(notch(-1.0));
    assert_eq!(top(&bench), 0);
}

#[test]
fn a_drag_held_below_the_text_scrolls_on() {
    let mut bench = long().opened("long.txt");
    bench.press(at_char(&bench, 5));
    bench.point((300.0, 599.0));
    bench.until("the text scrolls", |bench| top(bench) > 3);
    bench.point((300.0, 0.0));
    bench.until("the text scrolls back", |bench| top(bench) == 0);
    bench.release();
    assert!(bench.app.pointer.autoscroll.is_none());
}

#[test]
fn a_drag_held_beside_the_text_scrolls_sideways() {
    let mut bench = long().config("soft-wrap = false\n").opened("long.txt");
    bench.press(at_char(&bench, 5));
    bench.point((799.0, 200.0));
    bench.until("the text scrolls", |bench| left(bench) > 20.0);
    bench.point((300.0, 200.0));
    assert!(bench.app.pointer.autoscroll.is_none());
}

#[test]
fn the_scrollbar_is_dragged_and_its_track_jumped_to() {
    let mut bench = long().config("soft-wrap = false\n").opened("long.txt");
    let (x, y) = bench.find(|hit| {
        matches!(
            hit,
            Hit::Scrollbar {
                part: Bar::Thumb { .. },
                ..
            }
        )
    });
    bench.press((x, y));
    bench.point((x, y + 100.0));
    bench.release();
    let dragged = top(&bench);
    assert!(dragged > 0);
    bench.click((x, 400.0));
    assert!(top(&bench) > dragged);
}

#[test]
fn the_sideways_scrollbar_is_dragged_and_its_track_jumped_to() {
    let mut bench = long().config("soft-wrap = false\n").opened("long.txt");
    let (x, y) = bench.find(|hit| {
        matches!(
            hit,
            Hit::HScrollbar {
                part: HBar::Thumb { .. },
                ..
            }
        )
    });
    bench.press((x, y));
    bench.point((x + 60.0, y));
    bench.release();
    let dragged = left(&bench);
    assert!(dragged > 0.0);
    bench.click((700.0, y));
    assert!(left(&bench) > dragged);
}

#[test]
fn the_line_between_two_views_is_dragged() {
    let mut bench = Bench::with_file();
    bench.keys("C-w v");
    let width = bench.app.editor.focused_view().width();
    let (x, y) = bench.find(|hit| matches!(hit, Hit::ViewEdge { .. }));
    bench.press((x, y));
    bench.point((x - 100.0, y));
    bench.release();
    assert!(bench.app.editor.focused_view().width() > width);
}

#[test]
fn tabs_are_clicked_and_closed_by_the_middle_button() {
    let mut bench = Setup::new()
        .write("b.txt", "b\n")
        .file("a.txt")
        .opened("a.txt");
    let (first, second) = (bench.path("a.txt"), bench.path("b.txt"));
    bench.command(&format!("open {}", second.display()));
    bench.until("the second file", |bench| {
        bench.doc().path() == Some(&second)
    });
    let doc = bench.app.editor.document_at(&first);
    let tab = bench.find(|hit| matches!(hit, Hit::Tab { document } if Some(document) == doc));
    bench.click(tab);
    assert_eq!(bench.doc().path(), Some(first.as_path()));
    bench.event(Event::Button(MouseButton::Middle, ElementState::Pressed));
    assert!(bench.app.editor.document_at(&first).is_none());
    bench.point((400.0, 300.0));
    bench.event(Event::Button(MouseButton::Middle, ElementState::Pressed));
    bench.event(Event::Button(MouseButton::Right, ElementState::Pressed));
    assert_eq!(bench.doc().path(), Some(second.as_path()));
}

#[test]
fn a_picker_row_is_clicked_and_a_click_beside_it_closes_it() {
    let mut bench = Setup::new()
        .write("b.txt", "b\n")
        .file("a.txt")
        .opened("a.txt");
    let wanted = bench.path("b.txt");
    bench.keys("space f");
    bench.text("b.t");
    bench.until("the file is listed", |bench| {
        bench
            .app
            .editor
            .picker()
            .is_some_and(|picker| picker.matched() == 1)
    });
    bench.event(Event::Redraw);
    let row = bench.find(|hit| hit == Hit::Picker { row: Some(0) });
    bench.click(row);
    bench.click(row);
    bench.until("the file opens", |bench| {
        bench.doc().path() == Some(&wanted)
    });
    assert!(bench.app.editor.picker().is_none());

    bench.keys("space b");
    let inside = bench.find(|hit| matches!(hit, Hit::Picker { row: None }));
    bench.click(inside);
    assert!(bench.app.editor.picker().is_some());
    bench.click((1.0, 300.0));
    assert!(bench.app.editor.picker().is_none());
}

#[test]
fn the_wheel_scrolls_a_picker_and_its_preview() {
    let mut setup = long();
    for n in 0..80 {
        setup = setup.write(&format!("files/{n}.txt"), "x\n");
    }
    let mut bench = setup.opened("long.txt");
    bench.keys("space f");
    bench.until("the files are listed", |bench| {
        bench
            .app
            .editor
            .picker()
            .is_some_and(|picker| picker.matched() > 80)
    });
    let list = bench.find(|hit| matches!(hit, Hit::Picker { row: Some(2) }));
    bench.point(list);
    let first = bench.app.editor.picker().map(glyph_editor::Picker::scroll);
    bench.event(notch(-2.0));
    let then = bench.app.editor.picker().map(glyph_editor::Picker::scroll);
    assert!(then > first, "{first:?} {then:?}");
    bench.text("long");
    bench.until("the preview", |bench| {
        bench
            .preview_text()
            .is_some_and(|text| text.starts_with("line 0 "))
    });
    bench.event(Event::Redraw);
    let pane = bench.find(|hit| hit == Hit::PickerPreview);
    bench.click(pane);
    assert!(bench.app.editor.picker().is_some());
    let scene = bench.window(1).scene.clone();
    bench.event(notch(-2.0));
    assert_ne!(bench.window(1).scene, scene);
}

#[test]
fn the_explorer_is_clicked_and_closed_by_a_click_beside_it() {
    let mut bench = Setup::new()
        .write("b.txt", "b\n")
        .file("a.txt")
        .opened("a.txt");
    bench.keys("space e");
    bench.until("the directory is listed", |bench| {
        bench
            .app
            .editor
            .explorer()
            .is_some_and(|explorer| explorer.len() == 2)
    });
    bench.event(Event::Redraw);
    let row = bench.find(|hit| matches!(hit, Hit::Explorer { row: Some(1) }));
    bench.click(row);
    assert_eq!(
        bench
            .app
            .editor
            .explorer()
            .and_then(|explorer| explorer.selected_path())
            .map(|(path, _)| path.to_path_buf()),
        Some(bench.path("b.txt"))
    );
    let inside = bench.find(|hit| matches!(hit, Hit::Explorer { row: None }));
    bench.click(inside);
    bench.event(notch(-1.0));
    assert!(bench.app.editor.explorer().is_some());
    bench.click((1.0, 300.0));
    assert!(bench.app.editor.explorer().is_none());
}

#[test]
fn a_dock_is_clicked_scrolled_and_resized() {
    let mut bench = Bench::with_file();
    bench.keys("space d");
    let (x, y) = bench.find(|hit| {
        matches!(
            hit,
            Hit::DockEdge {
                side: DockSide::Bottom
            }
        )
    });
    bench.point((x, y));
    assert_eq!(bench.window(1).shape, Shape::RowResize);
    let rows = bench.app.editor.focused_view().height();
    bench.press((x, y));
    bench.point((x, y - 100.0));
    bench.release();
    assert!(bench.app.editor.focused_view().height() < rows);
    let tab = bench.find(|hit| matches!(hit, Hit::PanelTab { .. }));
    bench.click(tab);
    bench.event(notch(-1.0));
    bench.click(at_char(&bench, 5));
    assert_eq!(selected(&bench), "w");
}

#[test]
fn a_dashboard_row_is_hovered_and_clicked() {
    let mut bench = Setup::new().start();
    bench.until("a frame", |bench| bench.window(1).frames > 0);
    let row = bench.find(|hit| matches!(hit, Hit::Dashboard { row: Some(1) }));
    bench.point(row);
    assert_eq!(
        bench
            .app
            .editor
            .dashboard()
            .map(glyph_editor::Dashboard::selected),
        Some(1)
    );
    let first = bench.find(|hit| matches!(hit, Hit::Dashboard { row: Some(0) }));
    bench.hold(ModifiersState::CONTROL);
    bench.click(first);
    assert!(bench.app.editor.picker().is_some());
}

#[test]
fn the_status_line_and_the_breadcrumbs_are_clicked() {
    let mut bench = Bench::with_file();
    bench.keys("C-w v");
    let other = bench.app.editor.focused();
    let status = bench.find(|hit| matches!(hit, Hit::Status { view } if view != other));
    bench.click(status);
    assert_ne!(bench.app.editor.focused(), other);
    let crumb = bench.find(|hit| matches!(hit, Hit::Breadcrumb { .. }));
    bench.click(crumb);
    bench.event(notch(-1.0));
    assert!(bench.app.editor.picker().is_some() || bench.app.editor.explorer().is_some());
}

#[test]
fn the_status_box_lets_the_wheel_through_and_opens_the_usage_page() {
    let init = r#"{"type":"system","subtype":"init","cwd":"/w","session_id":"s","model":"m","permissionMode":"default","claude_code_version":"2.1.358"}"#;
    let lines = r"line\n\n".repeat(80);
    let text = format!(
        r#"{{"type":"assistant","message":{{"id":"m","model":"m","role":"assistant","content":[{{"type":"text","text":"{lines}"}}]}},"parent_tool_use_id":null}}"#
    );
    let done = r#"{"type":"result","subtype":"success","is_error":false,"result":""}"#;
    let mut bench = Setup::new()
        .program(
            "claude",
            &format!("read -r line\nread -r line\ncat <<'EOF'\n{init}\n{text}\n{done}\nEOF\ncat > /dev/null\n"),
        )
        .file("a.txt")
        .opened("a.txt");
    bench.keys("space i n");
    bench.until("the trust question", |bench| {
        bench.prompts(|kind| *kind == PromptKind::AgentTrust)
    });
    bench.keys("y i");
    bench.text("hi");
    bench.keys("ret");
    let name = |bench: &Bench, wanted: &str| {
        let mut docs = bench.app.editor.documents();
        docs.find(|(_, doc)| doc.name().starts_with(wanted))
            .map(|(id, _)| id)
    };
    bench.until("the answer", |bench| {
        let mut docs = bench.app.editor.documents();
        docs.any(|(_, doc)| doc.text().len_lines() > 100)
    });
    bench.keys("esc");
    let at = bench.find(|hit| matches!(hit, Hit::AgentStatus { .. }));
    let Hit::AgentStatus { view } = bench.app.compositor.hit(
        &bench.app.editor,
        bench.app.text.as_ref().unwrap_or_else(|| panic!("no text")),
        at,
    ) else {
        panic!("no box");
    };
    let top = |bench: &Bench| {
        bench
            .app
            .editor
            .view(view)
            .map_or(0, glyph_editor::View::top)
    };
    bench.point(at);
    let before = top(&bench);
    bench.event(notch(3.0));
    assert!(top(&bench) < before, "{before}");
    bench.click(at);
    let page = name(&bench, "Claude usage");
    assert!(page.is_some());
    let shown = bench
        .app
        .editor
        .view(view)
        .map(glyph_editor::View::document);
    assert_eq!(shown.ok(), page);
}

#[test]
fn the_box_with_the_tasks_lets_the_wheel_through_and_goes_to_a_task() {
    let init = r#"{"type":"system","subtype":"init","cwd":"/w","session_id":"s","model":"m","permissionMode":"default","claude_code_version":"2.1.358"}"#;
    let serve = r#"{"type":"assistant","message":{"id":"c","model":"m","role":"assistant","content":[{"type":"tool_use","id":"a","name":"Bash","input":{"command":"serve","description":"Serve it","run_in_background":true}}]},"parent_tool_use_id":null}"#;
    let listed = r#"{"type":"system","subtype":"background_tasks_changed","tasks":[{"task_id":"t","description":"serve"}]}"#;
    let started = r#"{"type":"system","subtype":"task_started","task_id":"t","tool_use_id":"a","description":"serve","is_backgrounded":true}"#;
    let lines = r"line\n\n".repeat(80);
    let text = format!(
        r#"{{"type":"assistant","message":{{"id":"m","model":"m","role":"assistant","content":[{{"type":"text","text":"{lines}"}}]}},"parent_tool_use_id":null}}"#
    );
    let done = r#"{"type":"result","subtype":"success","is_error":false,"result":""}"#;
    let mut bench = Setup::new()
        .program(
            "claude",
            &format!("read -r line\nread -r line\ncat <<'EOF'\n{init}\n{serve}\n{listed}\n{started}\n{text}\n{done}\nEOF\ncat > /dev/null\n"),
        )
        .file("a.txt")
        .opened("a.txt");
    bench.keys("space i n");
    bench.until("the trust question", |bench| {
        bench.prompts(|kind| *kind == PromptKind::AgentTrust)
    });
    bench.keys("y i");
    bench.text("hi");
    bench.keys("ret");
    bench.until("the answer", |bench| {
        let mut docs = bench.app.editor.documents();
        docs.any(|(_, doc)| doc.text().len_lines() > 100)
    });
    bench.keys("esc");
    let at = bench.find(|hit| matches!(hit, Hit::AgentTasks { task: Some(_), .. }));
    let Hit::AgentTasks { view, .. } = bench.app.compositor.hit(
        &bench.app.editor,
        bench.app.text.as_ref().unwrap_or_else(|| panic!("no text")),
        at,
    ) else {
        panic!("no box");
    };
    let top = |bench: &Bench| {
        let view = bench.app.editor.view(view);
        view.map_or(0, glyph_editor::View::top)
    };
    bench.point(at);
    let before = top(&bench);
    bench.event(notch(3.0));
    assert!(top(&bench) < before, "{before}");
    bench.click(at);
    assert_eq!(bench.app.editor.focused(), view);
    let doc = bench.app.editor.focused_document();
    let head = bench.app.editor.focused_view().selection().primary().from();
    let line = doc.text().line(doc.text().char_to_line(head)).to_string();
    assert!(line.starts_with("- Serve it"), "{line}");
}
