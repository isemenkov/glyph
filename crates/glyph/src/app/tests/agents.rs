//! The page with the conversations of all editors, and going from one
//! editor to another.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use glyph_editor::{ProjectOpen, PromptKind};

use super::harness::{Bench, Setup, write};

const LIMIT: Duration = Duration::from_secs(20);

/// An editor with the page open and another in `far`, which share a
/// runtime dir. That is of `here`, so `far` has to be dropped first.
struct Two {
    far: Bench,
    here: Bench,
}

fn start(project: &str, run: Option<&Path>) -> Bench {
    let mut setup = Setup::new();
    setup.project = setup.path(project);
    let run = run.map_or_else(|| setup.path("run"), Path::to_path_buf);
    setup
        .write("a.txt", "one\n")
        .file("a.txt")
        .running_in(&run)
        .opened("a.txt")
}

impl Two {
    fn new() -> Self {
        let here = start("here", None);
        let far = start("far", Some(&here.setup.path("run")));
        let mut two = Self { far, here };
        two.here.keys("space i L");
        two.until("the other editor", |two| two.page().contains("\nfar  "));
        two
    }

    /// With a conversation in `far` that asks whether to trust the folder.
    fn talking() -> Self {
        let mut two = Self::new();
        two.far.keys("space i n");
        two.far.until("the trust question", |far| {
            far.prompts(|kind| *kind == PromptKind::AgentTrust)
        });
        two.until("the conversation", |two| two.page().contains("needs you"));
        two
    }

    fn page(&self) -> String {
        self.here.doc_text()
    }

    #[track_caller]
    fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let limit = Instant::now() + LIMIT;
        while !done(self) {
            assert!(
                Instant::now() < limit,
                "{what}: {:?}, {}",
                self.here.message(),
                self.page()
            );
            self.here.take();
            self.far.take();
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Goes to the line with `part`, and with `ret` on from there.
    fn go_to(&mut self, part: &str) {
        let page = self.page();
        let line = page.lines().position(|line| line.contains(part));
        let line = line.unwrap_or_else(|| panic!("no {part}: {page}"));
        self.here.keys("g g");
        for _ in 0..line {
            self.here.keys("j");
        }
        self.here.keys("ret");
    }
}

#[test]
fn ret_opens_the_conversation_in_its_editor_with_the_token() {
    let mut two = Two::talking();
    two.go_to("● needs you");
    assert_eq!(two.far.open_windows(), 1);
    two.here.token("focus");
    two.until("the window", |two| two.far.open_windows() == 2);
    assert_eq!(two.far.window(2).token.as_deref(), Some("focus"));
    assert!(two.far.doc().name().contains("Claude"));
    assert_eq!(two.here.open_windows(), 1);
}

#[test]
fn a_project_without_a_conversation_opens_a_window() {
    let mut two = Two::new();
    two.go_to("far  no conversation");
    two.here.token("focus");
    two.until("the window", |two| two.far.open_windows() == 2);
    assert_eq!(two.far.window(2).token.as_deref(), Some("focus"));
}

#[test]
fn a_token_that_does_not_come_is_not_waited_for() {
    let mut two = Two::talking();
    two.go_to("● needs you");
    two.until("the window", |two| two.far.open_windows() == 2);
    assert_eq!(two.far.window(2).token, None);
}

#[test]
fn a_conversation_closed_meanwhile_is_told_and_opens_no_window() {
    let mut two = Two::talking();
    two.go_to("● needs you");
    two.far.keys("n");

    two.far.command("quit!");
    let open = two.far.open_windows();
    two.here.token("focus");
    two.until("the answer", |two| !two.here.message().is_empty());
    assert_eq!(
        two.here.message(),
        "cannot go there: that conversation is closed"
    );
    assert_eq!(two.far.open_windows(), open);
}

#[test]
fn an_editor_that_ends_leaves_the_page() {
    let Two { mut here, mut far } = Two::talking();
    far.keys("n");
    far.command("quit-all!");
    far.until("the exit", |far| far.desktop.exited);
    drop(far);
    here.until("it is gone", |here| !here.doc_text().contains("\nfar"));
}

#[test]
fn an_editor_that_switches_is_followed_to_its_new_project() {
    let mut two = Two::new();
    write(&two.far.setup.path("other/o.txt"), "other\n");
    two.far.pick("other", ProjectOpen::Switch);
    two.far.token("t");
    two.until("the new project", |two| {
        let page = two.page();
        page.contains("\nother  ") && !page.contains("\nfar  ")
    });
    assert_eq!(two.page().matches("no conversation").count(), 2);
}
