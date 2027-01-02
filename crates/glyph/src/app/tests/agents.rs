//! The page with the conversations of all editors, and going from one
//! editor to another.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use glyph_config::{Key, KeyCode, Modifiers};
use glyph_editor::{KeyPress, ProjectOpen, PromptKind};

use super::super::window::Event;
use super::harness::{Bench, Setup, write};

const LIMIT: Duration = Duration::from_secs(20);

/// An editor with the page open and another in `far`, which share a
/// runtime dir. That is of `here`, so `far` has to be dropped first.
struct Two {
    far: Bench,
    here: Bench,
}

fn start(project: &str, run: Option<&Path>) -> Bench {
    start_in(Setup::new(), project, run)
}

fn start_in(mut setup: Setup, project: &str, run: Option<&Path>) -> Bench {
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
        self.go_to_line(part);
        self.here.keys("ret");
    }

    fn go_to_line(&mut self, part: &str) {
        let page = self.page();
        let line = page.lines().position(|line| line.contains(part));
        let line = line.unwrap_or_else(|| panic!("no {part}: {page}"));
        self.here.keys("g g");
        for _ in 0..line {
            self.here.keys("j");
        }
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
    two.until("where it is", |two| !two.here.message().is_empty());
    assert_eq!(two.here.message(), "opened in a new window of far");
}

#[test]
fn what_it_asks_opens_there_and_takes_no_key_until_the_window_is_seen() {
    let mut two = Two::talking();
    two.go_to("● needs you");
    two.here.token("focus");
    two.until("the window", |two| two.far.open_windows() == 2);
    let trusts = |far: &Bench| far.prompts(|kind| *kind == PromptKind::AgentTrust);
    assert!(trusts(&two.far));
    thread::sleep(Duration::from_millis(350));
    two.far.event_in(2, Event::Focused(true));
    two.far.event_in(
        2,
        Event::Key(Some(KeyPress::new(Key::new(
            KeyCode::Char('y'),
            Modifiers::NONE,
        )))),
    );
    assert!(trusts(&two.far));
    thread::sleep(Duration::from_millis(350));
    two.far.event_in(
        2,
        Event::Key(Some(KeyPress::new(Key::new(
            KeyCode::Char('y'),
            Modifiers::NONE,
        )))),
    );
    assert!(!trusts(&two.far));
    two.until("it is ready", |two| two.page().contains("● ready"));
}

#[test]
fn the_next_that_waits_is_found_in_another_editor() {
    let mut two = Two::talking();
    two.here.command("buffer-close");
    two.here.keys("space i w");
    two.until("the token asked for", |two| {
        !two.here.window(1).asked.is_empty()
    });
    two.here.token("focus");
    two.until("the window", |two| two.far.open_windows() == 2);
    assert_eq!(two.far.window(2).token.as_deref(), Some("focus"));
    two.far.keys("n");
}

#[test]
fn nothing_waits_in_any_editor() {
    let mut two = Two::new();
    two.here.keys("space i w");
    two.until("the answer", |two| !two.here.message().is_empty());
    assert_eq!(two.here.message(), "no conversation waits for you");
}

#[test]
fn a_turn_of_another_editor_is_stopped() {
    let here = start("here", None);
    let setup = Setup::new().program(
        "claude",
        "while read -r line; do echo \"$line\" >> \"$here/got\"; done\n",
    );
    let far = start_in(setup, "far", Some(&here.setup.path("run")));
    let mut two = Two { far, here };
    two.here.keys("space i L");
    two.far.keys("space i n");
    two.far.until("the trust question", |far| {
        far.prompts(|kind| *kind == PromptKind::AgentTrust)
    });
    two.far.keys("y i");
    two.far.text("hi");
    two.far.keys("ret");
    two.until("the turn", |two| two.page().contains("● working"));
    two.until("the prompt", |two| two.far.written("got").contains("hi"));
    two.go_to_line("● working");
    two.here.keys("x y");
    two.until("the stop", |two| {
        two.far.written("got").contains("interrupt") && two.page().contains("● stopping")
    });
    assert_eq!(two.here.message(), "");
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

const PROMPT: &str = "fix the import";

/// Keeps a conversation of `project` in the state dir of `state`.
fn keep(state: &Setup, project: &Path, session: &str) {
    let folder = state.path("state/glyph/agent-snapshots").join(session);
    let record = format!(
        r#"{{"version":1,"root":"{}","conversation":{{"session":"{session}","first":"{PROMPT}","used":5,"review":{{"states":{{}},"first":null,"before":null,"after":null,"reviewed":null,"marked":[],"edits":[]}}}}}}"#,
        project.display()
    );
    write(&folder.join("conversation.json"), &record);
}

#[test]
fn a_closed_conversation_is_taken_up_by_the_editor_of_its_project() {
    let here = Setup::new();
    let run = here.path("run");
    let far = start("far", Some(&run));
    keep(&here, &far.setup.project, "s1");
    keep(&far.setup, &far.setup.project, "s1");
    let here = start_in(here, "here", None);
    let mut two = Two { far, here };
    two.here.keys("space i L");
    two.until("the other editor", |two| two.page().contains("\nfar  "));
    two.until("the closed one", |two| two.page().contains(PROMPT));
    two.go_to(PROMPT);
    two.here.token("focus");
    two.until("the window", |two| two.far.open_windows() == 2);
    assert_eq!(two.far.window(2).token.as_deref(), Some("focus"));
    two.until("the trust question", |two| {
        two.far.message().contains("no such conversation")
            || two.far.app.editor.windows().len() == 2 && two.page().contains("● needs you")
    });
    assert!(!two.page().contains("Earlier"), "{}", two.page());
}

#[test]
fn without_an_editor_one_is_started_to_take_the_conversation_up() {
    let setup = Setup::new().program(
        "glyph",
        "echo \"$PWD $@\" > \"$here/args.tmp\"\nmv \"$here/args.tmp\" \"$here/args\"\n",
    );
    let far = setup.path("far");
    write(&far.join("a.txt"), "one\n");
    keep(&setup, &far, "s1");
    keep(&setup, &setup.path("gone"), "s2");
    let mut here = start_in(setup, "here", None);
    here.keys("space i L");
    here.until("the closed ones", |here| {
        here.doc_text().matches(PROMPT).count() == 2
    });
    let line = |here: &Bench, part: &str| {
        let text = here.doc_text();
        let line = text
            .lines()
            .position(|line| line.trim_start().starts_with(part));
        line.unwrap_or_else(|| panic!("{text}"))
    };
    let go = |here: &mut Bench, line: usize| {
        here.keys("g g");
        (0..line).for_each(|_| here.keys("j"));
        here.keys("ret");
        here.token("focus");
    };
    let at = line(&here, "gone ");
    go(&mut here, at);
    here.until_message("no longer exists");
    let at = line(&here, "far ");
    go(&mut here, at);
    here.until_message("started Glyph in");
    here.until("the start", |here| !here.written("args").is_empty());
    assert_eq!(
        here.written("args"),
        format!("{} --resume s1\n", far.display())
    );
}

#[test]
fn a_start_goes_on_with_the_conversation_it_is_given() {
    for (session, file) in [("s1", false), ("s1", true), ("none", true)] {
        let setup = Setup::new();
        keep(&setup, &setup.project, "s1");
        let setup = if file {
            let mut before = setup.file("a.txt").opened("a.txt");
            before.command("quit");
            before.finish().1
        } else {
            setup
        };
        let mut bench = setup.resuming(session).start();
        if session == "none" {
            bench.until_message("no such conversation");
        } else {
            bench.until("the trust question", |bench| {
                bench.prompts(|kind| *kind == PromptKind::AgentTrust)
            });
            assert!(
                bench.doc().name().contains(PROMPT),
                "{}",
                bench.doc().name()
            );
        }
    }
}
