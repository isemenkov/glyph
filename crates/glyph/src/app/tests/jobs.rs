//! Shell commands, language servers, agents, the clipboard and links, with
//! scripts in place of the programs.

use std::sync::{Arc, mpsc};
use std::time::Duration;
use std::{fs, thread};

use glyph_editor::{PromptKind, Request, UiRequest};

use super::harness::{Bench, Setup, write};
use crate::clipboard::Clipboard;
use crate::clipboard::fake::{App as OtherApp, Compositor, Serve};
use crate::outcome::{Outcome, UiOutcome};

fn open_url(bench: &mut Bench, url: &str) {
    bench.app.editor.request(Request::Ui(UiRequest::OpenUrl {
        url: url.to_owned(),
    }));
    bench.app.requests();
}

#[test]
fn a_selection_goes_through_a_shell_command() {
    let mut bench = Bench::with_file();
    bench.keys("% |");
    bench.text("tr a-z A-Z");
    bench.keys("ret");
    bench.until("the output", |bench| {
        bench.doc_text() == "ONE\nTWO\nTHREE\n"
    });
}

#[test]
fn a_shell_command_that_fails_changes_nothing() {
    let mut bench = Bench::with_file();
    bench.keys("% |");
    bench.text("echo broken >&2; exit 3");
    bench.keys("ret");
    bench.until_message("broken");
    assert_eq!(bench.doc_text(), "one\ntwo\nthree\n");
}

#[test]
fn a_shell_command_is_stopped_by_a_key_and_by_the_quit() {
    let mut bench = Bench::with_file();
    for _ in 0..2 {
        bench.keys("!");
        bench.text("sleep 60");
        bench.keys("ret");
        bench.until("the command runs", |bench| {
            !bench.app.shell.running.is_empty()
        });
        bench.keys("esc");
        assert_eq!(bench.message(), "stopped");
    }
    bench.keys("!");
    bench.text("sleep 60");
    bench.keys("ret");
    bench.command("quit!");
    bench.until("the exit", |bench| bench.desktop.exited);
    let (ended, _) = bench.finish();
    assert_eq!(ended, Ok(()));
}

const SERVER: &str = r#"
send() { printf 'Content-Length: %d\r\n\r\n%s' "${#1}" "$1"; }
recv() {
  len=0
  while IFS= read -r line; do
    line=$(printf '%s' "$line" | tr -d '\r')
    [ -z "$line" ] && break
    case "$line" in Content-Length:*) len=${line#Content-Length: } ;; esac
  done
  [ "$len" -gt 0 ] || return 1
  body=$(dd bs=1 count="$len" 2>/dev/null)
}
echo start >> "$here/starts"
send '{"jsonrpc":"2.0","id":1,"result":{"capabilities":{"textDocumentSync":2,"hoverProvider":true}}}'
while recv; do
  id=$(printf '%s' "$body" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$body" in
    *'"initialize"'*) ;;
    *textDocument/hover*) send '{"jsonrpc":"2.0","id":'"$id"',"result":{"contents":"about it"}}' ;;
    *'"shutdown"'*) send '{"jsonrpc":"2.0","id":'"$id"',"result":null}' ;;
    *'"exit"'*) exit 0 ;;
  esac
done
"#;

fn with_server(script: &str) -> Bench {
    let setup = Setup::new()
        .program("server", script)
        .write("m.rs", "fn first() {}\n")
        .file("m.rs");
    let server = setup.path("bin/server");
    write(
        &setup.path("config/glyph/languages.toml"),
        &format!(
            "[[language]]\nname = \"rust\"\ngrammar = \"rust\"\nfile-types = [\"rs\"]\nroots = []\n[language.language-server]\ncommand = {server:?}\nargs = []\n"
        ),
    );
    setup.opened("m.rs")
}

#[test]
fn a_language_server_answers_restarts_and_ends_with_the_quit() {
    let mut bench = with_server(SERVER);
    bench.until("the start", |bench| bench.written("starts") == "start\n");
    bench.until("the answer", |bench| {
        bench.app.editor.popups().is_open() || { bench.app.editor.message().is_none() }
    });
    for _ in 0..500 {
        bench.keys("space k");
        if bench.message() != "server is starting" {
            break;
        }
        thread::sleep(Duration::from_millis(10));
        bench.take();
    }
    bench.until("the hover", |bench| bench.app.editor.popups().is_open());
    bench.keys("esc");
    bench.command("lsp-restart");
    bench.until("the second start", |bench| {
        bench.written("starts") == "start\nstart\n"
    });
    bench.command("quit!");
    bench.until("the exit", |bench| bench.desktop.exited);
    let (ended, _) = bench.finish();
    assert_eq!(ended, Ok(()));
}

#[test]
fn a_language_server_that_dies_is_told() {
    let mut bench = with_server("echo no license >&2; exit 4\n");
    bench.until("the failure", |bench| !bench.message().is_empty());
    assert!(bench.message().contains("server"), "{}", bench.message());
}

#[test]
fn an_agent_answers_in_the_folder_trusted() {
    let init = r#"{"type":"system","subtype":"init","cwd":"/w","session_id":"s","model":"m","permissionMode":"default","claude_code_version":"2.1.358"}"#;
    let text = r#"{"type":"assistant","message":{"id":"m","model":"m","role":"assistant","content":[{"type":"text","text":"Hello."}]},"parent_tool_use_id":null}"#;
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
    bench.until("the answer", |bench| {
        bench
            .app
            .editor
            .documents()
            .any(|(_, doc)| doc.text().to_string().contains("Hello."))
    });
    bench.keys("esc");
    bench.command("quit-all!");
    bench.until("the exit", |bench| bench.desktop.exited);
    let (ended, _) = bench.finish();
    assert_eq!(ended, Ok(()));
}

fn beside(compositor: &Compositor) -> Bench {
    let mut bench = Setup::new().file("a.txt").start_with(|spawner| {
        Clipboard::connect(compositor.connect(), Arc::new(spawner.clone()))
            .unwrap_or_else(|err| panic!("{err}"))
    });
    bench.until("the file", |bench| bench.doc_text() == "one\ntwo\nthree\n");
    bench
}

#[test]
fn text_is_copied_to_another_app() {
    let compositor = Compositor::start(true);
    let mut other = OtherApp::connect(&compositor);
    let mut bench = beside(&compositor);
    bench.keys("x space y");
    bench.until("the offer", |bench| bench.app.ui.clipboard.available());
    assert_eq!(other.paste(false, "text/plain"), "one\n");
}

#[test]
fn text_of_another_app_is_pasted_until_the_compositor_goes() {
    let compositor = Compositor::start(true);
    let mut other = OtherApp::connect(&compositor);
    other.copy(
        false,
        &["text/plain"],
        Serve::Text("from the app\n".to_owned()),
    );
    let (stop, stopped) = mpsc::channel::<()>();
    let serving = thread::spawn(move || {
        while stopped.try_recv() == Err(mpsc::TryRecvError::Empty) {
            other.roundtrip();
            thread::sleep(Duration::from_millis(5));
        }
    });
    let mut bench = beside(&compositor);
    bench.keys("x space p");
    bench.until("the paste", |bench| {
        bench.doc_text() == "one\nfrom the app\ntwo\nthree\n"
    });
    stop.send(()).unwrap_or_else(|err| panic!("{err}"));
    serving.join().unwrap_or_else(|_| panic!("the other app"));
    drop(compositor);
    bench.until("the lost clipboard", |bench| {
        !bench.app.ui.clipboard.available()
    });
}

#[test]
fn a_paste_nobody_answers_is_given_up() {
    let compositor = Compositor::start(true);
    let mut other = OtherApp::connect(&compositor);
    other.copy(false, &["text/plain"], Serve::Silent);
    let mut bench = beside(&compositor);
    bench.keys("space p");
    assert!(bench.app.ui.paste_deadline.is_some());
    bench.until("the end of the wait", |bench| {
        bench.app.ui.paste_deadline.is_none()
    });
    assert_ne!(bench.message(), "");
    assert_eq!(bench.doc_text(), "one\ntwo\nthree\n");
}

#[test]
fn a_link_is_handed_to_the_opener() {
    let mut bench = Setup::new()
        .program("xdg-open", "echo \"$1\" > \"$here/opened\"\n")
        .file("a.txt")
        .opened("a.txt");
    open_url(&mut bench, "https://example.org/a");
    bench.until("the link", |bench| {
        bench.written("opened") == "https://example.org/a\n"
    });
}

#[test]
fn a_link_without_an_opener_is_told() {
    let mut bench = Bench::with_file();
    open_url(&mut bench, "https://example.org/a");
    bench.until_message("xdg-open");
}

#[test]
fn the_place_of_the_cursor_is_copied() {
    let mut bench = Bench::with_file();
    bench.keys("j space Y");
    bench.until_message("copied a.txt:2");
}

#[test]
fn the_log_is_opened() {
    let mut bench = Bench::with_file();
    let log = bench.app.ui.log.clone().unwrap_or_default();
    write(&log, "a line\n");
    bench.command("log");
    bench.until("the log", |bench| bench.doc_text() == "a line\n");
    fs::remove_file(log).unwrap_or_else(|err| panic!("{err}"));
}

#[test]
fn fonts_that_do_not_load_end_the_app_with_the_reason() {
    let mut bench = Bench::with_file();
    bench
        .app
        .workers
        .spawner()
        .deliver(Outcome::Ui(UiOutcome::Fonts(Err("no fonts".to_owned()))));
    bench.until("the exit", |bench| bench.desktop.exited);
    let (ended, _) = bench.finish();
    assert_eq!(ended, Err("cannot load fonts: no fonts".to_owned()));
}
