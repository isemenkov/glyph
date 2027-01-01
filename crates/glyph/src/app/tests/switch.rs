//! Going to another project: in this window, in one of its own, and not
//! at all.

use glyph_editor::{ProjectAt, ProjectOpen, Request, SessionRequest};

use super::super::window::Event;
use super::harness::{Bench, Setup, write};
use crate::instance::{self, Claim};

impl Bench {
    /// The project picked, as from the dashboard.
    pub(super) fn pick(&mut self, name: &str, how: ProjectOpen) {
        let root = self.setup.path(name);
        self.app
            .editor
            .request(Request::Session(SessionRequest::OpenProject {
                project: ProjectAt::local(root),
                how,
            }));
        self.app.requests();
        self.event(Event::Other);
    }

    /// The compositor's answer to the last token asked for.
    pub(super) fn token(&mut self, token: &str) {
        let asked = self.window(1).asked.last().copied();
        let asked = asked.unwrap_or_else(|| panic!("no token asked"));
        self.event(Event::Token(asked, token.to_owned()));
    }
}

fn with_other() -> Bench {
    let setup = Setup::new().file("a.txt");
    write(&setup.path("other/o.txt"), "other\n");
    setup.opened("a.txt")
}

#[test]
fn a_project_with_everything_saved_is_switched_to() {
    let mut bench = with_other();
    bench.pick("other", ProjectOpen::Switch);
    bench.token("t");
    bench.until_message("switched to");
    assert_eq!(
        bench.app.editor.project_root(),
        bench.setup.path("other").as_path()
    );
    assert!(bench.app.editor.dashboard().is_some());
    assert_eq!(bench.window(1).title, "other — Glyph");
    assert_eq!(bench.open_windows(), 1);
}

#[test]
fn going_back_restores_the_session_of_the_first_project() {
    let setup = Setup::new();
    write(&setup.path("other/o.txt"), "other\n");
    let mut bench = setup.start();
    bench.command(&format!("open {}", bench.path("a.txt").display()));
    bench.until("the file", |bench| bench.doc_text() == "one\ntwo\nthree\n");
    bench.pick("other", ProjectOpen::Switch);
    bench.until_message("switched to");
    bench.pick("project", ProjectOpen::Switch);
    bench.until("the first project", |bench| {
        bench.doc_text() == "one\ntwo\nthree\n"
    });
}

#[test]
fn unsaved_text_keeps_the_project() {
    let mut bench = with_other();
    bench.keys("i");
    bench.text("x");
    bench.keys("esc");
    bench.pick("other", ProjectOpen::Switch);
    bench.until_message("not switched: a.txt not saved");
    assert_eq!(bench.app.editor.project_root(), bench.setup.project);
}

#[test]
fn text_typed_while_the_token_is_awaited_keeps_the_project() {
    let mut bench = with_other();
    bench.pick("other", ProjectOpen::Switch);
    bench.keys("i");
    bench.text("x");
    bench.keys("esc");
    bench.token("t");
    bench.until_message("not switched: a.txt not saved");
    assert_eq!(bench.app.editor.project_root(), bench.setup.project);
}

#[test]
fn a_save_running_is_awaited_before_the_switch() {
    let mut bench = with_other();
    bench.keys("i");
    bench.text("late ");
    bench.keys("esc");
    bench.command("write");
    bench.pick("other", ProjectOpen::Switch);
    assert_eq!(bench.window(1).asked.len(), 0);
    bench.until_message("switched to");
    assert_eq!(bench.read("a.txt"), "late one\ntwo\nthree\n");
}

#[test]
fn a_project_open_in_another_glyph_ends_this_one() {
    let mut bench = with_other();
    let other = bench.setup.path("other");
    let claim = instance::claim(Some(&bench.setup.path("run")), &other, &[], None);
    assert!(matches!(claim, Claim::Own(_)));
    bench.pick("other", ProjectOpen::Switch);
    bench.token("t");
    bench.until("the exit", |bench| bench.desktop.exited);
}

#[test]
fn a_project_that_is_gone_is_told() {
    let mut bench = with_other();
    bench.pick("nowhere", ProjectOpen::Switch);
    assert!(bench.message().ends_with("nowhere no longer exists"));
    assert_eq!(bench.window(1).asked.len(), 0);
}

#[test]
fn a_project_in_a_new_window_starts_another_glyph() {
    let setup = Setup::new()
        .file("a.txt")
        .program("glyph", "pwd > \"$here/started\"\n");
    write(&setup.path("other/o.txt"), "other\n");
    let mut bench = setup.opened("a.txt");
    bench.pick("other", ProjectOpen::NewWindow);
    bench.token("t");
    bench.until_message("started Glyph in");
    let other = bench.setup.path("other").display().to_string();
    bench.until("the start", |bench| {
        bench.written("started").trim() == other
    });
}

#[test]
fn a_glyph_that_cannot_start_is_told() {
    let mut bench = with_other();
    bench.pick("other", ProjectOpen::NewWindow);
    bench.until_message("cannot start Glyph in");
}

#[test]
fn the_own_project_closes_the_dashboard_or_opens_a_window() {
    let mut bench = with_other();
    bench.keys("space h");
    assert!(bench.app.editor.dashboard().is_some());
    bench.pick("project", ProjectOpen::Switch);
    assert!(bench.app.editor.dashboard().is_none());
    bench.pick("project", ProjectOpen::NewWindow);
    bench.token("t");
    assert_eq!(bench.open_windows(), 2);
}
