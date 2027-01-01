use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use glyph_agent::Mode;
use glyph_config::KeySequence;
use glyph_core::Rope;
use glyph_editor::{FileText, Invocation, KeyPress, Place, PromptKind, Request};

use super::*;
use crate::git::snapshot;
use crate::git::tests::git;
use crate::test_dir::TestDir;

const LIMIT: Duration = Duration::from_secs(20);

const INIT: &str = r#"{"type":"system","subtype":"init","cwd":"/w","session_id":"s","model":"m","permissionMode":"default","claude_code_version":"2.1.358"}"#;
const DONE: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":""}"#;
const STOPPED: &str = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_tools","errors":["x"]}"#;

/// What the agent's text is written as.
fn text(text: &str) -> String {
    format!(
        r#"{{"type":"assistant","message":{{"id":"m","model":"m","role":"assistant","content":[{{"type":"text","text":"{text}"}}]}},"parent_tool_use_id":null}}"#
    )
}

fn question(tool: &str, input: &str) -> String {
    format!(
        r#"{{"type":"control_request","request_id":"q","request":{{"subtype":"can_use_tool","tool_name":"{tool}","input":{input},"tool_use_id":"t"}}}}"#
    )
}

/// Prints `line` as it is.
fn say(line: &str) -> String {
    format!("cat <<'EOF'\n{line}\nEOF\n")
}

/// An editor with a shell script in place of the
/// agent, run in its folder.
struct Fixture {
    dir: TestDir,
    editor: Editor,
    agents: Agents,
    workers: Workers<AgentDone>,
    /// The project's states saved.
    saved: usize,
    /// Hands on what is asked about usage, which most scripts would take
    /// for a prompt.
    asks: bool,
}

impl Fixture {
    fn new(script: &str) -> Self {
        let dir = TestDir::new("agent");
        let program = dir.path().join("agent.sh");
        let project = dir.path().join("project");
        fs::create_dir(&project).unwrap_or_else(|err| panic!("{err}"));
        fs::write(&program, format!("#!/bin/sh\n{script}")).unwrap_or_else(|err| panic!("{err}"));
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))
            .unwrap_or_else(|err| panic!("{err}"));
        let mut editor = Editor::with_builtin_commands();
        editor.set_directories(project.clone(), project);
        let trusted = dir.path().join("state/trusted.json");
        let mut agents = Agents::new(
            Groups::default(),
            AgentFiles {
                trusted: Some(trusted),
                snapshots: Some(dir.path().join("state/snapshots")),
                comments: Some(dir.path().join("state/comments")),
                accounts: Some(dir.path().join("state/accounts.json")),
                usage: Some(dir.path().join("state/usage")),
                folders: ConfigFolders {
                    named: None,
                    default: Some(dir.path().join("claude")),
                },
            },
        );
        agents.program = program;
        Self {
            dir,
            editor,
            agents,
            workers: Workers::new(2, Arc::new(|| {})).unwrap_or_else(|err| panic!("{err}")),
            saved: 0,
            asks: false,
        }
    }

    /// The conversation open, its folder said yes to.
    fn started(script: &str) -> Self {
        let mut fixture = Self::new(script);
        fixture.open();
        fixture.until("the trust question", Fixture::asked_trust);
        fixture.keys("y");
        fixture.types_in_manual();
        fixture
    }

    /// Goes from the mode `auto`, in which a conversation begins, to
    /// `manual`, which no script is told, and to insert mode.
    fn types_in_manual(&mut self) {
        self.keys("S-tab S-tab");
        self.command("insert_mode");
    }

    /// A script whose first turn is over.
    fn answered(script: &str) -> Self {
        let mut fixture = Self::started(&format!("read -r line\n{}{script}", say(DONE)));
        fixture.send("hi");
        fixture.until("the answer", |f| f.saved == 2);
        fixture
    }

    fn focused(&self, name: &str) -> bool {
        self.editor.focused_document().name().starts_with(name)
    }

    /// Glyph quit and started again.
    fn restart(&mut self) {
        self.agents.stop();
        let project = self.dir.path().join("project");
        self.editor = Editor::with_builtin_commands();
        self.editor.set_directories(project.clone(), project);
        self.saved = 0;
    }

    fn open(&mut self) {
        self.editor
            .run("agent_new", Invocation::new(Instant::now()))
            .unwrap_or_else(|err| panic!("{err}"));
    }

    fn asked_trust(&self) -> bool {
        self.editor
            .prompt()
            .is_some_and(|prompt| *prompt.kind() == PromptKind::AgentTrust)
    }

    fn keys(&mut self, keys: &str) {
        let sequence = KeySequence::parse(keys).unwrap_or_else(|err| panic!("{err}"));
        for key in sequence.keys() {
            self.editor
                .key(&KeyPress::new(*key), Instant::now())
                .unwrap_or_else(|err| panic!("{keys}: {err}"));
        }
    }

    fn send(&mut self, text: &str) {
        self.editor
            .insert_text(text, Instant::now())
            .unwrap_or_else(|err| panic!("{err}"));
        self.keys("ret");
    }

    /// Answers the question waiting; `ret` opens it when it did not open
    /// by itself.
    fn answer(&mut self, keys: &str) {
        if self.editor.prompt().is_none() {
            self.keys("ret");
        }
        thread::sleep(Duration::from_millis(350));
        self.keys(keys);
    }

    fn step(&mut self) {
        for request in self.editor.take_requests() {
            if let Request::Agent(request) = request
                && (self.asks || !matches!(request, AgentRequest::Ask { .. }))
            {
                self.agents
                    .request(&mut self.editor, &self.workers, request);
            }
        }
        for done in self.workers.take() {
            self.saved += usize::from(matches!(done, AgentDone::Saved { .. }));
            self.agents.finished(&mut self.editor, done, Instant::now());
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + LIMIT;
        while !done(self) {
            assert!(
                Instant::now() < deadline,
                "{what}: {}; {:?}",
                self.said(),
                self.editor.message()
            );
            self.step();
            thread::sleep(Duration::from_millis(5));
        }
        self.step();
    }

    fn until_said(&mut self, text: &str) {
        self.until(text, |f| f.said().contains(text));
    }

    fn said(&self) -> String {
        self.editor
            .documents()
            .find(|(_, doc)| doc.name().starts_with("Claude"))
            .map_or_default(|(_, doc)| doc.text().to_string())
    }

    fn file(&self, name: &str) -> String {
        fs::read_to_string(self.dir.path().join("project").join(name)).unwrap_or_default()
    }

    /// The pid a script wrote to `name` with a line break after it.
    fn pid(&self, name: &str) -> Option<i32> {
        self.file(name).strip_suffix('\n')?.parse().ok()
    }

    fn until_pid(&mut self, name: &str) -> i32 {
        self.until(name, |f| f.pid(name).is_some());
        self.pid(name).unwrap_or_default()
    }

    fn close(&mut self) {
        self.keys("esc");
        self.editor
            .run_typed("bc", Instant::now())
            .unwrap_or_else(|err| panic!("{err}"));
        self.step();
    }

    fn until_gone(&mut self) {
        self.until("the agent is still there", |f| {
            f.agents.running.is_empty() && f.agents.ending.iter().all(Receiver::is_closed)
        });
    }
}

fn alive(pid: i32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
        stat.rsplit_once(") ")
            .is_some_and(|(_, rest)| !rest.starts_with('Z'))
    })
}

#[test]
fn a_prompt_is_answered_in_the_trusted_folder() {
    let script = format!(
        "echo \"$@\" > args\nread -r line\necho \"$line\" > got\n{}{}{}cat > /dev/null",
        say(INIT),
        say(&text("Hello.")),
        say(DONE)
    );
    let mut fixture = Fixture::started(&script);
    fixture.send("hi");
    fixture.until_said("> hi\n\nHello.");
    assert_eq!(fixture.file("got").as_bytes(), glyph_agent::prompt("hi"));
    let args = fixture.file("args");
    assert!(args.contains("--permission-mode manual"), "{args}");
    assert!(args.contains("--permission-prompt-tool stdio"), "{args}");
    let kept = fixture.dir.path().join("state/trusted.json");
    fixture.until("the folder is not kept", |_| kept.exists());
    fixture.close();
    fixture.until_gone();
    fixture.open();
    fixture.until("no second question", |f| f.focused("prompt to Claude"));
    assert!(!fixture.asked_trust());
}

#[test]
fn a_conversation_begins_in_the_mode_auto() {
    let keep = "read -r line\nprintf '%s\\n' \"$line\" >> got\n";
    let script = format!("{keep}{keep}{}{}cat > /dev/null", say(INIT), say(DONE));
    let mut fixture = Fixture::new(&script);
    fixture.open();
    fixture.until("the trust question", Fixture::asked_trust);
    fixture.keys("y");
    fixture.command("insert_mode");
    fixture.send("hi");
    fixture.until("the end", |f| f.saved == 2);
    let expected = [
        glyph_agent::set_mode("glyph-mode-1", &Mode::Auto),
        glyph_agent::prompt("hi"),
    ];
    assert_eq!(fixture.file("got").as_bytes(), expected.concat());
    fixture.agents.stop();
}

#[test]
fn a_no_to_the_folder_starts_and_writes_nothing() {
    let mut fixture = Fixture::new("echo started > started");
    fixture.open();
    fixture.until("the trust question", Fixture::asked_trust);
    fixture.keys("n");
    fixture.step();
    assert!(fixture.agents.running.is_empty());
    assert!(!fixture.dir.path().join("state").exists());
    assert_eq!(fixture.file("started"), "");
}

#[test]
fn an_edit_is_made_after_a_yes() {
    let edit = question(
        "Edit",
        r#"{"file_path":"a.txt","old_string":"blue","new_string":"green","replace_all":false}"#,
    );
    let script = format!(
        "read -r line\n{}{}read -r line\necho \"$line\" > got\n{}{}cat > /dev/null",
        say(INIT),
        say(&edit),
        say(&text("Changed.")),
        say(DONE)
    );
    let mut fixture = Fixture::started(&script);
    fixture.send("edit");
    fixture.until_said("    - blue\n    + green");
    assert_eq!(fixture.file("got"), "");
    fixture.answer("y");
    fixture.until_said("Changed.");
    assert_eq!(fixture.file("got").as_bytes(), glyph_agent::allow("q", "t"));
}

#[test]
fn a_command_is_refused_with_the_reason() {
    let script = format!(
        "read -r line\n{}{}read -r line\necho \"$line\" > got\n{}cat > /dev/null",
        say(INIT),
        say(&question("Bash", r#"{"command":"make install"}"#)),
        say(DONE)
    );
    let mut fixture = Fixture::started(&script);
    fixture.send("install");
    fixture.until_said("    make install");
    fixture.answer("n");
    fixture
        .editor
        .insert_text("not now", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    fixture.keys("ret");
    fixture.until("the answer", |f| !f.file("got").is_empty());
    assert_eq!(
        fixture.file("got").as_bytes(),
        glyph_agent::deny("q", "t", "not now")
    );
}

#[test]
fn a_plan_is_changed_and_then_accepted() {
    let plan = |text: &str| {
        say(&question(
            "ExitPlanMode",
            &format!(r#"{{"plan":"{text}"}}"#),
        ))
    };
    let keep = "read -r line\nprintf '%s\\n' \"$line\" >> got\n";
    let script = format!(
        "{keep}{keep}{}{}{keep}{}{keep}{keep}{}{}cat > /dev/null",
        say(INIT),
        plan("1. Blue"),
        plan("1. Green"),
        say(&text("Done.")),
        say(DONE)
    );
    let mut fixture = Fixture::started(&script);
    fixture.keys("S-tab S-tab S-tab");
    fixture.send("paint");
    fixture.until_said("offers a plan, version 1");
    fixture.send("green");
    fixture.until_said("offers a plan, version 2");
    fixture.command("agent_plan");
    assert_eq!(fixture.editor.focused_document().text(), "1. Green\n");
    fixture.command("agent_plan_accept");
    fixture.until_said("Done.");
    let expected = [
        glyph_agent::set_mode("glyph-mode-1", &Mode::Plan),
        glyph_agent::prompt("paint"),
        glyph_agent::deny("q", "t", "green"),
        glyph_agent::set_mode("glyph-mode-2", &Mode::Ask),
        glyph_agent::allow("q", "t"),
    ];
    assert_eq!(fixture.file("got").as_bytes(), expected.concat());
}

#[test]
fn a_turn_is_interrupted_and_the_next_one_runs() {
    let script = format!(
        "read -r line\n{}{}read -r line\necho \"$line\" > got\n{}read -r line\n{}{}cat > /dev/null",
        say(INIT),
        say(&text("Working")),
        say(STOPPED),
        say(&text("Again")),
        say(DONE)
    );
    let mut fixture = Fixture::started(&script);
    fixture.send("work");
    fixture.until_said("Working");
    fixture
        .editor
        .run("agent_stop", Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    fixture.until_said("Stopped");
    assert_eq!(
        fixture.file("got").as_bytes(),
        glyph_agent::stop_turn("glyph-stop-1")
    );
    fixture.send("again");
    fixture.until_said("Again");
}

#[test]
fn a_program_that_dies_says_why() {
    let script = format!(
        "read -r line\n{}{}echo 'out of luck' >&2\nexit 3",
        say(INIT),
        say(&text("Half an ans"))
    );
    let mut fixture = Fixture::started(&script);
    fixture.send("hi");
    fixture.until_said("Claude ended");
    let said = fixture.said();
    assert!(said.contains("Half an ans"), "{said}");
    assert!(said.contains("exit status: 3"), "{said}");
    assert!(said.contains("    out of luck"), "{said}");
    assert!(fixture.agents.running.is_empty());
    assert_eq!(fixture.agents.groups.pids(), Vec::<i32>::new());
}

#[test]
fn nonsense_is_counted_and_an_unreadable_question_refused() {
    let script = format!(
        "read -r line\nprintf 'non\\377sense\\n{{\\n'\n{}read -r line\necho \"$line\" > got\ncat > /dev/null",
        say(r#"{"type":"control_request","request_id":"q","request":{"subtype":"new_thing"}}"#)
    );
    let mut fixture = Fixture::started(&script);
    fixture.send("hi");
    fixture.until_said("2 messages of Claude could not be read.");
    fixture.until("the refusal", |f| !f.file("got").is_empty());
    let got = fixture.file("got");
    assert!(got.contains(r#""subtype":"error""#), "{got}");
    assert!(!got.contains("allow"), "{got}");
}

#[test]
fn a_missing_program_and_a_missing_folder_are_told_apart() {
    let mut fixture = Fixture::new("");
    fixture.agents.program = fixture.dir.path().join("none");
    fixture.open();
    fixture.until("the trust question", Fixture::asked_trust);
    fixture.keys("y");
    fixture.until("the prompt", |f| f.focused("prompt to Claude"));
    fixture.types_in_manual();
    fixture.send("hi");
    fixture.until_said("claude was not found");

    let mut fixture = Fixture::new("");
    fixture.open();
    fixture.until("the trust question", Fixture::asked_trust);
    fs::remove_dir_all(fixture.dir.path().join("project")).unwrap_or_else(|err| panic!("{err}"));
    fixture.keys("y");
    fixture.until("the prompt", |f| f.focused("prompt to Claude"));
    fixture.types_in_manual();
    fixture.send("hi");
    fixture.until_said("claude did not start");
}

#[test]
fn closing_ends_the_agent_and_a_command_in_its_own_session() {
    let script = "setsid sh -c 'echo $$ > command; exec sleep 600' &\n\
                  echo $$ > agent\ntrap '' TERM INT\nwhile :; do sleep 1; done";
    let mut fixture = Fixture::answered(script);
    let agent = fixture.until_pid("agent");
    let command = fixture.until_pid("command");
    assert!(alive(agent) && alive(command));
    fixture.close();
    assert_eq!(fixture.said(), "");
    fixture.until_gone();
    assert!(!alive(agent));
    fixture.until("the command runs on", |_| !alive(command));
}

#[test]
fn an_agent_that_ends_with_its_stdin_takes_its_command_along() {
    let script = "setsid sh -c 'echo $$ > command; exec sleep 600' &\n\
                  echo $$ > agent\ncat > /dev/null";
    let mut fixture = Fixture::answered(script);
    let agent = fixture.until_pid("agent");
    let command = fixture.until_pid("command");
    let started = Instant::now();
    fixture.close();
    fixture.until_gone();
    assert!(
        started.elapsed() < PATIENCE_OF_TASK,
        "{:?}",
        started.elapsed()
    );
    assert!(!alive(agent));
    fixture.until("the command runs on", |_| !alive(command));
}

const PATIENCE_OF_TASK: Duration = Duration::from_secs(2);

#[test]
fn a_turn_under_way_is_interrupted_before_the_end() {
    let script = format!(
        "read -r line\n{}read -r line\necho \"$line\" > got\n{}cat > /dev/null\necho end > end",
        say(&text("Working")),
        say(STOPPED)
    );
    let mut fixture = Fixture::started(&script);
    fixture.send("work");
    fixture.until_said("Working");
    fixture.close();
    fixture.until_gone();
    assert_eq!(
        fixture.file("got").as_bytes(),
        glyph_agent::interrupt("glyph-end")
    );
    assert_eq!(fixture.file("end"), "end\n");
}

#[test]
fn quitting_waits_for_the_agents() {
    let script = "echo $$ > agent\ncat > /dev/null\necho end > end";
    let mut fixture = Fixture::answered(script);
    let agent = fixture.until_pid("agent");
    fixture.agents.stop();
    assert!(!alive(agent));
    assert_eq!(fixture.file("end"), "end\n");
}

#[test]
fn the_panic_hook_reaches_a_command_in_its_own_session() {
    let script = "setsid sh -c 'echo $$ > command; exec sleep 600' &\necho $$ > agent\nsleep 600";
    let mut fixture = Fixture::answered(script);
    let agent = fixture.until_pid("agent");
    let command = fixture.until_pid("command");
    fixture.agents.groups.try_kill_all();
    fixture.until("the agent runs on", |_| !alive(agent) && !alive(command));
}

#[test]
fn the_list_of_folders_is_kept_apart_from_the_project() {
    let mut fixture = Fixture::started("cat > /dev/null");
    let file = fixture.dir.path().join("state/trusted.json");
    fixture.until("the folder is not kept", |_| file.exists());
    assert!(trust::holds(&file, &fixture.dir.path().join("project")).is_ok_and(|held| held));
}

/// An agent that at each prompt writes `f<n>.txt` and adds a line to
/// `all.txt` as a command would, reporting no edit.
fn commands() -> String {
    format!(
        "{}n=0\nwhile read -r line; do\nn=$((n + 1))\necho $n > f$n.txt\necho $n >> all.txt\n{}{}done\n",
        say(INIT),
        say(&text("Done.")),
        say(DONE)
    )
}

impl Fixture {
    /// A conversation with `commands` in a repository.
    fn reviewing() -> Self {
        let mut fixture = Self::new(&commands());
        let project = fixture.dir.path().join("project");
        git(&project, &["init", "-q"]);
        fs::write(project.join("mine.txt"), "1\n").unwrap_or_else(|err| panic!("{err}"));
        fixture.open();
        fixture.until("the trust question", Self::asked_trust);
        fixture.keys("y");
        fixture.types_in_manual();
        fixture
    }

    /// Sends the `n`th prompt and waits for its answer and the state
    /// after it.
    fn round(&mut self, n: usize) {
        self.send("go");
        self.until("the answer", |f| f.said().matches("Done.").count() == n);
        self.until("the state", |f| f.saved == 2 * n);
    }

    fn command(&mut self, name: &str) {
        self.editor
            .run(name, Invocation::new(Instant::now()))
            .unwrap_or_else(|err| panic!("{err}"));
    }

    fn listed(&mut self) -> Vec<String> {
        self.command("normal_mode");
        self.command("agent_review");
        self.until("the review", |f| f.editor.picker().is_some());
        self.rows()
    }

    fn close_picker(&mut self) {
        self.keys("esc");
        assert!(self.editor.picker().is_none());
    }

    fn rows(&self) -> Vec<String> {
        let Some(picker) = self.editor.picker() else {
            return Vec::new();
        };
        (0..picker.len())
            .filter_map(|n| Some(picker.row(n)?.0.cells[3].text.to_string()))
            .collect()
    }
}

#[test]
fn a_review_shows_every_answer_since_the_last_one() {
    let mut fixture = Fixture::reviewing();
    fixture.round(1);
    assert_eq!(fixture.listed(), ["all.txt", "f1.txt"]);
    fixture.close_picker();
    for n in 2..=5 {
        let mine = fixture.dir.path().join("project/mine.txt");
        fs::write(mine, format!("{n}\n")).unwrap_or_else(|err| panic!("{err}"));
        fixture.command("insert_mode");
        fixture.round(n);
    }
    let all = [
        "all.txt", "f1.txt", "f2.txt", "f3.txt", "f4.txt", "f5.txt", "mine.txt",
    ];
    assert_eq!(fixture.listed(), all);
    fixture.keys("A-o");
    fixture.until("the last answer", |f| f.rows().len() != all.len());
    assert_eq!(fixture.rows(), ["all.txt", "f5.txt"]);
    fixture.close_picker();
    fixture.close();
    let states = fixture.dir.path().join("state/snapshots");
    fixture.until("the conversation is not kept", |_| {
        snapshot::kept(&states).len() == 1
    });
}

#[test]
fn a_comment_not_sent_reaches_the_agent_after_a_restart() {
    let script = "while read -r line; do echo \"$line\" >> got; done\n";
    let mut fixture = Fixture::new(script);
    let project = fixture.dir.path().join("project");
    let comments = fixture.dir.path().join("state/comments");
    let kept = || fs::read_dir(&comments).map_or(0, Iterator::count);
    let open = |fixture: &mut Fixture| {
        let text = FileText::new(Rope::from_str("one\ntwo\n"));
        fixture
            .editor
            .open_file(project.join("a.txt"), text, Place::Focused);
    };
    open(&mut fixture);
    fixture.step();
    fixture.command("agent_ask");
    fixture.send("Why one?");
    fixture.until("the comment is not kept", |_| kept() == 1);
    fixture.restart();
    fixture.open();
    fixture.until("the trust question", Fixture::asked_trust);
    fixture.keys("y esc");
    fixture.command("agent_send");
    fixture.until("nothing sent", |f| {
        f.file("got").contains("1. question, a.txt line 1")
    });
    assert!(fixture.file("got").contains("Why one?"));
    fixture.until("the comment sent is still kept", |_| kept() == 0);
    fixture.agents.stop();
}

#[test]
fn a_question_at_the_lines_is_answered_there() {
    let script = format!(
        "read -r line; read -r line; printf '%s\\n' \"$line\" > got\n{}{}{}read -r line\n",
        say(INIT),
        say(&text("It is **one**.")),
        say(DONE)
    );
    let mut fixture = Fixture::new(&script);
    let path = fixture.dir.path().join("project/a.txt");
    fs::write(&path, "one\n").unwrap_or_else(|err| panic!("{err}"));
    let text = FileText::new(Rope::from_str("one\n"));
    fixture.editor.open_file(path, text, Place::Focused);
    let view = fixture.editor.focused();
    fixture
        .editor
        .set_view_size(view, 40, 80)
        .unwrap_or_else(|err| panic!("{err}"));
    fixture.command("agent_talk");
    fixture.send("Why?");
    fixture.until("the trust question", |f| {
        f.editor
            .prompt()
            .is_some_and(|prompt| matches!(prompt.kind(), PromptKind::AgentTalkTrust { .. }))
    });
    thread::sleep(Duration::from_millis(350));
    fixture.keys("y");
    let rows = |f: &Fixture| -> Vec<String> {
        let blocks = f.editor.focused_view().rows().blocks();
        let rows = blocks.iter().flat_map(|block| block.rows.iter());
        rows.map(|row| row.text.trim().to_owned()).collect()
    };
    fixture.until("the answer", |f| {
        rows(f).iter().any(|row| row == "It is one.")
    });
    fixture.until("the end", |f| rows(f)[0].contains("done"));
    assert!(fixture.focused("a.txt"));
    assert!(fixture.file("got").contains(
        r"Why?\n\nI ask about these lines:\n- a.txt, line 1, as they were when asked:\n```\none\n```"
    ));
    fixture.agents.stop();
}

#[test]
fn a_file_added_reaches_the_agent_with_the_prompt() {
    let script = "while read -r line; do printf '%s\\n' \"$line\" >> got; done\n";
    let mut fixture = Fixture::new(script);
    let project = fixture.dir.path().join("project");
    let path = project.join("a b.txt");
    fs::write(&path, "one\n").unwrap_or_else(|err| panic!("{err}"));
    let text = FileText::new(Rope::from_str("one\n"));
    fixture.editor.open_file(path, text, Place::Focused);
    fixture.command("agent_add");
    fixture.until("the trust question", Fixture::asked_trust);
    fixture.keys("y");
    fixture.until("the file is not added", |f| {
        f.editor
            .message()
            .is_some_and(|message| message.starts_with("added a b.txt"))
    });
    fixture.types_in_manual();
    fixture.send("Look.");
    fixture.until("nothing sent", |f| f.file("got").contains("Look."));
    assert!(
        fixture
            .file("got")
            .contains(r#"Look.\n\nThe user added these files:\n- \"a b.txt\""#)
    );
    fixture.agents.stop();
}

fn line(kind: &str, entry: &str, folder: &Path, content: &str) -> String {
    format!(
        r#"{{"type":"{kind}","entrypoint":"{entry}","cwd":"{}","message":{{"role":"{kind}","content":{content}}}}}"#,
        folder.display()
    )
}

const CALL: &str = r#"[{"type":"tool_use","id":"t","name":"Bash","input":{"command":"make"}}]"#;

impl Fixture {
    /// The agent's text of `session`.
    fn keep_text(&self, session: &str, lines: &[String]) {
        let project = self.dir.path().join("project");
        let name: String = project
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let folder = self.dir.path().join("claude/projects").join(name);
        fs::create_dir_all(&folder).unwrap_or_else(|err| panic!("{err}"));
        fs::write(folder.join(format!("{session}.jsonl")), lines.join("\n"))
            .unwrap_or_else(|err| panic!("{err}"));
    }

    /// The states and first prompts in the list of conversations, `n` of
    /// them.
    fn conversations(&mut self, n: usize) -> Vec<(String, String)> {
        self.command("agent_list");
        self.until("the list", |f| {
            f.editor.picker().is_some_and(|picker| picker.len() == n)
        });
        let Some(picker) = self.editor.picker() else {
            return Vec::new();
        };
        (0..n)
            .filter_map(|n| {
                let cells = &picker.row(n)?.0.cells;
                Some((cells[0].text.to_string(), cells[1].text.to_string()))
            })
            .collect()
    }
}

#[test]
fn a_command_that_outlived_glyph_shows_after_resuming() {
    let script = format!(
        "echo \"$@\" > args\nn=0\nwhile read -r line; do\nn=$((n + 1))\n{}\
         if [ $n = 2 ]; then\ncat <<'EOF'\n{}\nEOF\nelse\n{}{}fi\ndone\n",
        say(INIT),
        format_args!(
            r#"{{"type":"assistant","message":{{"id":"m","model":"m","role":"assistant","content":{CALL}}},"parent_tool_use_id":null}}"#
        ),
        say(&text("Done.")),
        say(DONE)
    );
    let mut fixture = Fixture::new(&script);
    let project = fixture.dir.path().join("project");
    git(&project, &["init", "-q"]);
    fs::write(project.join("args"), "").unwrap_or_else(|err| panic!("{err}"));
    fixture.open();
    fixture.until("the trust question", Fixture::asked_trust);
    fixture.keys("y");
    fixture.until("the prompt", |f| f.focused("prompt to Claude"));
    fixture.types_in_manual();
    fixture.send("go");
    fixture.until("the state", |f| f.saved == 2);
    fixture.send("build");
    fixture.until_said("- run `make`");
    fixture.restart();
    fs::write(project.join("late.txt"), "late\n").unwrap_or_else(|err| panic!("{err}"));
    let said = |kind, content: &str| line(kind, "sdk-cli", &project, content);
    fixture.keep_text(
        "s",
        &[
            said("user", r#""go""#),
            said("assistant", r#"[{"type":"text","text":"Done."}]"#),
            said("user", r#""build""#),
            said("assistant", CALL),
        ],
    );
    let closed = ("closed".to_owned(), "go".to_owned());
    assert_eq!(fixture.conversations(1), [closed]);
    fixture.keys("ret");
    fixture.until_said("- run `make` · may have run");
    fixture.until_said("late.txt");
    assert!(fixture.said().starts_with("> go\n\nDone.\n\n> build\n\n"));
    let listed = fixture.listed();
    assert!(listed.contains(&"late.txt".to_owned()), "{listed:?}");
    fixture.close_picker();
    fixture.types_in_manual();
    fixture.send("more");
    fixture.until("the prompt is not sent", |f| {
        f.file("args").contains("--resume s")
    });
    fixture.until("no answer", |f| f.said().matches("Done.").count() == 2);
    fixture.agents.stop();
}

#[test]
fn conversations_from_a_terminal_are_listed_and_others_left_out() {
    let mut fixture = Fixture::new("cat > /dev/null");
    let project = fixture.dir.path().join("project");
    let prompt = |entry, folder: &Path, text| line("user", entry, folder, text);
    fixture.keep_text("a1", &[prompt("cli", &project, r#""typed""#)]);
    fixture.keep_text("a2", &[prompt("sdk-cli", &project, r#""a script's""#)]);
    fixture.keep_text("a3", &[prompt("cli", Path::new("/else"), r#""elsewhere""#)]);
    fixture.keep_text("a4", &["nonsense".to_owned()]);
    let newer = fixture.dir.path().join("state/snapshots/1-1");
    fs::create_dir_all(&newer).unwrap_or_else(|err| panic!("{err}"));
    let record = newer.join("conversation.json");
    fs::write(&record, r#"{"version":99,"x":1}"#).unwrap_or_else(|err| panic!("{err}"));
    let typed = ("from a terminal".to_owned(), "typed".to_owned());
    assert_eq!(fixture.conversations(1), [typed]);
    fixture.keys("ret");
    fixture.until("the trust question", Fixture::asked_trust);
    fixture.keys("y");
    fixture.until_said("> typed");
    assert_eq!(
        fs::read_to_string(&record).unwrap_or_default(),
        r#"{"version":99,"x":1}"#
    );
    fixture.agents.stop();
}

#[test]
fn a_session_that_is_no_name_is_not_looked_for() {
    let texts = records::Texts::in_folder(Some(Path::new("/")));
    let records = Records::new(Store::new(None, Runner::new(Groups::default())));
    for session in ["../etc/passwd", "--help", "a b"] {
        let resumed = records
            .resume(&texts, Path::new("/w"), session, None)
            .unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(resumed.past, None, "{session}");
    }
}

#[test]
fn what_a_process_that_was_replaced_says_is_dropped() {
    let mut fixture = Fixture::answered("cat > /dev/null");
    let late = |run| AgentDone::Ended {
        conversation: 1,
        run,
        end: AgentEnd::Missing,
    };
    let run = fixture.agents.running[&1].run;
    let now = Instant::now();
    fixture
        .agents
        .finished(&mut fixture.editor, late(run + 1), now);
    assert!(!fixture.said().contains("not found"));
    fixture.agents.finished(&mut fixture.editor, late(run), now);
    assert!(fixture.said().contains("not found"));
    fixture.agents.stop();
}

impl Fixture {
    /// As `new`, with the accounts `one` in the default folder and `two` in
    /// another, and Glyph's environment naming a third folder.
    fn accounts(script: &str) -> Self {
        let mut fixture = Self::new(script);
        fixture.agents.folders.named = Some(fixture.config("third"));
        fixture.name_accounts(&["claude", "two"]);
        fixture
    }

    fn config(&self, folder: &str) -> PathBuf {
        let folder = self.dir.path().join(folder);
        fs::create_dir_all(&folder).unwrap_or_else(|err| panic!("{err}"));
        folder
    }

    /// Accounts named after their folders.
    fn name_accounts(&mut self, folders: &[&str]) {
        let named = folders
            .iter()
            .map(|folder| glyph_config::AgentAccount {
                name: (*folder).to_owned(),
                folder: self.config(folder),
            })
            .collect();
        self.editor.set_agent_accounts(glyph_editor::AgentAccounts {
            named,
            own: self.agents.folders.own().map(Path::to_path_buf),
            default: self.agents.folders.default.clone(),
            login: None,
        });
    }

    fn picks_account(&mut self, keys: &str) {
        self.until("the accounts", |f| f.editor.picker().is_some());
        self.keys(keys);
    }

    fn opens(&mut self, account_keys: Option<&str>) {
        self.open();
        if let Some(keys) = account_keys {
            self.picks_account(keys);
        }
        self.until("the prompt", |f| {
            f.asked_trust() || f.focused("prompt to Claude")
        });
        if self.asked_trust() {
            self.keys("y");
        }
        self.types_in_manual();
    }

    /// Waits for the prompt of a conversation without a first one.
    fn until_new_prompt(&mut self) {
        self.until("the new conversation", |f| {
            f.editor.focused_document().name() == "prompt to Claude"
        });
    }

    fn keep_text_in(&self, config: &str, session: &str, prompt: &str) -> PathBuf {
        let project = self.dir.path().join("project");
        let name: String = project
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let folder = self.config(config).join("projects").join(name);
        fs::create_dir_all(&folder).unwrap_or_else(|err| panic!("{err}"));
        let file = folder.join(format!("{session}.jsonl"));
        let text = line("user", "cli", &project, &format!("{prompt:?}"));
        fs::write(&file, text).unwrap_or_else(|err| panic!("{err}"));
        file
    }

    /// The first prompt, account and state of each row.
    fn rows_of_accounts(&mut self, n: usize) -> Vec<[String; 3]> {
        self.conversations(n);
        let Some(picker) = self.editor.picker() else {
            return Vec::new();
        };
        let mut rows: Vec<_> = (0..n)
            .filter_map(|n| {
                let cells = &picker.row(n)?.0.cells;
                Some([1, 2, 0].map(|cell: usize| cells[cell].text.to_string()))
            })
            .collect();
        rows.sort_unstable();
        rows
    }

    fn keep_record(&self, name: &str, session: &str, account: Option<&Path>) {
        let folder = self.dir.path().join("state/snapshots").join(name);
        fs::create_dir_all(&folder).unwrap_or_else(|err| panic!("{err}"));
        let account =
            account.map_or_default(|account| format!(r#""account":"{}","#, account.display()));
        let record = format!(
            r#"{{"version":1,"root":"{}","conversation":{{"session":"{session}","first":"{session}","used":5,{account}"review":{{"states":{{}},"first":null,"before":null,"after":null,"reviewed":null,"marked":[],"edits":[]}}}}}}"#,
            self.dir.path().join("project").display()
        );
        fs::write(folder.join("conversation.json"), record).unwrap_or_else(|err| panic!("{err}"));
    }
}

/// An agent that writes the variable down at its start and at each prompt.
fn telling() -> String {
    format!(
        "while read -r line; do\necho \"${{CLAUDE_CONFIG_DIR-none}}\" >> folders\n{}{}done\n",
        say(&text("Done.")),
        say(DONE)
    )
}

fn row_of(first: &str, account: &str, state: &str) -> [String; 3] {
    [first, account, state].map(str::to_owned)
}

#[test]
fn each_account_gets_its_folder_and_the_default_one_no_variable() {
    let mut fixture = Fixture::accounts(&telling());
    let two = fixture.config("two").display().to_string();
    fixture.opens(Some("ret"));
    fixture.send("hi");
    fixture.until_said("Done.");
    fixture.command("agent_account");
    fixture.picks_account("down ret");
    fixture.until_new_prompt();
    fixture.types_in_manual();
    fixture.send("hi");
    fixture.until("the second answer", |f| {
        f.file("folders") == format!("none\n{two}\n")
    });
    fixture.command("normal_mode");
    fixture.open();
    fixture.until_new_prompt();
    fixture.types_in_manual();
    fixture.send("hi");
    fixture.until("the last choice", |f| {
        f.file("folders") == format!("none\n{two}\n{two}\n")
    });
    fixture.agents.stop();
}

#[test]
fn only_the_agent_of_a_conversation_is_to_report_changes() {
    let tell = "echo \"${CLAUDE_CODE_BASH_EDIT_DIFF-none}\" >> reports\n";
    let mut fixture = Fixture::started(&format!("{tell}{}", telling()));
    fixture.send("hi");
    fixture.until("the variable", |f| f.file("reports") == "1\n");
    fixture.agents.stop();

    let mut fixture = Fixture::new(&format!("{tell}{TAKE}sleep 60"));
    fixture.command("agent_usage");
    fixture.until("the variable", |f| f.aside("reports") == "none\n");
    fixture.agents.stop();
}

#[test]
fn without_accounts_the_environment_of_glyph_is_passed_on() {
    let mut fixture = Fixture::new(&telling());
    let third = fixture.config("third");
    fixture.agents.folders.named = Some(third.clone());
    fixture.opens(None);
    fixture.send("hi");
    fixture.until("the folder", |f| {
        f.file("folders") == format!("{}\n", third.display())
    });
    assert!(!fixture.dir.path().join("state/accounts.json").exists());
    fixture.agents.stop();
}

#[test]
fn an_account_without_its_folder_starts_nothing() {
    let mut fixture = Fixture::accounts(&telling());
    let two = fixture.config("two");
    fs::remove_dir(&two).unwrap_or_else(|err| panic!("{err}"));
    fixture.open();
    fixture.picks_account("down ret");
    fixture.until("the message", |f| {
        f.editor
            .message()
            .is_some_and(|message| message.starts_with("the folder of the account does not exist"))
    });
    assert_eq!(fixture.editor.documents().count(), 1);

    fixture.opens(Some("ret"));
    let one = fixture.config("claude");
    fs::remove_dir_all(&one).unwrap_or_else(|err| panic!("{err}"));
    fixture.send("hi");
    fixture.until_said("claude did not start: the folder of the account does not exist");
    assert!(!one.exists() && !two.exists());
    assert_eq!(fixture.file("folders"), "");
    fixture.agents.stop();
}

#[test]
fn the_list_has_the_conversations_of_every_account() {
    let mut fixture = Fixture::accounts(&format!("echo \"$@\" > args\n{}", telling()));
    fixture.keep_text_in("claude", "a1", "at home");
    fixture.keep_text_in("two", "a2", "at work");
    let old = fixture.keep_text_in("claude", "a3", "copied");
    let time = SystemTime::now() - Duration::from_hours(1);
    fs::File::options()
        .write(true)
        .open(old)
        .and_then(|file| file.set_modified(time))
        .unwrap_or_else(|err| panic!("{err}"));
    fixture.keep_text_in("two", "a3", "copied");
    fixture.keep_text_in("gone", "a4", "in a terminal, removed");
    fixture.keep_text_in("two", "k1", "k1");
    fixture.keep_text_in("third", "k2", "k2");
    fixture.keep_text_in("gone", "k3", "k3");
    fixture.keep_text_in("two", "k4", "k4");
    let folder = |name: &str| fixture.dir.path().join(name);
    fixture.keep_record("1-1", "k1", None);
    fixture.keep_record("2-1", "k2", None);
    fixture.keep_record("3-1", "k3", Some(&folder("gone")));
    fixture.keep_record("4-1", "k4", Some(&folder("claude")));
    let label = |name: &str| {
        let label = folder(name).display().to_string();
        let cut: String = label.chars().take(24).collect();
        if cut == label {
            label
        } else {
            format!("{cut}…")
        }
    };
    let (gone, third) = (label("gone"), label("third"));
    let expected = [
        row_of("at home", "claude", "from a terminal"),
        row_of("at work", "two", "from a terminal"),
        row_of("copied", "two", "from a terminal"),
        row_of("k1", "two", "closed"),
        row_of("k2", &third, "closed"),
        row_of("k3", &gone, "closed"),
        row_of("k4", "claude", "cannot be resumed"),
    ];
    assert_eq!(fixture.rows_of_accounts(7), expected);
    let two = fixture.config("two").display().to_string();
    fixture.keys("esc");
    fixture.name_accounts(&["two"]);
    let only = fixture.rows_of_accounts(6);
    assert!(
        only.contains(&row_of("at work", "", "from a terminal")),
        "{only:?}"
    );
    assert!(only.contains(&row_of("k3", &gone, "closed")), "{only:?}");
    let at = (0..6)
        .find(|n| {
            let picker = fixture.editor.picker();
            picker
                .and_then(|picker| picker.row(*n))
                .is_some_and(|row| &*row.0.cells[1].text == "k1")
        })
        .unwrap_or_else(|| panic!("no k1"));
    for _ in 0..at {
        fixture.keys("down");
    }
    fixture.keys("ret");
    fixture.until("the trust question", Fixture::asked_trust);
    fixture.keys("y");
    fixture.until_said("> k1");
    fixture.types_in_manual();
    fixture.send("more");
    fixture.until("the prompt is not sent", |f| {
        f.file("folders") == format!("{two}\n")
    });
    assert!(fixture.file("args").contains("--resume k1"));
    fixture.agents.stop();
    let record = fixture
        .dir
        .path()
        .join("state/snapshots/1-1/conversation.json");
    let kept = fs::read_to_string(record).unwrap_or_default();
    assert!(kept.contains(&format!(r#""account":"{two}""#)), "{kept}");
}

const LOGIN: &str = r#"{"type":"control_response","response":{"subtype":"success","request_id":"glyph-login-limits","response":{"account":{"subscriptionType":"Claude Pro"}}}}"#;

/// An answer to the request for usage `id`.
fn usage(id: &str) -> String {
    format!(
        r#"{{"type":"control_response","response":{{"subtype":"success","request_id":"glyph-usage-{id}","response":{{"subscription_type":"pro","rate_limits_available":true,"rate_limits":{{"five_hour":{{"utilization":42,"resets_at":null}}}},"behaviors":{{"day":{{"behaviors":[{{"key":"long_context","pct":38}}]}}}}}}}}}}"#
    )
}

/// Reads the three questions into `got`, the arguments and the pid beside.
const TAKE: &str = "echo \"$@\" > args\necho $$ > pid\nfor n in 1 2 3; do read -r line; printf '%s\\n' \"$line\" >> got; done\n";

impl Fixture {
    fn page(&self) -> String {
        self.editor
            .documents()
            .find(|(_, doc)| doc.name() == "Claude usage")
            .map_or_default(|(_, doc)| doc.text().to_string())
    }

    /// What the agent that is only asked wrote to `name` in its folder.
    fn aside(&self, name: &str) -> String {
        let folder = self.dir.path().join("state/usage");
        fs::read_to_string(folder.join(name)).unwrap_or_default()
    }

    fn aside_pid(&mut self) -> i32 {
        self.until("the pid", |f| f.aside("pid").ends_with('\n'));
        self.aside("pid").trim_end().parse().unwrap_or_default()
    }

    fn until_nobody_is_asked(&mut self) {
        self.until("an agent is still asked", |f| {
            f.agents.asked.is_empty() && f.agents.ending.iter().all(Receiver::is_closed)
        });
    }
}

#[test]
fn an_agent_only_asked_gets_no_prompt_and_ends_with_its_answers() {
    let script = format!(
        "{TAKE}{}{}{}cat > /dev/null",
        say(LOGIN),
        say(&usage("limits")),
        say(&usage("causes"))
    );
    let mut fixture = Fixture::new(&script);
    fs::create_dir(fixture.dir.path().join("claude")).unwrap_or_else(|err| panic!("{err}"));
    fixture.command("agent_usage");
    let pid = fixture.aside_pid();
    fixture.until("the page", |f| {
        f.page().contains("42%") && f.page().contains("long conversations")
    });
    fixture.until_nobody_is_asked();
    assert!(!alive(pid));
    let asked = [
        glyph_agent::login("limits"),
        glyph_agent::usage("limits", false),
        glyph_agent::usage("causes", true),
    ];
    assert_eq!(fixture.aside("got").as_bytes(), asked.concat());
    let args = fixture.aside("args");
    assert!(
        args.ends_with("--safe-mode --no-session-persistence\n"),
        "{args}"
    );
    assert!(!fixture.asked_trust());
    assert_eq!(fixture.file("args"), "");
}

#[test]
fn an_agent_only_asked_ends_when_the_page_closes_and_when_glyph_quits() {
    let mut fixture = Fixture::new(&format!("{TAKE}sleep 60"));
    fixture.command("agent_usage");
    let pid = fixture.aside_pid();
    fixture.close();
    fixture.until_nobody_is_asked();
    assert!(!alive(pid));
    let folder = fixture.dir.path().join("state/usage/pid");
    fs::remove_file(folder).unwrap_or_else(|err| panic!("{err}"));
    fixture.command("agent_usage");
    let pid = fixture.aside_pid();
    assert!(alive(pid));
    fixture.agents.stop();
    assert!(!alive(pid));
}

#[test]
fn an_agent_only_asked_that_says_nothing_is_named_on_the_page() {
    let mut fixture = Fixture::new("echo broken >&2\nexit 3");
    fixture.command("agent_usage");
    fixture.until("the reason", |f| {
        let page = f.page();
        page.contains("exit status: 3, broken") || page.contains("cannot write to it")
    });
    fixture.until_nobody_is_asked();
    fixture.agents.program = fixture.dir.path().join("missing");
    fixture.keys("r");
    fixture.until("the reason", |f| f.page().contains("claude was not found"));
}

#[test]
fn an_agent_only_asked_uses_the_account() {
    let script = format!("echo \"${{CLAUDE_CONFIG_DIR-none}}\" >> folders\n{TAKE}sleep 60");
    let mut fixture = Fixture::accounts(&script);
    let two = fixture.config("two").display().to_string();
    fixture.command("agent_usage");
    fixture.until("the folders", |f| f.aside("folders").lines().count() == 2);
    let folders = fixture.aside("folders");
    let mut folders: Vec<&str> = folders.lines().collect();
    folders.sort_unstable();
    let mut expected = ["none", two.as_str()];
    expected.sort_unstable();
    assert_eq!(folders, expected);
    fixture.agents.stop();
}

#[test]
fn asking_an_agent_that_rests_does_not_keep_it_from_ending() {
    let mut fixture = Fixture::answered("while read -r line; do echo \"$line\" >> got; done");
    fixture.asks = true;
    fixture.command("agent_usage");
    fixture.until("the questions", |f| {
        f.file("got").contains("get_usage") && f.file("got").contains("get_context_usage")
    });
    fixture.agents.stop();
    assert!(!fixture.file("got").contains("interrupt"));
}

#[test]
fn a_rule_of_the_conversation_is_given_to_its_next_process() {
    let script = format!(
        "echo \"$@\" > args\nread -r line\n{}{}read -r line\necho \"$line\" > got\n{}exit 3\n",
        say(INIT),
        say(concat!(
            r#"{"type":"control_request","request_id":"r","request":{"subtype":"can_use_tool","#,
            r#""tool_name":"Bash","tool_use_id":"t","input":{"command":"mkdir blue"},"#,
            r#""permission_suggestions":[{"type":"addRules","rules":[{"toolName":"Bash","#,
            r#""ruleContent":"mkdir blue *"}],"behavior":"allow","destination":"localSettings"}]}}"#
        )),
        say(DONE)
    );
    let mut fixture = Fixture::started(&script);
    fixture.send("hi");
    fixture.until_said("mkdir blue");
    assert!(!fixture.file("args").contains("--allowedTools"));
    fixture.answer("a");
    fixture.answer("y");
    fixture.until_said("Claude ended");
    assert!(fixture.file("got").contains(r#""destination":"session""#));
    fixture.send("more");
    fixture.until("the rule is not given", |f| {
        f.file("args").contains("--allowedTools=Bash(mkdir blue *)")
    });
    fixture.agents.stop();
}

#[test]
fn an_agent_only_asked_for_its_commands_has_no_turn_to_end() {
    let mut fixture = Fixture::started("cat > got");
    fixture.asks = true;
    fixture
        .editor
        .insert_text("/", Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    fixture.until("the question", |f| !f.file("got").is_empty());
    fixture.close();
    fixture.until_gone();
    assert_eq!(fixture.file("got").as_bytes(), glyph_agent::commands("1"));
}

#[test]
fn the_closed_ones_of_all_projects_are_found_with_their_accounts() {
    let fixture = Fixture::accounts("cat > /dev/null");
    let two = fixture.config("two");
    fixture.keep_text_in("claude", "a", "a");
    fixture.keep_text_in("two", "b", "b");
    fixture.keep_record("1-1", "a", None);
    fixture.keep_record("1-2", "b", Some(&two));
    fixture.keep_record("1-3", "gone", None);
    fixture.keep_record("1-4", "far", None);
    let states = fixture.dir.path().join("state/snapshots");
    let far = states.join("1-4/conversation.json");
    let record = fs::read_to_string(&far).unwrap_or_else(|err| panic!("{err}"));
    let root = fixture.dir.path().join("project").display().to_string();
    let record = record
        .replace(&root, "/far")
        .replace("\"used\":5", "\"used\":9");
    fs::write(&far, record).unwrap_or_else(|err| panic!("{err}"));
    fs::create_dir_all(states.join("1-5")).unwrap_or_else(|err| panic!("{err}"));
    fs::write(
        states.join("1-5/conversation.json"),
        r#"{"version":99,"x":1}"#,
    )
    .unwrap_or_else(|err| panic!("{err}"));
    let claude = fixture.config("claude");
    let accounts = [claude.clone(), two.clone()];
    let closed = records::list_all(Some(&states), &fixture.agents.folders, &accounts);
    assert_eq!(closed[0].root, Path::new("/far"));
    let mut found: Vec<_> = closed
        .into_iter()
        .map(|closed| closed.found)
        .map(|found| (found.session, found.account, found.resumable))
        .collect();
    found.sort_unstable();
    assert_eq!(
        found,
        [
            ("a".to_owned(), Some(claude), true),
            ("b".to_owned(), Some(two), true),
            ("far".to_owned(), None, false),
            ("gone".to_owned(), None, false),
        ]
    );
}
