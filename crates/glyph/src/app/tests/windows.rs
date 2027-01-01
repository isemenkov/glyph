//! Opening and closing windows, quitting and frames.

use std::fs;
use std::time::Instant;

use glyph_editor::PromptKind;
use glyph_render::Drawn;

use super::super::SPIN_STEP;
use super::super::window::{Desktop as _, Event};
use super::harness::{Bench, Setup, write};
use crate::instance::Joined;
use crate::outcome::{Outcome, SessionOutcome};

fn two_windows() -> Bench {
    let mut bench = Bench::with_file();
    bench.command("new-window");
    let asked = bench.window(1).asked.clone();
    bench.event(Event::Token(asked[0], "second".to_owned()));
    assert_eq!(bench.open_windows(), 2);
    bench
}

fn join(bench: &Bench, files: &[&str], token: Option<&str>) {
    let joined = Joined {
        files: files.iter().map(|name| bench.path(name)).collect(),
        token: token.map(str::to_owned),
        session: None,
    };
    bench
        .app
        .workers
        .spawner()
        .deliver(Outcome::Session(SessionOutcome::Joined(joined)));
}

#[test]
fn a_file_is_opened_typed_in_drawn_and_left() {
    let mut bench = Bench::with_file();
    assert_eq!(bench.doc_text(), "one\ntwo\nthree\n");
    bench.keys("i");
    bench.text("zero ");
    bench.keys("esc");
    assert_eq!(bench.doc_text(), "zero one\ntwo\nthree\n");
    assert_ne!(bench.window(1).scene.layers.len(), 0);
    bench.command("write-quit");
    bench.until("the exit", |bench| bench.desktop.exited);
    assert_eq!(bench.read("a.txt"), "zero one\ntwo\nthree\n");
    assert_eq!(bench.open_windows(), 0);
    let (ended, _) = bench.finish();
    assert_eq!(ended, Ok(()));
}

#[test]
fn the_first_window_takes_the_title_and_the_token_of_its_start() {
    let bench = Setup::new().file("a.txt").activation("start").start();
    assert_eq!(bench.window(1).title, "project — Glyph");
    assert_eq!(bench.window(1).token.as_deref(), Some("start"));
    assert_eq!(bench.open_windows(), 1);
}

#[test]
fn resuming_again_opens_no_second_window() {
    let mut bench = Bench::with_file();
    bench.app.resumed(&mut bench.desktop);
    assert_eq!(bench.open_windows(), 1);
}

#[test]
fn a_first_window_that_cannot_open_ends_the_start() {
    let mut setup = Setup::new().file("a.txt");
    setup.desktop.refuse = Some("no display");
    let bench = setup.start();
    assert!(bench.desktop.exited);
    let (ended, _) = bench.finish();
    assert_eq!(ended, Err("no display".to_owned()));
}

#[test]
fn a_second_window_opens_with_the_token_asked_for_it() {
    let bench = two_windows();
    assert_eq!(bench.window(2).token.as_deref(), Some("second"));
    assert_eq!(bench.window(2).title, "project — Glyph");
}

#[test]
fn a_token_nobody_waits_for_is_ignored() {
    let mut bench = two_windows();
    let asked = bench.window(1).asked[0];
    bench.event(Event::Token(asked, "again".to_owned()));
    assert_eq!(bench.open_windows(), 2);
}

#[test]
fn a_second_window_opens_without_a_token_that_does_not_come() {
    let mut bench = Bench::with_file();
    bench.command("new-window");
    assert_eq!(bench.open_windows(), 1);
    bench.until("the second window", |bench| bench.open_windows() == 2);
    assert_eq!(bench.window(2).token, None);
}

#[test]
fn a_second_window_opens_at_once_without_token_support() {
    let mut setup = Setup::new().file("a.txt");
    setup.desktop.no_tokens = Some("not supported");
    let mut bench = setup.opened("a.txt");
    bench.command("new-window");
    assert_eq!(bench.open_windows(), 2);
    assert_eq!(bench.window(2).token, None);
}

#[test]
fn a_second_window_that_cannot_open_leaves_the_first() {
    let mut bench = Bench::with_file();
    bench.command("new-window");
    bench.desktop.refuse = Some("no memory");
    let asked = bench.window(1).asked[0];
    bench.event(Event::Token(asked, "x".to_owned()));
    assert_eq!(bench.app.editor.windows().len(), 1);
    assert_eq!(bench.message(), "no memory");
    assert_eq!(bench.open_windows(), 1);
    assert!(!bench.desktop.exited);
    bench.keys("x");
    assert_eq!(bench.app.shown, bench.app.editor.active_window());
}

#[test]
fn a_window_closed_while_it_waits_for_its_token_never_opens() {
    let mut bench = Bench::with_file();
    bench.command("new-window");
    let asked = bench.window(1).asked[0];
    let waiting = bench
        .app
        .editor
        .windows()
        .into_iter()
        .find(|&id| id != bench.app.shown)
        .unwrap_or_else(|| panic!("one window"));
    bench.app.editor.close_window(waiting).ok();
    bench.event(Event::Token(asked, "late".to_owned()));
    assert_eq!(bench.desktop.windows.len(), 1);
}

#[test]
fn closing_one_of_two_windows_leaves_the_other_and_the_last_one_quits() {
    let mut bench = two_windows();
    bench.event_in(2, Event::Focused(true));
    bench.event_in(2, Event::Close);
    assert!(bench.window(2).closed);
    assert!(!bench.window(1).closed);
    assert!(!bench.desktop.exited);
    bench.event_in(1, Event::Close);
    assert!(bench.desktop.exited);
}

#[test]
fn an_event_of_a_closed_window_is_dropped() {
    let mut bench = two_windows();
    bench.event_in(2, Event::Close);
    bench.event_in(2, Event::Close);
    assert!(!bench.desktop.exited);
}

#[test]
fn both_windows_show_what_is_typed_in_one() {
    let mut bench = two_windows();
    let frames = bench.window(2).frames;
    bench.event_in(1, Event::Focused(true));
    bench.keys("i");
    bench.text("x");
    assert!(bench.window(2).frames > frames);
}

#[test]
fn work_in_a_window_behind_leaves_the_focus_where_it_was() {
    let mut bench = two_windows();
    bench.event_in(2, Event::Focused(true));
    let focused = bench.app.shown;
    bench.event_in(1, Event::Resized((400, 300)));
    bench.event_in(1, Event::PointerLeft);
    assert_eq!(bench.window(1).size, (400, 300));
    assert_eq!(bench.app.shown, focused);
    assert_eq!(bench.app.editor.active_window(), focused);
}

#[test]
fn another_start_opens_a_window_with_its_files_as_tabs() {
    let mut bench = Setup::new()
        .write("b.txt", "b\n")
        .write("c.txt", "c\n")
        .file("a.txt")
        .opened("a.txt");
    join(&bench, &["b.txt", "c.txt"], Some("joined"));
    bench.until("both files", |bench| {
        ["b.txt", "c.txt"]
            .iter()
            .all(|name| bench.app.editor.document_at(&bench.path(name)).is_some())
    });
    assert_eq!(bench.window(2).token.as_deref(), Some("joined"));
    assert_eq!(bench.window(1).asked.len(), 0);
    bench.event_in(2, Event::Focused(true));
    assert_eq!(bench.doc_text(), "b\n");
}

#[test]
fn another_start_without_a_token_opens_a_window_without_one() {
    let mut bench = Bench::with_file();
    join(&bench, &[], None);
    bench.until("the window", |bench| bench.open_windows() == 2);
    assert_eq!(bench.window(2).token, None);
    assert_eq!(bench.window(1).asked.len(), 0);
}

#[test]
fn a_quit_waits_for_the_save_running() {
    let mut bench = Bench::with_file();
    bench.keys("i");
    bench.text("x");
    bench.keys("esc");
    bench.command("write");
    bench.command("quit-all!");
    assert!(!bench.desktop.exited);
    bench.until("the exit", |bench| bench.desktop.exited);
    assert_eq!(bench.read("a.txt"), "xone\ntwo\nthree\n");
}

#[test]
fn a_quit_is_cancelled_when_its_save_fails() {
    let mut bench = Bench::with_file();
    bench.keys("i");
    bench.text("x");
    bench.keys("esc");
    write(&bench.path("a.txt"), "changed elsewhere\n");
    bench.event(Event::Close);
    assert!(bench.prompts(|kind| matches!(kind, PromptKind::Quit { save: true })));
    bench.keys("y");
    bench.until("the quit ends", |bench| bench.app.quitting.is_none());
    assert_eq!(bench.message(), "not quit: a.txt not saved");
    assert!(!bench.desktop.exited);
    assert_eq!(bench.read("a.txt"), "changed elsewhere\n");
}

#[test]
fn closing_the_window_twice_quits_without_an_answer() {
    let mut bench = Bench::with_file();
    bench.keys("i");
    bench.text("x");
    bench.keys("esc");
    bench.event(Event::Close);
    assert!(!bench.desktop.exited);
    bench.event(Event::Close);
    assert!(bench.desktop.exited);
    assert_eq!(bench.read("a.txt"), "one\ntwo\nthree\n");
}

#[test]
fn a_quit_cut_short_keeps_the_unsaved_text_for_the_next_start() {
    let mut bench = Bench::with_file();
    bench.keys("i");
    bench.text("x");
    bench.keys("esc");
    bench.command("write");
    bench.event(Event::Close);
    bench.event(Event::Close);
    assert!(bench.desktop.exited);
    let (ended, setup) = bench.finish();
    assert_eq!(ended, Ok(()));
    let kept = fs::read_dir(setup.path("state/glyph/recovery")).map_or_default(Iterator::count);
    assert!(kept > 0);
}

#[test]
fn a_frame_to_try_again_is_asked_for_and_one_skipped_is_not() {
    let mut bench = Bench::with_file();
    let frames = bench.window(1).frames;
    bench.window(1).draws = vec![Ok(Drawn::Skipped)];
    bench.event(Event::Redraw);
    assert_eq!(bench.window(1).frames, frames);
    bench.window(1).draws = vec![Ok(Drawn::Retry)];
    bench.event(Event::Redraw);
    assert_eq!(bench.window(1).frames, frames + 1);
}

#[test]
fn a_window_that_can_no_longer_be_drawn_to_ends_glyph_with_its_message() {
    let mut bench = Bench::with_file();
    bench.window(1).draws = vec![Err("the surface is gone".to_owned())];
    bench.event(Event::Redraw);
    assert!(bench.desktop.exited);
    let (ended, _) = bench.finish();
    assert_eq!(ended, Err("the surface is gone".to_owned()));
}

#[test]
fn the_size_and_the_scale_of_the_window_reach_the_editor() {
    let mut bench = Bench::with_file();
    let rows = bench.app.editor.focused_view().height();
    bench.event(Event::Resized((800, 300)));
    let fewer = bench.app.editor.focused_view().height();
    assert!(fewer < rows, "{fewer} of {rows}");
    bench.event(Event::Scaled(2.0));
    assert!((bench.window(1).scale - 2.0).abs() < f32::EPSILON);
    assert!(bench.app.editor.focused_view().height() < fewer);
    bench.event(Event::Occluded(true));
    bench.event(Event::Other);
}

#[test]
fn an_idle_window_wakes_for_the_blink_alone() {
    let mut bench = Bench::with_file();
    bench.until("the spinners end", |bench| {
        !bench.app.editor.is_animated() && bench.app.spin.is_none()
    });
    assert!(bench.app.blink.next_deadline().is_some());
    assert!(bench.desktop.wake <= bench.app.blink.next_deadline());
    bench.desktop.wake_at(None);
    bench.event(Event::Other);
    assert!(bench.desktop.wake.is_some());
}

#[test]
fn spinners_ask_for_a_frame_each_step() {
    let mut bench = Bench::with_file();
    let held = bench.app.loader.start("waiting");
    bench.until("the spinner", |bench| bench.app.spin.is_some());
    let frames = bench.window(1).frames;
    let due = bench.app.spin;
    bench.until("the next step", |bench| bench.app.spin > due);
    assert!(bench.window(1).frames > frames);
    assert!(
        bench
            .app
            .spin
            .is_some_and(|at| at <= Instant::now() + SPIN_STEP)
    );
    drop(held);
    bench.until("the spinner ends", |bench| bench.app.spin.is_none());
}

#[test]
fn the_dashboard_draws_the_logo_and_frees_it_once_closed() {
    let mut bench = Setup::new().start();
    bench.until("the logo", |bench| bench.window(1).images == 1);
    assert!(bench.app.compositor.logo().is_some());
    let path = bench.path("a.txt");
    bench.command(&format!("open {}", path.display()));
    bench.until("the file", |bench| bench.doc().path() == Some(&path));
    bench.event(Event::Redraw);
    assert_eq!(bench.window(1).images, 0);
    assert!(bench.app.compositor.logo().is_none());
}

#[test]
fn fonts_that_cannot_load_end_the_start() {
    use crate::outcome::UiOutcome;

    let mut bench = Bench::with_file();
    bench
        .app
        .workers
        .spawner()
        .deliver(Outcome::Ui(UiOutcome::Fonts(Err("none".to_owned()))));
    bench.until("the exit", |bench| bench.desktop.exited);
    let (ended, _) = bench.finish();
    assert_eq!(ended, Err("cannot load fonts: none".to_owned()));
}
