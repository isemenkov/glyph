use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Barrier};

use super::*;
use crate::test_dir::TestDir;

const ROOT: &str = "/p";

fn socket(dir: &TestDir) -> PathBuf {
    dir.path()
        .join("glyph")
        .join(format!("{}.sock", session::key(Path::new(ROOT))))
}

fn own(dir: &TestDir) -> Listening {
    match claim(Some(dir.path()), Path::new(ROOT), &[], None) {
        Claim::Own(listening) => listening,
        other => panic!("{other:?}"),
    }
}

fn joins(listening: &Listening) -> Receiver<Joined> {
    let (sent, got) = mpsc::channel();
    listening.deliver(move |arrival| {
        let Arrival::Joined(joined) = arrival else {
            panic!("{arrival:?}");
        };
        sent.send(joined).ok();
    });
    got
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path)
        .unwrap_or_else(|err| panic!("{}: {err}", path.display()))
        .permissions()
        .mode()
        & 0o777
}

/// The answer to one raw line written to the socket.
fn exchange(path: &Path, line: &str) -> Reply {
    let mut stream = UnixStream::connect(path).unwrap_or_else(|err| panic!("{err}"));
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap_or_else(|err| panic!("{err}"));
    stream
        .write_all(line.as_bytes())
        .unwrap_or_else(|err| panic!("{err}"));
    let mut answer = String::new();
    BufReader::new(stream)
        .read_line(&mut answer)
        .unwrap_or_else(|err| panic!("{err}"));
    serde_json::from_str(&answer).unwrap_or_else(|err| panic!("{answer:?}: {err}"))
}

#[test]
fn the_first_start_owns_a_private_socket() {
    let dir = TestDir::new("instance-own");
    let _listening = own(&dir);
    let path = socket(&dir);
    assert!(fs::metadata(&path).is_ok_and(|meta| meta.file_type().is_socket()));
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(&dir.path().join("glyph")), 0o700);
}

#[test]
fn a_remote_root_is_another_project_than_the_same_local_path() {
    let dir = TestDir::new("instance-remote");
    let _local = own(&dir);
    let remote = claim_on(
        Some(dir.path()),
        Some("ssh://box"),
        Path::new(ROOT),
        &[],
        None,
    );
    let Claim::Own(remote) = remote else {
        panic!("{remote:?}");
    };
    let got = joins(&remote);
    let files = [PathBuf::from("/p/a.rs")];
    let joined = claim_on(
        Some(dir.path()),
        Some("ssh://box"),
        Path::new(ROOT),
        &files,
        None,
    );
    assert!(matches!(joined, Claim::Joined), "{joined:?}");
    assert_eq!(
        got.recv_timeout(Duration::from_secs(5))
            .map(|joined| joined.files),
        Ok(files.to_vec())
    );
}

#[test]
fn a_second_start_hands_its_files_and_token_to_the_owner() {
    let dir = TestDir::new("instance-join");
    let listening = own(&dir);
    let got = joins(&listening);
    let files = [PathBuf::from("/p/a.rs")];
    let joined = claim(Some(dir.path()), Path::new(ROOT), &files, Some("token-1"));
    assert!(matches!(joined, Claim::Joined), "{joined:?}");
    assert_eq!(
        got.recv_timeout(Duration::from_secs(5)),
        Ok(Joined {
            files: files.to_vec(),
            token: Some("token-1".to_owned()),
            session: None,
        })
    );
}

#[test]
fn starts_answered_before_the_editor_runs_are_kept_for_it() {
    let dir = TestDir::new("instance-held");
    let listening = own(&dir);
    let joined = claim(Some(dir.path()), Path::new(ROOT), &[], None);
    assert!(matches!(joined, Claim::Joined), "{joined:?}");
    let got = joins(&listening);
    assert_eq!(
        got.recv_timeout(Duration::from_secs(5)),
        Ok(Joined {
            files: Vec::new(),
            token: None,
            session: None,
        })
    );
}

#[test]
fn a_stale_socket_file_is_replaced() {
    let dir = TestDir::new("instance-stale");
    drop(own(&dir));
    let path = socket(&dir);
    let stale = UnixListener::bind(&path).unwrap_or_else(|err| panic!("{err}"));
    drop(stale);
    assert!(path.exists());
    let listening = own(&dir);
    let got = joins(&listening);
    let joined = claim(Some(dir.path()), Path::new(ROOT), &[], None);
    assert!(matches!(joined, Claim::Joined), "{joined:?}");
    assert!(got.recv_timeout(Duration::from_secs(5)).is_ok());
}

#[test]
fn two_starts_at_once_make_one_owner() {
    let dir = TestDir::new("instance-race");
    let runtime = dir.path().to_path_buf();
    let barrier = Arc::new(Barrier::new(2));
    let starts: Vec<_> = (0..2)
        .map(|_| {
            let runtime = runtime.clone();
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                claim(Some(&runtime), Path::new(ROOT), &[], None)
            })
        })
        .collect();
    let claims: Vec<Claim> = starts
        .into_iter()
        .map(|start| start.join().unwrap_or_else(|_| panic!("start panicked")))
        .collect();
    let owners = claims
        .iter()
        .filter(|claim| matches!(claim, Claim::Own(_)))
        .count();
    let joined = claims
        .iter()
        .filter(|claim| matches!(claim, Claim::Joined))
        .count();
    assert_eq!((owners, joined), (1, 1), "{claims:?}");
}

#[test]
fn without_a_runtime_dir_a_start_runs_alone() {
    assert!(matches!(
        claim(None, Path::new(ROOT), &[], None),
        Claim::Alone
    ));
    assert!(matches!(
        claim(Some(Path::new("")), Path::new(ROOT), &[], None),
        Claim::Alone
    ));
}

#[test]
fn a_garbage_line_or_another_shape_is_refused() {
    let dir = TestDir::new("instance-garbage");
    let listening = own(&dir);
    let got = joins(&listening);
    let path = socket(&dir);
    let garbage = exchange(&path, "not json\n");
    assert!(!garbage.ok);
    assert!(garbage.error.is_some());
    let newer = exchange(&path, "{\"ask\":\"open\",\"version\":2,\"files\":[]}\n");
    assert_eq!(
        newer,
        Reply {
            ok: false,
            error: Some("version 2 is not 1".to_owned()),
        }
    );
    let extra = exchange(
        &path,
        "{\"ask\":\"open\",\"version\":1,\"files\":[],\"window\":3}\n",
    );
    assert!(!extra.ok);
    let older = exchange(&path, "{\"version\":1,\"files\":[]}\n");
    assert!(!older.ok);
    assert!(got.try_recv().is_err());
    let fine = exchange(
        &path,
        "{\"ask\":\"open\",\"version\":1,\"files\":[\"/p/b.rs\"]}\n",
    );
    assert_eq!(
        fine,
        Reply {
            ok: true,
            error: None
        }
    );
    assert!(got.recv_timeout(Duration::from_secs(5)).is_ok());
}

#[test]
fn the_owner_s_exit_removes_its_socket() {
    let dir = TestDir::new("instance-exit");
    let listening = own(&dir);
    let path = socket(&dir);
    assert!(path.exists());
    drop(listening);
    assert!(!path.exists());
    let owner = claim(Some(dir.path()), Path::new(ROOT), &[], None);
    assert!(matches!(owner, Claim::Own(_)), "{owner:?}");
}

#[test]
fn a_switched_glyph_answers_for_the_new_root_only() {
    let dir = TestDir::new("instance-switch");
    let old = own(&dir);
    let new = match claim(Some(dir.path()), Path::new("/q"), &[], None) {
        Claim::Own(listening) => listening,
        other => panic!("{other:?}"),
    };
    drop(old);
    let got = joins(&new);
    let joined = claim(Some(dir.path()), Path::new("/q"), &[], Some("token-2"));
    assert!(matches!(joined, Claim::Joined), "{joined:?}");
    assert_eq!(
        got.recv_timeout(Duration::from_secs(5)),
        Ok(Joined {
            files: Vec::new(),
            token: Some("token-2".to_owned()),
            session: None,
        })
    );
    let owner = claim(Some(dir.path()), Path::new(ROOT), &[], None);
    assert!(matches!(owner, Claim::Own(_)), "{owner:?}");
}

/// What comes over the socket, as it is.
fn arrivals(listening: &Listening) -> Receiver<Arrival> {
    let (sent, got) = mpsc::channel();
    listening.deliver(move |arrival| {
        sent.send(arrival).ok();
    });
    got
}

#[test]
fn another_glyph_hears_whether_its_conversation_is_shown() {
    let dir = TestDir::new("instance-show");
    let listening = own(&dir);
    let got = arrivals(&listening);
    let editor = thread::spawn(move || {
        for answer in [Ok(()), Err("it is closed".to_owned())] {
            match got.recv_timeout(Duration::from_secs(5)) {
                Ok(Arrival::Show(show)) => {
                    assert_eq!(show.conversation, 7);
                    assert_eq!(show.token.as_deref(), Some("t"));
                    show.asker.answer(answer);
                }
                other => panic!("{other:?}"),
            }
        }
        assert!(matches!(
            got.recv_timeout(Duration::from_secs(5)),
            Ok(Arrival::Joined(Joined { files, token: None, .. })) if files.is_empty()
        ));
    });
    let path = socket(&dir);
    assert_eq!(go_to(&path, Some(7), Some("t")), Ok(()));
    assert_eq!(
        go_to(&path, Some(7), Some("t")),
        Err("it is closed".to_owned())
    );
    assert_eq!(go_to(&path, None, None), Ok(()));
    editor.join().unwrap_or_else(|_| panic!("the editor"));
    drop(listening);
    assert_eq!(
        go_to(&path, None, None),
        Err("that Glyph has ended".to_owned())
    );
}

#[test]
fn a_glyph_that_does_not_answer_is_not_waited_for() {
    let dir = TestDir::new("instance-silent");
    let path = dir.path().join("silent.sock");
    let _silent = UnixListener::bind(&path).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        go_to(&path, Some(1), None),
        Err("that Glyph does not answer".to_owned())
    );
}

#[test]
fn a_start_joins_while_others_watch() {
    let dir = TestDir::new("instance-watched");
    let listening = own(&dir);
    let got = arrivals(&listening);
    let line = watch_line().unwrap_or_else(|err| panic!("{err}"));
    let line = String::from_utf8(line).unwrap_or_else(|err| panic!("{err}"));
    let mut watching = Vec::new();
    for _ in 0..2 {
        assert!(exchange(&socket(&dir), &line).ok);
        match got.recv_timeout(Duration::from_secs(5)) {
            Ok(Arrival::Watch(stream)) => watching.push(stream),
            other => panic!("{other:?}"),
        }
    }
    let joined = claim(Some(dir.path()), Path::new(ROOT), &[], None);
    assert!(matches!(joined, Claim::Joined), "{joined:?}");
    assert!(matches!(
        got.recv_timeout(Duration::from_secs(5)),
        Ok(Arrival::Joined(_))
    ));
}

#[test]
fn only_sockets_of_editors_have_names() {
    let name = "0123456789abcdef";
    let dir = Path::new("/run/glyph");
    assert_eq!(name_of(&socket_of(dir, name)).as_deref(), Some(name));
    for other in [
        "0123456789abcdef.lock",
        "askpass-1.sock",
        "0123456789abcdeg.sock",
        ".sock",
    ] {
        assert_eq!(name_of(&dir.join(other)), None, "{other}");
    }
}

#[test]
fn a_start_for_a_conversation_hands_it_to_the_owner() {
    let dir = TestDir::new("instance-take-up");
    let listening = own(&dir);
    let got = joins(&listening);
    let wanted = Joined {
        files: Vec::new(),
        token: Some("t".to_owned()),
        session: Some("5e-a".to_owned()),
    };
    let joined = claim_to_take_up(Some(dir.path()), Path::new(ROOT), "5e-a", Some("t"));
    assert!(matches!(joined, Claim::Joined), "{joined:?}");
    assert_eq!(got.recv_timeout(Duration::from_secs(5)), Ok(wanted.clone()));
    assert_eq!(take_up(&socket(&dir), "5e-a", Some("t")), Ok(true));
    assert_eq!(got.recv_timeout(Duration::from_secs(5)), Ok(wanted));
    drop(listening);
    assert_eq!(take_up(&socket(&dir), "5e-a", None), Ok(false));
}

#[test]
fn another_glyph_hears_whether_its_turn_is_stopped() {
    let dir = TestDir::new("instance-stop");
    let listening = own(&dir);
    let got = arrivals(&listening);
    let editor = thread::spawn(move || {
        for answer in [Ok(()), Err("it has ended".to_owned())] {
            match got.recv_timeout(Duration::from_secs(5)) {
                Ok(Arrival::Stop(stop)) => {
                    assert_eq!((stop.conversation, stop.turn), (7, 3));
                    stop.asker.answer(answer);
                }
                other => panic!("{other:?}"),
            }
        }
    });
    let path = socket(&dir);
    assert_eq!(stop_turn(&path, 7, 3), Ok(()));
    assert_eq!(stop_turn(&path, 7, 3), Err("it has ended".to_owned()));
    editor.join().unwrap_or_else(|_| panic!("the editor"));
    drop(listening);
    assert_eq!(
        stop_turn(&path, 7, 3),
        Err("that Glyph has ended".to_owned())
    );
}

#[test]
fn no_message_answers_a_question_of_an_agent() {
    let dir = TestDir::new("instance-answer");
    let listening = own(&dir);
    let got = arrivals(&listening);
    let path = socket(&dir);
    for line in [
        r#"{"ask":"answer","version":1,"conversation":1,"yes":true}"#,
        r#"{"ask":"allow","version":1,"conversation":1,"question":"q"}"#,
        r#"{"ask":"trust","version":1,"conversation":1}"#,
        r#"{"ask":"send","version":1,"conversation":1,"message":"y"}"#,
        r#"{"ask":"stop","version":1,"conversation":1,"turn":1,"yes":true}"#,
        r#"{"ask":"open","version":1,"files":[],"conversation":1,"yes":true}"#,
    ] {
        assert!(!exchange(&path, &format!("{line}\n")).ok, "{line}");
    }
    assert!(got.try_recv().is_err());
    match (Handoff::Watch { version: VERSION }) {
        // None of these may ever let an agent do something.
        Handoff::Open { .. } | Handoff::Stop { .. } | Handoff::Watch { .. } => {}
    }
}
