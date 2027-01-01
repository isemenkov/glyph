//! Keys, the input method and modifiers.

use glyph_editor::{Mode, PromptKind};
use winit::dpi::PhysicalSize;
use winit::event::{Ime, WindowEvent};
use winit::keyboard::ModifiersState;

use super::super::window::{Event, Handler, ScreenId, Windows};
use super::harness::Bench;

#[test]
fn the_input_method_is_on_where_text_is_typed() {
    let mut bench = Bench::with_file();
    assert!(!bench.window(1).ime);
    bench.keys("i");
    assert!(bench.window(1).ime);
    assert!(bench.window(1).ime_area.is_some());
    bench.keys("esc");
    assert!(!bench.window(1).ime);
    bench.keys(":");
    assert!(bench.window(1).ime);
    bench.keys("esc");
    bench.keys("space b");
    assert!(bench.window(1).ime);
    bench.keys("esc");
    assert!(!bench.window(1).ime);
    bench.keys("space e");
    assert!(!bench.window(1).ime);
    bench.keys("/");
    assert!(bench.window(1).ime);
}

#[test]
fn the_input_method_is_off_for_a_one_key_answer() {
    let mut bench = Bench::with_file();
    bench.keys("i");
    bench.text("x");
    bench.keys("esc");
    bench.event(Event::Close);
    assert!(bench.prompts(|kind| matches!(kind, PromptKind::Quit { .. })));
    assert!(!bench.window(1).ime);
    bench.keys("esc");
    assert!(!bench.desktop.exited);
}

#[test]
fn the_area_follows_the_cursor() {
    let mut bench = Bench::with_file();
    bench.keys("i");
    let before = bench.window(1).ime_area;
    bench.text("wide");
    let after = bench.window(1).ime_area;
    assert!(after.map(|area| area.x) > before.map(|area| area.x));
}

#[test]
fn a_command_that_fails_says_why() {
    let mut bench = Bench::with_file();
    bench.command("nonsense");
    assert!(bench.message().contains("nonsense"), "{}", bench.message());
}

#[test]
fn a_key_without_a_name_changes_nothing() {
    let mut bench = Bench::with_file();
    bench.event(Event::Key(None));
    assert_eq!(bench.app.editor.mode(), Mode::Normal);
    assert_eq!(bench.doc_text(), "one\ntwo\nthree\n");
}

#[test]
fn a_key_is_timed_to_its_frame() {
    let mut bench = Bench::with_file();
    bench.keys("j");
    assert!(bench.app.key_at.is_none());
    bench.command("profile");
    assert!(
        bench.message().contains("key to present p50"),
        "{}",
        bench.message()
    );
}

#[test]
fn winit_events_become_those_of_the_app() {
    let mut bench = Bench::with_file();
    bench.hold(ModifiersState::CONTROL);
    let handler = Handler {
        app: bench.app,
        windows: Windows::new(None),
    };
    assert_eq!(
        handler.app.modifiers_in(ScreenId(1)),
        ModifiersState::CONTROL
    );
    let event = |event| format!("{:?}", handler.event(ScreenId(1), event));
    for (from, to) in [
        (WindowEvent::CloseRequested, "Close"),
        (WindowEvent::RedrawRequested, "Redraw"),
        (
            WindowEvent::Resized(PhysicalSize::new(3, 4)),
            "Resized((3, 4))",
        ),
        (
            WindowEvent::ModifiersChanged(ModifiersState::SHIFT.into()),
            "Modifiers(ModifiersState(SHIFT))",
        ),
        (WindowEvent::Ime(Ime::Commit("é".to_owned())), "Text(\"é\")"),
        (WindowEvent::Ime(Ime::Enabled), "Other"),
        (WindowEvent::Occluded(true), "Occluded(true)"),
        (WindowEvent::Focused(false), "Focused(false)"),
        (WindowEvent::Destroyed, "Other"),
    ] {
        assert_eq!(event(from), to);
    }
}
