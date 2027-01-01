//! A Glyph on another host, its `ssh` a script that runs a plain
//! `sftp-server` here.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use glyph_editor::PromptKind;

use super::harness::{Bench, Setup, write};
use crate::outcome::{Outcome, RemoteOutcome};
use crate::remote::tests::sftp_server;

use super::super::RemoteEvent;

const TITLE: &str = "project — Glyph — box";

fn setup() -> Setup {
    let setup = Setup::new();
    let project = setup.project.display().to_string();
    setup
        .program(
            "ssh",
            &format!(
                "echo \"$@\" >> \"$here/calls\"\necho $$ > \"$here/server\"\nexec {} -d /\n",
                sftp_server().display()
            ),
        )
        .target(&format!("ssh://box{project}"))
}

fn placed(setup: Setup) -> Bench {
    let mut bench = setup.start();
    bench.until("the place", |bench| bench.app.remote.place.is_some());
    bench
}

fn open(bench: &mut Bench) {
    bench.command("open a.txt");
    bench.until("the file", |bench| bench.doc_text() == "one\ntwo\nthree\n");
}

/// As ssh asking `prompt`; the answer comes back here.
fn ask(bench: &Bench, prompt: &str) -> mpsc::Receiver<Option<glyph_editor::Answer>> {
    let (reply, answer) = mpsc::channel();
    bench
        .app
        .workers
        .spawner()
        .deliver(Outcome::Remote(RemoteOutcome::Event(RemoteEvent::Ask {
            prompt: prompt.to_owned(),
            reply,
        })));
    answer
}

#[test]
fn a_file_on_the_host_is_opened_changed_and_saved() {
    let mut bench = placed(setup());
    assert_eq!(bench.window(1).title, TITLE);
    assert!(bench.written("calls").contains("-- box sftp"));
    open(&mut bench);
    bench.keys("i");
    bench.text("far ");
    bench.keys("esc");
    bench.command("write");
    bench.until_message("a.txt saved");
    assert_eq!(bench.read("a.txt"), "far one\ntwo\nthree\n");
}

#[test]
fn the_files_of_the_host_are_listed() {
    let mut bench = placed(setup().write("b.txt", "bee\n"));
    bench.keys("space f");
    bench.until_rows(2);
    bench.text("b.txt");
    bench.until_rows(1);
    bench.keys("ret");
    bench.until("the file", |bench| bench.doc_text() == "bee\n");
}

#[test]
fn what_cannot_be_done_over_ssh_is_refused() {
    let setup = setup().write("m.rs", "fn main() {}\n");
    write(
        &setup.path("config/glyph/languages.toml"),
        "[[language]]\nname = \"rust\"\ngrammar = \"rust\"\nfile-types = [\"rs\"]\nformatter = { command = \"cat\" }\n",
    );
    let mut bench = placed(setup);
    bench.command("open m.rs");
    bench.until("the file", |bench| bench.doc_text() == "fn main() {}\n");
    bench.command("format");
    assert_eq!(bench.message(), "formatting is not available over ssh");
    bench.command("explorer-copy b.txt");
    bench.until_message("file operations are not available over ssh");
    assert!(!bench.path("b.txt").exists());
    bench.command("log");
    assert!(bench.message().starts_with("the log is at "));
    bench.keys("space /");
    bench.text("one");
    bench.until_message("project search is not available over ssh");
    bench.keys("esc space i n");
    assert_eq!(bench.message(), "agents are not available over ssh");
}

#[test]
fn the_agents_of_editors_here_are_shown_over_ssh() {
    let here = Setup::new();
    let run = here.path("run");
    let mut here = here.file("a.txt").running_in(&run).opened("a.txt");
    let mut far = placed(setup().running_in(&run));
    far.keys("space i L");
    let limit = Instant::now() + Duration::from_secs(20);
    while !far.doc_text().contains("\nproject  ") {
        assert!(Instant::now() < limit, "{}", far.doc_text());
        here.take();
        far.take();
        thread::sleep(Duration::from_millis(5));
    }
    assert_ne!(far.message(), "agents are not available over ssh");
}

#[test]
fn a_host_that_refuses_is_told_and_tried_again_when_asked() {
    let good = setup();
    let bad = good.program("ssh", "echo 'Permission denied' >&2\nexit 255\n");
    let mut bench = bad.start();
    bench.until("the refusal", |bench| {
        bench.message().contains("Permission denied") && !bench.app.remote.placing
    });
    assert!(bench.app.remote.place.is_none());
    bench.keys("space f");
    bench.until_message("cannot list files: cannot connect to box: Permission denied");
    bench.keys("esc");
    super::harness::put_program(
        &bench.setup.path("bin"),
        "ssh",
        &format!("exec {} -d /\n", sftp_server().display()),
    );
    bench.keys("space R");
    bench.until("the place", |bench| bench.app.remote.place.is_some());
    assert_eq!(bench.window(1).title, TITLE);
}

#[test]
fn a_path_that_is_not_there_is_told() {
    let setup = setup();
    let missing = setup.project.join("none/such.txt");
    let mut bench = setup
        .target(&format!("ssh://box{}", missing.display()))
        .start();
    bench.until("the answer", |bench| {
        !bench.message().is_empty() && !bench.app.remote.placing
    });
}

#[test]
fn a_question_of_ssh_is_answered_or_dropped() {
    let mut bench = placed(setup());
    let answer = ask(&bench, "Password: ");
    bench.until("the question", |bench| {
        bench.prompts(|kind| *kind == PromptKind::Secret)
    });
    assert!(!bench.window(1).ime);
    bench.typed("open");
    bench.keys("ret");
    let given = answer.recv().unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        given.as_ref().map(|answer| answer.as_bytes().to_vec()),
        Some(b"open".to_vec())
    );

    let answer = ask(&bench, "Password: ");
    bench.until("the question", |bench| bench.prompts(|_| true));
    bench.keys("esc");
    assert!(answer.recv().is_ok_and(|answer| answer.is_none()));
}

#[test]
fn a_question_goes_away_with_the_connection() {
    let mut bench = placed(setup());
    let answer = ask(&bench, "Password: ");
    bench.until("the question", |bench| bench.prompts(|_| true));
    let server = bench.written("server").trim().parse().ok();
    let server = server.and_then(rustix::process::Pid::from_raw);
    let server = server.unwrap_or_else(|| panic!("no server"));
    rustix::process::kill_process(server, rustix::process::Signal::KILL)
        .unwrap_or_else(|err| panic!("{err}"));
    bench.until_message("connection to box lost");
    assert!(!bench.prompts(|_| true));
    assert!(answer.recv().is_ok_and(|answer| answer.is_none()));
    bench.keys("space R");
    bench.until_message("connected to box");
}

#[test]
fn a_remote_project_open_in_another_glyph_ends_this_one() {
    let first = placed(setup());
    let run = first.setup.path("run");
    let project = first.setup.project.clone();
    let claim = crate::instance::claim_on(Some(&run), Some("ssh://box"), &project, &[], None);
    assert!(matches!(claim, crate::instance::Claim::Joined));
}

#[test]
fn another_glyph_is_started_on_a_host_typed() {
    let setup = Setup::new()
        .file("a.txt")
        .program("glyph", "echo \"$@\" > \"$here/started\"\n");
    write(&setup.path("home/.ssh/config"), "Host top\n");
    let mut bench = setup.opened("a.txt");
    bench.keys("space O");
    bench.until("the hosts", |bench| {
        bench.prompts(|kind| *kind == PromptKind::SshTarget)
    });
    bench.text("top/srv");
    bench.keys("ret");
    bench.until_message("started Glyph on ssh://top/srv");
    bench.until("the start", |bench| {
        bench.written("started").trim() == "-- ssh://top/srv"
    });
}

#[test]
fn a_host_that_makes_no_sense_is_refused() {
    let mut bench = Bench::with_file();
    bench.keys("space O");
    bench.text("-oops");
    bench.keys("ret");
    assert!(
        bench.message().starts_with("ssh://-oops: "),
        "{}",
        bench.message()
    );
    bench.keys("space R");
    assert_eq!(bench.message(), "not connected over ssh");
}
