use std::path::PathBuf;
use std::time::Instant;

use glyph_config::{Key, KeyCode, Modifiers};
use glyph_core::Rope;
use glyph_editor::{
    DiffLine, Editor, FileRequest, GitRequest, Invocation, KeyPress, ObjectId, PickerKind,
    PreviewBody, PreviewFile, Prompt, PromptKind, Repo, Request, Stash, StashOutcome, StashStep,
    StatusAt, SyncCommand, diff_line,
};

use crate::picker::{ROOT, editor, open, rows};

const A: &str = "5abd101ad1b642c3e35bd7cb9c93649d01c4b65d";
const B: &str = "f795d0424397ee90d281d1b83d0cf18828665e49";
const UNSAVED: &str = "save or close modified files first";

fn run(editor: &mut Editor, name: &str) {
    editor
        .run(name, Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
}

fn key(editor: &mut Editor, text: &str) {
    let key = Key::parse(text).unwrap_or_else(|err| panic!("{err}"));
    editor
        .key(&KeyPress::new(key), Instant::now())
        .unwrap_or_else(|err| panic!("{text}: {err}"));
}

fn type_text(editor: &mut Editor, text: &str) {
    for c in text.chars() {
        let press = KeyPress {
            key: Key::new(KeyCode::Char(c), Modifiers::NONE),
            fallback: None,
            text: Some(c.to_string()),
        };
        editor
            .key(&press, Instant::now())
            .unwrap_or_else(|err| panic!("{c}: {err}"));
    }
}

fn id(hex: &str) -> ObjectId {
    ObjectId::parse(hex).unwrap_or_else(|| panic!("{hex}"))
}

fn stashes() -> StashOutcome {
    let stash = |index, hex, branch: Option<&str>, message: &str, time| Stash {
        index,
        id: id(hex),
        branch: branch.map(str::to_owned),
        message: message.to_owned(),
        time,
    };
    StashOutcome::List {
        root: PathBuf::from("/r"),
        stashes: vec![
            stash(0, A, Some("main"), "half done", 1_000_000 - 7_200),
            stash(1, B, None, "1a2b3c4 first", 1_000_000 - 3 * 86_400),
        ],
    }
}

fn stash_requests(editor: &mut Editor) -> Vec<GitRequest> {
    editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Git(
                request @ (GitRequest::Stash { .. }
                | GitRequest::Stashes { .. }
                | GitRequest::StashStep { .. }),
            ) => Some(request),
            _ => None,
        })
        .collect()
}

fn asked(editor: &mut Editor) -> (u64, StatusAt) {
    match stash_requests(editor).as_slice() {
        [GitRequest::Stashes { seq, at }] => (*seq, at.clone()),
        other => panic!("{other:?}"),
    }
}

/// The stash picker open over `stashes()`.
fn listed() -> Editor {
    let mut editor = editor();
    editor.set_wall_clock(|| 1_000_000);
    run(&mut editor, "git_stash_list");
    let (seq, _) = asked(&mut editor);
    assert!(editor.git_stashes(seq, stashes()));
    editor
}

fn step(hex: &str, step: StashStep) -> GitRequest {
    GitRequest::StashStep {
        root: PathBuf::from("/r"),
        id: id(hex),
        step,
        modified: Vec::new(),
    }
}

#[test]
fn the_message_prompt_takes_untracked_files_until_told_not_to() {
    let mut editor = editor();
    run(&mut editor, "git_stash");
    assert_eq!(
        editor.prompt().map(Prompt::label),
        Some("stash with untracked files (A-u): ")
    );
    type_text(&mut editor, " half ");
    key(&mut editor, "A-u");
    assert_eq!(
        editor.prompt().map(|prompt| prompt.kind().clone()),
        Some(PromptKind::Stash { untracked: false })
    );
    assert_eq!(
        editor.prompt().map(Prompt::label),
        Some("stash without untracked files (A-u): ")
    );
    assert_eq!(editor.prompt().map(Prompt::input), Some(" half "));
    type_text(&mut editor, "done ");
    key(&mut editor, "ret");
    assert_eq!(editor.prompt(), None);
    let stash = |message: &str, untracked| GitRequest::Stash {
        at: StatusAt {
            path: None,
            dir: PathBuf::from(ROOT),
        },
        message: message.to_owned(),
        untracked,
        modified: Vec::new(),
    };
    assert_eq!(stash_requests(&mut editor), [stash("half done", false)]);
    run(&mut editor, "git_stash");
    key(&mut editor, "A-u");
    key(&mut editor, "A-u");
    key(&mut editor, "ret");
    assert_eq!(stash_requests(&mut editor), [stash("", true)]);
    run(&mut editor, "git_stash");
    key(&mut editor, "esc");
    assert_eq!(stash_requests(&mut editor), []);
    assert_eq!(editor.history().count(), 0);
}

#[test]
fn an_unsaved_file_of_the_repository_is_to_be_saved_first() {
    let mut editor = editor();
    let doc = open(&mut editor, "/w/a.txt", "a\n");
    let repo = Repo {
        root: "/w".into(),
        git_dir: "/w/.git".into(),
        common_dir: "/w/.git".into(),
    };
    assert!(editor.set_git_repo(doc, &PathBuf::from("/w/a.txt"), Some(repo)));
    key(&mut editor, "i");
    type_text(&mut editor, "x");
    key(&mut editor, "esc");
    run(&mut editor, "git_stash");
    assert_eq!(editor.prompt(), None);
    assert_eq!(editor.message(), Some(UNSAVED));
}

#[test]
fn a_row_shows_its_stash_and_is_applied_or_popped() {
    let mut editor = listed();
    assert_eq!(
        editor.picker().map(|picker| picker.kind().clone()),
        Some(PickerKind::Stashes {
            root: PathBuf::from("/r"),
        })
    );
    assert_eq!(
        rows(&editor),
        ["0  main  half done  2 h ago", "1  1a2b3c4 first  3 d ago"]
    );
    assert_eq!(
        editor.picker().map(|picker| picker.kind().hints()),
        Some("ret apply  A-P pop  A-d drop  A-p preview".to_owned())
    );
    key(&mut editor, "ret");
    assert!(editor.picker().is_none());
    assert_eq!(stash_requests(&mut editor), [step(A, StashStep::Apply)]);
    let mut editor = listed();
    key(&mut editor, "down");
    key(&mut editor, "A-P");
    assert!(editor.picker().is_none());
    assert_eq!(stash_requests(&mut editor), [step(B, StashStep::Pop)]);
}

#[test]
fn a_drop_asks_first() {
    let mut editor = listed();
    key(&mut editor, "A-d");
    assert_eq!(
        editor.prompt().map(Prompt::label),
        Some("drop stash 0: half done? (y/n)")
    );
    key(&mut editor, "n");
    assert_eq!(editor.prompt(), None);
    assert_eq!(stash_requests(&mut editor), []);
    let mut editor = listed();
    key(&mut editor, "A-d");
    key(&mut editor, "y");
    assert_eq!(stash_requests(&mut editor), [step(A, StashStep::Drop)]);
}

#[test]
fn only_the_newest_list_opens_and_a_resume_reads_again() {
    let mut editor = editor();
    editor.set_wall_clock(|| 1_000_000);
    run(&mut editor, "git_stash_list");
    let (first, _) = asked(&mut editor);
    run(&mut editor, "git_stash_list");
    let (second, _) = asked(&mut editor);
    assert!(!editor.git_stashes(first, stashes()));
    assert!(editor.picker().is_none());
    assert!(editor.git_stashes(second, stashes()));
    key(&mut editor, "esc");
    run(&mut editor, "picker_resume");
    let (seq, at) = asked(&mut editor);
    assert_eq!(at.dir, PathBuf::from("/r"));
    assert!(editor.picker().is_some_and(glyph_editor::Picker::walking));
    assert!(editor.git_stashes(seq, stashes()));
    assert_eq!(rows(&editor).len(), 2);
    key(&mut editor, "esc");
    run(&mut editor, "picker_resume");
    let (seq, _) = asked(&mut editor);
    let none = StashOutcome::List {
        root: PathBuf::from("/r"),
        stashes: Vec::new(),
    };
    assert!(editor.git_stashes(seq, none));
    assert!(editor.picker().is_none());
    assert_eq!(editor.message(), Some("no stashes"));
}

#[test]
fn the_preview_starts_at_the_file_list() {
    let mut editor = listed();
    editor.set_picker_room(10, Some(6));
    let (picker, generation, root) = editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::File(FileRequest::PreviewStash {
                picker,
                generation,
                root,
                id: of,
            }) => {
                assert_eq!(of, id(A));
                Some((picker, generation, root))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no preview asked"));
    let mut text = String::from(" x | 2 +-\n 1 file changed\n\n");
    text.push_str("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,9 +1,9 @@\n-a\n+b\n");
    text.push_str(&" c\n".repeat(8));
    let file = PreviewFile::Text {
        text: Rope::from_str(&text),
        syntax: None,
    };
    assert!(editor.preview_result(picker, generation, root, file));
    let shown = |editor: &Editor| {
        let pane = editor.picker_preview().unwrap_or_else(|| panic!("no pane"));
        assert_eq!(pane.title, "half done");
        match pane.body {
            PreviewBody::Text {
                text,
                top,
                line,
                diff: true,
                ..
            } => (top, diff_line(text, line, 0), diff_line(text, line, 7)),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(shown(&editor), (0, DiffLine::Meta, DiffLine::Deleted));
    assert!(!editor.scroll_picker_preview(-1));
    assert!(editor.scroll_picker_preview(3));
    assert_eq!(shown(&editor).0, 3);
}

#[test]
fn outcomes_say_what_happened() {
    let mut editor = editor();
    for (outcome, message) in [
        (StashOutcome::Stashed, "stashed the changes"),
        (StashOutcome::NoChanges, "no changes to stash"),
        (StashOutcome::Applied, "stash applied"),
        (StashOutcome::Popped, "stash popped"),
        (StashOutcome::Dropped(id(A)), "dropped stash 5abd101"),
        (
            StashOutcome::Conflicts(1),
            "stash applied and kept: 1 conflicted file",
        ),
        (
            StashOutcome::Conflicts(2),
            "stash applied and kept: 2 conflicted files",
        ),
        (StashOutcome::Unmerged, "resolve the conflicted files first"),
        (StashOutcome::Gone, "the stash is gone"),
        (StashOutcome::NotRepo, "not a git repository"),
        (StashOutcome::Unsaved, UNSAVED),
        (StashOutcome::Busy(SyncCommand::Pull), "pull is running"),
        (StashOutcome::StashFailed("x".into()), "git stash failed: x"),
        (StashOutcome::Failed("x".into()), "x"),
    ] {
        editor.git_stash_done(outcome);
        assert_eq!(editor.message(), Some(message));
    }
}

#[test]
fn only_outcomes_of_a_git_that_ran_may_have_changed_files() {
    for outcome in [
        StashOutcome::Stashed,
        StashOutcome::Applied,
        StashOutcome::Popped,
        StashOutcome::Dropped(id(A)),
        StashOutcome::Conflicts(1),
        StashOutcome::StashFailed("x".into()),
    ] {
        assert!(outcome.ran(), "{outcome:?}");
    }
    for outcome in [
        stashes(),
        StashOutcome::NoChanges,
        StashOutcome::Unmerged,
        StashOutcome::Gone,
        StashOutcome::NotRepo,
        StashOutcome::Unsaved,
        StashOutcome::Busy(SyncCommand::Pull),
        StashOutcome::Failed("x".into()),
    ] {
        assert!(!outcome.ran(), "{outcome:?}");
    }
}

#[test]
fn a_preview_asked_for_before_the_last_one_is_dropped() {
    let mut editor = listed();
    editor.set_picker_room(10, Some(6));
    let asked = |editor: &mut Editor| {
        editor
            .take_requests()
            .into_iter()
            .find_map(|request| match request {
                Request::File(FileRequest::PreviewStash {
                    picker,
                    generation,
                    root,
                    ..
                }) => Some((picker, generation, root)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no preview asked"))
    };
    let (_, old, _) = asked(&mut editor);
    key(&mut editor, "down");
    let (picker, new, root) = asked(&mut editor);
    let file = || PreviewFile::Message("x".to_owned());
    assert!(!editor.preview_result(picker, old, root.clone(), file()));
    assert!(editor.preview_result(picker, new, root, file()));
}

#[test]
fn stashes_asked_for_in_a_project_left_open_nothing_in_the_next() {
    let mut editor = editor();
    run(&mut editor, "git_stash_list");
    let (late, _) = asked(&mut editor);
    editor.leave_project();
    assert!(!editor.git_stashes(late, stashes()));
    assert!(editor.picker().is_none());
}

#[test]
fn a_u_in_the_message_is_a_letter() {
    let mut editor = editor();
    run(&mut editor, "git_stash");
    type_text(&mut editor, "undo");
    assert_eq!(
        editor.prompt().map(|prompt| prompt.kind().clone()),
        Some(PromptKind::Stash { untracked: true })
    );
    assert_eq!(editor.prompt().map(Prompt::input), Some("undo"));
}
