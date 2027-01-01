use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::*;
use crate::test_dir::TestDir;

const LIMIT: Duration = Duration::from_secs(20);

/// A process that runs until it is killed.
struct Sleeper(Child);

impl Sleeper {
    fn new() -> Self {
        #[expect(clippy::disallowed_methods, reason = "a fixed program")]
        let mut command = Command::new("sleep");
        let child = command.arg("600").stdin(Stdio::null()).spawn();
        Self(child.unwrap_or_else(|err| panic!("{err}")))
    }

    fn pid(&self) -> i32 {
        i32::try_from(self.0.id()).unwrap_or_default()
    }

    fn started(&self) -> u64 {
        let stat = fs::read_to_string(format!("/proc/{}/stat", self.0.id()));
        let stat = stat.unwrap_or_else(|err| panic!("{err}"));
        let fields = stat.rsplit_once(')').map_or("", |(_, fields)| fields);
        let started = fields.split_ascii_whitespace().nth(19);
        started.and_then(|field| field.parse().ok()).unwrap_or(0)
    }

    fn end(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        self.end();
    }
}

struct Page {
    dir: TestDir,
    editor: Editor,
    workers: Workers<AgentDone>,
    terminals: Terminals,
}

impl Page {
    fn new() -> Self {
        let mut editor = Editor::with_builtin_commands();
        editor.set_directories("/w/here".into(), "/w/here".into());
        editor
            .run(
                "agent_dashboard",
                glyph_editor::Invocation::new(Instant::now()),
            )
            .unwrap_or_else(|err| panic!("{err}"));
        editor.take_requests();
        Self {
            dir: TestDir::new("terminals"),
            editor,
            workers: Workers::new(2, Arc::new(|| {})).unwrap_or_else(|err| panic!("{err}")),
            terminals: Terminals::default(),
        }
    }

    fn account(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn watch(&mut self) {
        let folders = ConfigFolders {
            named: None,
            default: Some(self.account("own")),
        };
        let accounts = vec![self.account("work")];
        self.terminals.watch(&self.workers, folders, accounts);
    }

    fn files(&self, account: &str) -> PathBuf {
        let files = self.account(account).join(FOLDER);
        fs::create_dir_all(&files).unwrap_or_else(|err| panic!("{err}"));
        files
    }

    /// The file of the process as Claude Code writes it.
    fn says(&self, account: &str, of: &Sleeper, started: u64, status: &str) {
        let pid = of.pid();
        let text = format!(
            r#"{{"pid":{pid},"procStart":"{started}","sessionId":"s{pid}","cwd":"{}","status":"{status}","entrypoint":"cli"}}"#,
            self.dir.path().display()
        );
        fs::write(self.files(account).join(format!("{pid}.json")), text)
            .unwrap_or_else(|err| panic!("{err}"));
    }

    fn step(&mut self) {
        for done in self.workers.take() {
            if let AgentDone::Terminal(done) = done {
                self.terminals
                    .finished(&mut self.editor, &self.workers, done);
            }
        }
        self.editor.take_requests();
    }

    #[track_caller]
    fn until(&mut self, what: &str, done: impl Fn(&str) -> bool) {
        let until = Instant::now() + LIMIT;
        while !done(&self.text()) {
            assert!(Instant::now() < until, "{what}: {}", self.text());
            self.step();
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn text(&self) -> String {
        self.editor.focused_document().text().to_string()
    }

    /// Those one look finds.
    fn look(&self) -> Vec<i32> {
        let look = Look {
            accounts: vec![self.account("work"), self.account("own")],
            folders: ConfigFolders::default(),
            seen: Arc::default(),
        };
        let (running, ends) = look.find();
        assert_eq!(running.len(), ends.len());
        running.iter().map(|one| one.process).collect()
    }
}

#[test]
fn only_processes_that_still_run_are_found() {
    let page = Page::new();
    let (runs, other) = (Sleeper::new(), Sleeper::new());
    let mut gone = Sleeper::new();
    page.says("own", &runs, runs.started(), "idle");
    page.says("work", &runs, runs.started(), "idle");
    page.says("own", &other, other.started() + 1, "idle");
    page.says("own", &gone, gone.started(), "idle");
    gone.end();
    let files = page.files("own");
    fs::write(files.join("half.json"), r#"{"pid":1,"#).unwrap_or_else(|err| panic!("{err}"));
    fs::write(files.join("1.abc.key"), "secret").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(page.look(), [runs.pid()]);
}

#[test]
fn a_process_of_another_namespace_is_left_out() {
    let page = Page::new();
    let runs = Sleeper::new();
    page.says("own", &runs, runs.started(), "idle");
    let file = page.files("own").join(format!("{}.json", runs.pid()));
    let text = fs::read_to_string(&file).unwrap_or_default();
    let own = fs::read_link("/proc/self/ns/pid").unwrap_or_default();
    for (namespace, found) in [(own.display().to_string(), 1), ("pid:[1]".to_owned(), 0)] {
        let domain = format!(r#"{{"pidDomain":"linux:x:{namespace}","#);
        fs::write(&file, text.replacen('{', &domain, 1)).unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(page.look().len(), found, "{namespace}");
    }
}

#[test]
fn a_file_that_cannot_be_read_is_told_once() {
    let page = Page::new();
    let file = page.files("own").join("1.json");
    fs::write(&file, "nonsense").unwrap_or_else(|err| panic!("{err}"));
    let look = Look {
        accounts: vec![page.account("own")],
        folders: ConfigFolders::default(),
        seen: Arc::default(),
    };
    let told = || {
        look.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .told
    };
    assert!(!told());
    assert_eq!(look.find().0, []);
    assert!(told());
    assert_eq!(look.find().0, []);
}

#[test]
fn one_that_starts_works_and_is_killed_comes_changes_and_goes() {
    let mut page = Page::new();
    page.files("own");
    page.watch();
    let mut runs = Sleeper::new();
    page.says("own", &runs, runs.started(), "idle");
    page.until("it is there", |text| text.contains("● rests"));
    page.says("own", &runs, runs.started(), "busy");
    page.until("it works", |text| text.contains("● works"));
    runs.end();
    page.until("it is gone", |text| !text.contains('●'));
}

#[test]
fn the_first_one_of_an_account_is_seen_too() {
    let mut page = Page::new();
    fs::create_dir_all(page.account("work")).unwrap_or_else(|err| panic!("{err}"));
    page.watch();
    page.until("the first look", |text| text.starts_with("Claude"));
    page.step();
    let runs = Sleeper::new();
    page.says("work", &runs, runs.started(), "new");
    page.until("it is there", |text| text.contains("● runs"));
    page.says("work", &runs, runs.started(), "busy");
    page.until("it is still followed", |text| text.contains("● works"));
}

#[test]
fn the_first_prompt_is_read_and_remembered() {
    let page = Page::new();
    let runs = Sleeper::new();
    page.says("own", &runs, runs.started(), "idle");
    let look = Look {
        accounts: vec![page.account("own")],
        folders: ConfigFolders::default(),
        seen: Arc::default(),
    };
    let first = || look.find().0[0].first.clone();
    assert_eq!(first(), None);
    let texts = page.account("own").join("projects/any");
    fs::create_dir_all(&texts).unwrap_or_else(|err| panic!("{err}"));
    let text = texts.join(format!("s{}.jsonl", runs.pid()));
    let line = r#"{"type":"user","entrypoint":"cli","cwd":"/else","message":{"role":"user","content":"fix it"}}"#;
    fs::write(&text, line).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(first().as_deref(), Some("fix it"));
    fs::remove_file(&text).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(first().as_deref(), Some("fix it"));
}
