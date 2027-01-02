use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::net::UnixListener;
use std::thread::{self, JoinHandle};

use super::*;
use crate::instance::{Arrival, Claim, Listening};
use crate::test_dir::TestDir;

const LIMIT: Duration = Duration::from_secs(20);
const NAME: &str = "00000000000000aa";

fn workers() -> Workers<AgentDone> {
    Workers::new(2, Arc::new(|| {})).unwrap_or_else(|err| panic!("{err}"))
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + LIMIT;
    while !done() {
        assert!(Instant::now() < until, "{what}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// An editor with the page open, which follows what has a socket in its
/// dir.
struct Page {
    dir: TestDir,
    editor: Editor,
    workers: Workers<AgentDone>,
    peers: Peers,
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
        Self {
            dir: TestDir::new("peers"),
            editor,
            workers: workers(),
            peers: Peers::default(),
        }
    }

    fn watching() -> Self {
        let mut page = Self::new();
        page.watch();
        page
    }

    fn watch(&mut self) {
        self.peers
            .watch(&self.workers, self.dir.path().to_path_buf());
    }

    fn socket(&self, name: &str) -> PathBuf {
        instance::socket_of(self.dir.path(), name)
    }

    fn step(&mut self) {
        for done in self.workers.take() {
            if let AgentDone::Peer(done) = done {
                self.peers
                    .finished(&mut self.editor, &self.workers, None, done);
            }
        }
        self.editor.take_requests();
    }

    fn text(&self) -> String {
        self.editor.focused_document().text().to_string()
    }

    fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        wait(what, || {
            self.step();
            done(self)
        });
    }

    fn until_shown(&mut self, part: &str) {
        self.until(part, |page| page.text().contains(part));
    }
}

/// An editor that answers each connection with what `says` writes, and keeps
/// it until the other end lets go.
fn fake(path: &Path, connections: usize, says: fn(usize) -> Vec<u8>) -> JoinHandle<()> {
    let listener = UnixListener::bind(path).unwrap_or_else(|err| panic!("{err}"));
    thread::spawn(move || {
        for connection in 0..connections {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().unwrap_or_else(|e| panic!("{e}")));
            let mut asked = String::new();
            reader.read_line(&mut asked).ok();
            assert_eq!(asked, "{\"ask\":\"watch\",\"version\":1}\n");
            stream.write_all(&says(connection)).ok();
            if connection + 1 == connections {
                reader.read_to_end(&mut Vec::new()).ok();
            }
        }
    })
}

fn line(project: &str) -> String {
    let report = AgentReport {
        project: project.to_owned(),
        ..AgentReport::default()
    };
    serde_json::to_string(&report).unwrap_or_else(|err| panic!("{err}"))
}

const YES: &str = "{\"ok\":true}\n";

#[test]
fn an_editor_is_followed_until_the_page_lets_go() {
    let mut page = Page::new();
    let other = fake(&page.socket(NAME), 1, |_| {
        format!("{YES}{}\n{}\n", line("old-name"), line("far-away")).into_bytes()
    });
    page.watch();
    page.until_shown("far-away");
    assert!(!page.text().contains("old-name"));
    page.peers.leave();
    other.join().unwrap_or_else(|_| panic!("the other editor"));
}

#[test]
fn an_editor_that_starts_and_ends_comes_and_goes() {
    let mut page = Page::watching();
    page.until("the first look", |page| page.peers.looking.is_some());
    let path = page.socket(NAME);
    fake(&path, 1, |_| {
        format!("{YES}{}\n", line("far-away")).into_bytes()
    });
    page.until_shown("far-away");
    fs::remove_file(&path).unwrap_or_else(|err| panic!("{err}"));
    page.until("it is gone", |page| !page.text().contains("far-away"));
    assert!(page.peers.followed.is_empty());
}

#[test]
fn an_editor_killed_leaves_the_page_though_its_socket_stays() {
    let mut page = Page::new();
    let path = page.socket(NAME);
    let listener = UnixListener::bind(&path).unwrap_or_else(|err| panic!("{err}"));
    page.watch();
    page.until("it is followed", |page| !page.peers.followed.is_empty());
    let (mut stream, _) = listener.accept().unwrap_or_else(|err| panic!("{err}"));
    let said = format!("{YES}{}\n", line("far-away"));
    stream
        .write_all(said.as_bytes())
        .unwrap_or_else(|err| panic!("{err}"));
    page.until_shown("far-away");
    drop(listener);
    drop(stream);
    page.until("it is gone", |page| !page.text().contains("far-away"));
    page.until("it is let go", |page| page.peers.followed.is_empty());
    assert!(path.exists());
}

#[test]
fn a_stale_socket_shows_nothing() {
    let mut page = Page::new();
    drop(UnixListener::bind(page.socket(NAME)).unwrap_or_else(|err| panic!("{err}")));
    fake(&page.socket("00000000000000bb"), 1, |_| {
        format!("{YES}{}\n", line("far-away")).into_bytes()
    });
    page.watch();
    page.until("only the other is followed", |page| {
        page.text().contains("far-away") && page.peers.followed.len() == 1
    });
    assert!(page.peers.refused.is_empty());
}

#[test]
fn an_editor_that_stops_halfway_is_asked_again() {
    let mut page = Page::new();
    let other = fake(&page.socket(NAME), 2, |connection| {
        let line = line("far-away");
        match connection {
            0 => format!("{YES}{}", &line[..9]).into_bytes(),
            _ => format!("{YES}{line}\n").into_bytes(),
        }
    });
    page.watch();
    page.until_shown("far-away");
    drop(page);
    other.join().unwrap_or_else(|_| panic!("the other editor"));
}

#[test]
fn an_editor_that_says_what_is_not_known_is_left_out() {
    for says in [
        (|_| b"{\"ok\":false,\"error\":\"no\"}\n".to_vec()) as fn(usize) -> Vec<u8>,
        |_| format!("{YES}not a report\n").into_bytes(),
        |_| [YES.as_bytes(), &vec![b'x'; (1 << 20) + 2]].concat(),
    ] {
        let mut page = Page::new();
        fake(&page.socket(NAME), 1, says);
        page.watch();
        page.until("it is refused", |page| page.peers.refused.contains(NAME));
        assert!(page.peers.followed.is_empty());
    }
}

#[test]
fn lines_are_read_however_they_come() {
    smol::block_on(async {
        let (ours, theirs) = UnixStream::pair().unwrap_or_else(|err| panic!("{err}"));
        let ours = Async::new(ours).unwrap_or_else(|err| panic!("{err}"));
        let mut reader = smol::io::BufReader::with_capacity(4, &ours);
        let mut theirs = theirs;
        theirs
            .write_all(b"first line\n\nhalf")
            .unwrap_or_else(|err| panic!("{err}"));
        let mut line = Vec::new();
        for expected in ["first line", ""] {
            read_line(&mut reader, &mut line)
                .await
                .unwrap_or_else(|err| panic!("{err}"));
            assert_eq!(line, expected.as_bytes());
        }
        let started = Instant::now();
        let stopped = read_line(&mut reader, &mut line).await;
        assert!(stopped.is_err_and(|err| err.kind() == io::ErrorKind::TimedOut));
        assert!(started.elapsed() >= ANSWER);
    });
}

fn listening(dir: &TestDir) -> (Listening, std::sync::mpsc::Receiver<Arrival>) {
    let claim = instance::claim(Some(dir.path()), Path::new("/w/far"), &[], None);
    let Claim::Own(listening) = claim else {
        panic!("{claim:?}");
    };
    let (sent, got) = std::sync::mpsc::channel();
    listening.deliver(move |arrival| {
        sent.send(arrival).ok();
    });
    (listening, got)
}

fn far() -> Editor {
    let mut editor = Editor::with_builtin_commands();
    editor.set_directories("/w/far".into(), "/w/far".into());
    editor
}

#[test]
fn two_editors_show_each_other_what_they_say() {
    let run = TestDir::new("peers-run");
    let (_listening, got) = listening(&run);
    let mut editor = far();
    let workers = workers();
    let mut watchers = Watchers::default();
    let mut page = Page::new();
    page.peers.watch(&page.workers, run.path().join("glyph"));
    page.until("it is followed", |page| !page.peers.followed.is_empty());
    let arrival = got.recv_timeout(LIMIT);
    let Ok(Arrival::Watch(stream)) = arrival else {
        panic!("{arrival:?}");
    };
    watchers.add(&workers, stream);
    watchers.tell(&mut editor, Instant::now());
    page.until_shown("far  no conversation");
    editor
        .run("agent_new", glyph_editor::Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
    editor.agent_trust(Path::new("/w/far"), false);
    watchers.tell(&mut editor, Instant::now());
    page.until_shown("needs you");
    watchers.clear();
    page.until("it is gone", |page| !page.text().contains("needs you"));
}

#[test]
fn no_report_is_made_when_nobody_follows() {
    let workers = workers();
    let mut editor = far();
    let mut watchers = Watchers::default();
    watchers.tell(&mut editor, Instant::now());
    assert_eq!(watchers.told, None);
    let (ours, theirs) = UnixStream::pair().unwrap_or_else(|err| panic!("{err}"));
    watchers.add(&workers, ours);
    watchers.tell(&mut editor, Instant::now());
    assert!(watchers.told.is_some());
    drop(theirs);
    wait("it is let go", || {
        watchers.tell(&mut editor, Instant::now());
        watchers.newest.is_empty()
    });
    assert_eq!(watchers.told, None);
}

#[test]
fn a_peer_that_stops_reading_is_let_go() {
    let (ours, theirs) = UnixStream::pair().unwrap_or_else(|err| panic!("{err}"));
    let (newest, reports) = channel::bounded(1);
    let long: Arc<[u8]> = vec![b'x'; 8 << 20].into();
    newest
        .force_send(long)
        .unwrap_or_else(|err| panic!("{err}"));
    let sent = smol::block_on(send(ours, reports));
    assert!(sent.is_err_and(|err| err.kind() == io::ErrorKind::TimedOut));
    assert!(newest.is_closed());
    drop(theirs);
}

#[test]
fn only_the_newest_report_is_sent_and_not_too_often() {
    let (ours, theirs) = UnixStream::pair().unwrap_or_else(|err| panic!("{err}"));
    let (newest, reports) = channel::bounded(1);
    let sending = thread::spawn(move || smol::block_on(send(ours, reports)));
    let mut reader = BufReader::new(theirs);
    let mut said = String::new();
    let say = |text: &str| {
        let line: Arc<[u8]> = text.as_bytes().into();
        newest.force_send(line).ok();
    };
    say("1\n");
    reader.read_line(&mut said).ok();
    let first = Instant::now();
    for text in ["2\n", "3\n", "4\n"] {
        say(text);
    }
    reader.read_line(&mut said).ok();
    assert_eq!(said, "1\n4\n");
    assert!(first.elapsed() >= PACE / 2);
    drop(newest);
    assert!(sending.join().is_ok_and(|sent| sent.is_ok()));
}

#[test]
fn editors_asked_once_answer_or_are_counted() {
    let dir = TestDir::new("peers-once");
    let socket = |name: &str| instance::socket_of(dir.path(), name);
    let names = [
        NAME,
        "00000000000000bb",
        "00000000000000cc",
        "00000000000000dd",
    ];
    let answers = fake(&socket(names[0]), 1, |_| {
        format!("{YES}{}\n", line("far-away")).into_bytes()
    });
    let _silent = UnixListener::bind(socket(names[1])).unwrap_or_else(|err| panic!("{err}"));
    drop(UnixListener::bind(socket(names[2])).unwrap_or_else(|err| panic!("{err}")));
    fake(&socket(names[3]), 1, |_| {
        b"{\"ok\":false,\"error\":\"no\"}\n".to_vec()
    });
    let workers = workers();
    let started = Instant::now();
    find_waiting(&workers, 5, dir.path().to_path_buf(), None).unwrap_or_else(|err| panic!("{err}"));
    let mut said = Vec::new();
    wait("the answers", || {
        said.extend(workers.take());
        !said.is_empty()
    });
    let took = started.elapsed();
    let [
        AgentDone::Peer(PeerDone::Said {
            ask: 5,
            reports,
            silent: 2,
        }),
    ] = &said[..]
    else {
        panic!("{said:?}");
    };
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].0, NAME);
    assert_eq!(reports[0].1.project, "far-away");
    assert!(took >= AT_ONCE, "{took:?}");
    answers.join().unwrap_or_else(|_| panic!("the editor"));
}

#[test]
fn the_editor_that_asks_is_not_asked() {
    let dir = TestDir::new("peers-own");
    let _own = UnixListener::bind(instance::socket_of(dir.path(), NAME))
        .unwrap_or_else(|err| panic!("{err}"));
    let workers = workers();
    find_waiting(&workers, 5, dir.path().to_path_buf(), Some(NAME.to_owned()))
        .unwrap_or_else(|err| panic!("{err}"));
    let mut said = Vec::new();
    wait("the answer", || {
        said.extend(workers.take());
        !said.is_empty()
    });
    assert!(
        matches!(&said[..], [AgentDone::Peer(PeerDone::Said { reports, silent: 0, .. })] if reports.is_empty()),
        "{said:?}"
    );
}
