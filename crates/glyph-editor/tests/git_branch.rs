use std::path::PathBuf;
use std::time::Instant;

use glyph_config::{Key, KeyCode, Modifiers};
use glyph_editor::{
    BranchChange, BranchOutcome, Editor, EditorError, GitHead, GitRequest, Invocation, KeyPress,
    ObjectId, PickerKind, PromptKind, RefEntry, RefKind, RefsMode, Repo, Request, StatusAt,
    SwitchRef, SyncCommand,
};

use crate::picker::{ROOT, editor, open, rows};

const A: &str = "5abd101ad1b642c3e35bd7cb9c93649d01c4b65d";

fn run(editor: &mut Editor, name: &str) -> Result<(), EditorError> {
    editor.run(name, Invocation::new(Instant::now()))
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

fn entry(kind: RefKind, name: &str, current: bool, date: i64) -> RefEntry {
    RefEntry {
        kind,
        name: name.to_owned(),
        target: ObjectId::parse(A).unwrap_or_else(|| panic!("{A}")),
        current,
        track: None,
        date,
    }
}

fn refs() -> BranchOutcome {
    BranchOutcome::Refs {
        root: PathBuf::from("/r"),
        refs: vec![
            entry(RefKind::Local, "main", true, 9),
            entry(RefKind::Local, "dev", false, 5),
            entry(RefKind::Remote, "origin/feature/x", false, 7),
            entry(RefKind::Tag, "v1", false, 1),
        ],
    }
}

/// Runs `git_switch` and gives the refs read it asked for.
fn asked(editor: &mut Editor) -> (u64, StatusAt, Vec<PathBuf>) {
    run(editor, "git_switch").unwrap_or_else(|err| panic!("{err}"));
    let found: Vec<_> = editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Git(GitRequest::SwitchRefs { seq, at, modified }) => Some((seq, at, modified)),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().unwrap_or_else(|| panic!("none"))
}

fn switches(editor: &mut Editor) -> Vec<Request> {
    editor
        .take_requests()
        .into_iter()
        .filter(|request| {
            matches!(
                request,
                Request::Git(
                    GitRequest::Switch { .. }
                        | GitRequest::SwitchRefs { .. }
                        | GitRequest::BranchCreate { .. }
                )
            )
        })
        .collect()
}

#[test]
fn switch_asks_with_the_modified_files_and_lists_the_other_refs() {
    let mut editor = editor();
    let doc = open(&mut editor, "/w/a.txt", "a\n");
    key(&mut editor, "i");
    type_text(&mut editor, "x");
    key(&mut editor, "esc");
    let (seq, at, modified) = asked(&mut editor);
    assert_eq!(
        at,
        StatusAt {
            path: Some(PathBuf::from("/w/a.txt")),
            dir: PathBuf::from(ROOT),
        }
    );
    assert_eq!(modified, [PathBuf::from("/w/a.txt")]);
    assert!(editor.document(doc).is_ok());
    assert!(editor.git_switch_refs(seq, refs()));
    assert_eq!(
        editor.picker().map(|picker| picker.kind().clone()),
        Some(PickerKind::Refs {
            mode: RefsMode::Switch {
                root: PathBuf::from("/r"),
                commit: None,
            },
        })
    );
    assert_eq!(
        rows(&editor),
        [
            "remote  origin/feature/x",
            "branch  dev",
            "tag  v1",
            "*  branch  main"
        ]
    );
    assert_eq!(
        editor.picker().map(|picker| picker.kind().hints()),
        Some("ret switch  A-d delete  A-r rename".to_owned())
    );
    key(&mut editor, "down");
    key(&mut editor, "ret");
    assert_eq!(editor.picker().map(|picker| picker.kind().clone()), None);
    assert_eq!(
        switches(&mut editor),
        [Request::Git(GitRequest::Switch {
            root: PathBuf::from("/r"),
            to: SwitchRef::Ref {
                kind: RefKind::Local,
                name: "dev".to_owned(),
            },
            modified: vec![PathBuf::from("/w/a.txt")],
        })]
    );
    assert_eq!(editor.message(), None, "the loader says it runs");
}

#[test]
fn only_the_newest_read_opens_the_picker() {
    let mut editor = editor();
    let (first, _, _) = asked(&mut editor);
    let (second, _, _) = asked(&mut editor);
    assert!(!editor.git_switch_refs(first, refs()));
    assert!(editor.picker().is_none());
    assert!(editor.git_switch_refs(second, refs()));
    assert!(editor.picker().is_some());
}

#[test]
fn refusals_and_outcomes_say_what_happened() {
    let mut editor = editor();
    let (seq, _, _) = asked(&mut editor);
    assert!(editor.git_switch_refs(seq, BranchOutcome::Unsaved));
    assert!(editor.picker().is_none());
    assert_eq!(editor.message(), Some("save or close modified files first"));
    let none = BranchOutcome::Refs {
        root: PathBuf::from("/r"),
        refs: Vec::new(),
    };
    let (seq, _, _) = asked(&mut editor);
    assert!(editor.git_switch_refs(seq, none));
    assert!(editor.picker().is_none());
    assert_eq!(editor.message(), Some("no branch or tag"));
    for (outcome, message) in [
        (BranchOutcome::Switched("dev".into()), "switched to dev"),
        (BranchOutcome::AlreadyOn("main".into()), "already on main"),
        (
            BranchOutcome::Created("topic".into()),
            "created and switched to topic",
        ),
        (BranchOutcome::NotRepo, "not a git repository"),
        (BranchOutcome::Busy(SyncCommand::Pull), "pull is running"),
        (BranchOutcome::Invalid, "not a valid branch name"),
        (BranchOutcome::Exists("main".into()), "branch main exists"),
        (BranchOutcome::Current, "cannot delete the current branch"),
        (BranchOutcome::Gone("dev".into()), "branch dev is gone"),
        (
            BranchOutcome::DeleteFailed("no".into()),
            "cannot delete: no",
        ),
        (
            BranchOutcome::RenameFailed("no".into()),
            "cannot rename: no",
        ),
        (
            BranchOutcome::Blocked,
            "cannot switch: local changes are in the way, space g z stashes them",
        ),
        (
            BranchOutcome::SwitchFailed("invalid reference: dev".into()),
            "cannot switch: invalid reference: dev",
        ),
    ] {
        editor.git_branch_done(outcome);
        assert_eq!(editor.message(), Some(message));
    }
}

#[test]
fn the_switch_picker_resumes_over_refs_read_again() {
    let mut editor = editor();
    let (seq, _, _) = asked(&mut editor);
    assert!(editor.git_switch_refs(seq, refs()));
    key(&mut editor, "esc");
    run(&mut editor, "picker_resume").unwrap_or_else(|err| panic!("{err}"));
    let asked: Vec<Request> = switches(&mut editor);
    let [Request::Git(GitRequest::SwitchRefs { seq, at, .. })] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!(at.dir, PathBuf::from("/r"));
    assert!(editor.picker().is_some_and(glyph_editor::Picker::walking));
    assert!(editor.git_switch_refs(*seq, refs()));
    assert_eq!(rows(&editor).len(), 4);
}

#[test]
fn create_asks_for_a_name_in_a_plain_prompt() {
    let mut editor = editor();
    run(&mut editor, "git_branch_create").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        editor.prompt().map(|prompt| prompt.kind().clone()),
        Some(PromptKind::Branch)
    );
    assert_eq!(
        editor.prompt().map(glyph_editor::Prompt::label),
        Some("new branch: ")
    );
    type_text(&mut editor, " topic/new ");
    key(&mut editor, "ret");
    assert_eq!(editor.prompt(), None);
    assert_eq!(
        switches(&mut editor),
        [Request::Git(GitRequest::BranchCreate {
            at: StatusAt {
                path: None,
                dir: PathBuf::from(ROOT),
            },
            name: "topic/new".to_owned(),
        })]
    );
    run(&mut editor, "git_branch_create").unwrap_or_else(|err| panic!("{err}"));
    key(&mut editor, "ret");
    assert_eq!(switches(&mut editor), []);
    assert_eq!(editor.history().count(), 0);
}

#[test]
fn the_head_shows_with_git_on_and_goes_with_the_repository() {
    let mut editor = editor();
    let doc = open(&mut editor, "/w/a.txt", "a\n");
    assert_eq!(editor.git_head_label(doc), None);
    let repo = Repo {
        root: "/w".into(),
        git_dir: "/w/.git".into(),
        common_dir: "/w/.git".into(),
    };
    let path = PathBuf::from("/w/a.txt");
    assert!(!editor.set_git_head(doc, 1, Some(GitHead::Branch("main".into()))));
    let asked = editor
        .take_requests()
        .into_iter()
        .any(|request| matches!(request, Request::Git(GitRequest::Repo { .. })));
    assert!(asked, "git on alone asks for the repository");
    assert!(editor.set_git_repo(doc, &path, Some(repo)));
    assert!(editor.set_git_head(doc, 2, Some(GitHead::Branch("main".into()))));
    assert_eq!(editor.git_head_label(doc), Some("main".to_owned()));
    assert!(!editor.set_git_head(doc, 1, Some(GitHead::Detached("1a2b3c4".into()))));
    assert!(editor.set_git_head(doc, 3, Some(GitHead::Detached("1a2b3c4".into()))));
    assert_eq!(editor.git_head_label(doc), Some("(1a2b3c4)".to_owned()));
    assert!(editor.set_git_repo(doc, &path, None));
    assert_eq!(editor.git_head_label(doc), None);
}

fn picker(editor: &mut Editor) {
    let (seq, _, _) = asked(editor);
    assert!(editor.git_switch_refs(seq, refs()));
}

fn label(editor: &Editor) -> Option<&str> {
    editor.prompt().map(glyph_editor::Prompt::label)
}

fn change(editor: &mut Editor) -> (u64, BranchChange) {
    let found: Vec<_> = editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Git(GitRequest::BranchChange { seq, root, change }) => {
                assert_eq!(root, PathBuf::from("/r"));
                Some((seq, change))
            }
            _ => None,
        })
        .collect();
    let [one] = found.as_slice() else {
        panic!("{found:?}");
    };
    one.clone()
}

fn reread(editor: &mut Editor) -> u64 {
    let requests = switches(editor);
    let [Request::Git(GitRequest::SwitchRefs { seq, .. })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    *seq
}

fn selected(editor: &Editor) -> String {
    let row = editor
        .picker()
        .and_then(glyph_editor::Picker::selected)
        .unwrap_or_else(|| panic!("no selection"));
    rows(editor)[row].clone()
}

fn tip() -> ObjectId {
    ObjectId::parse(A).unwrap_or_else(|| panic!("{A}"))
}

fn delete_dev(unmerged: Option<ObjectId>) -> BranchChange {
    BranchChange::Delete {
        name: "dev".to_owned(),
        unmerged,
    }
}

#[test]
fn delete_asks_and_the_picker_comes_back_and_lists_again() {
    let mut editor = editor();
    picker(&mut editor);
    key(&mut editor, "down");
    key(&mut editor, "A-d");
    assert_eq!(label(&editor), Some("delete branch dev? (y/n)"));
    key(&mut editor, "n");
    assert_eq!(editor.prompt(), None);
    assert_eq!(selected(&editor), "branch  dev");
    assert_eq!(switches(&mut editor), []);

    key(&mut editor, "A-d");
    key(&mut editor, "y");
    assert_eq!(selected(&editor), "branch  dev");
    let (seq, asked) = change(&mut editor);
    assert_eq!(asked, delete_dev(None));
    editor.git_branch_changed(
        seq,
        BranchOutcome::Deleted {
            name: "dev".to_owned(),
            tip: tip(),
        },
    );
    assert_eq!(editor.message(), Some("deleted dev (was 5abd101)"));
    let seq = reread(&mut editor);
    let BranchOutcome::Refs { root, mut refs } = refs() else {
        panic!("refs");
    };
    refs.retain(|r| r.name != "dev");
    assert!(editor.git_switch_refs(seq, BranchOutcome::Refs { root, refs }));
    assert_eq!(
        rows(&editor),
        ["remote  origin/feature/x", "tag  v1", "*  branch  main"]
    );
    assert_eq!(selected(&editor), "tag  v1");
    assert_eq!(editor.message(), Some("deleted dev (was 5abd101)"));
}

#[test]
fn an_unmerged_branch_asks_again_naming_the_lost_commits() {
    for (lost, question) in [
        (
            3,
            "dev is not merged, 3 commits would be lost. Delete it? (y/n)",
        ),
        (
            1,
            "dev is not merged, 1 commit would be lost. Delete it? (y/n)",
        ),
        (
            0,
            "dev is not merged, its commits are kept by other branches or tags. Delete it? (y/n)",
        ),
    ] {
        let mut editor = editor();
        picker(&mut editor);
        key(&mut editor, "down");
        key(&mut editor, "A-d");
        key(&mut editor, "y");
        let (seq, _) = change(&mut editor);
        let unmerged = BranchOutcome::Unmerged {
            name: "dev".to_owned(),
            tip: tip(),
            lost,
        };
        editor.git_branch_changed(seq, unmerged);
        assert_eq!(label(&editor), Some(question));
        key(&mut editor, "y");
        assert_eq!(selected(&editor), "branch  dev");
        assert_eq!(change(&mut editor).1, delete_dev(Some(tip())));
    }
}

#[test]
fn an_unmerged_branch_is_kept_when_the_picker_closed_meanwhile() {
    let mut editor = editor();
    picker(&mut editor);
    key(&mut editor, "down");
    key(&mut editor, "A-d");
    key(&mut editor, "y");
    let (seq, _) = change(&mut editor);
    key(&mut editor, "esc");
    editor.git_branch_changed(
        seq,
        BranchOutcome::Unmerged {
            name: "dev".to_owned(),
            tip: tip(),
            lost: 1,
        },
    );
    assert_eq!(editor.prompt(), None);
    assert!(editor.picker().is_none());
    assert_eq!(editor.message(), Some("dev is not merged, kept"));
}

#[test]
fn only_local_branches_change_and_the_current_one_stays() {
    let mut editor = editor();
    picker(&mut editor);
    key(&mut editor, "A-d");
    assert_eq!(editor.message(), Some("only local branches can be deleted"));
    key(&mut editor, "A-r");
    assert_eq!(editor.message(), Some("only local branches can be renamed"));
    key(&mut editor, "up");
    assert_eq!(selected(&editor), "*  branch  main");
    key(&mut editor, "A-d");
    assert_eq!(editor.message(), Some("cannot delete the current branch"));
    assert_eq!(editor.prompt(), None);
    assert!(editor.picker().is_some());
    assert_eq!(switches(&mut editor), []);
}

#[test]
fn rename_starts_from_the_old_name_and_follows_the_branch() {
    let mut editor = editor();
    picker(&mut editor);
    key(&mut editor, "up");
    key(&mut editor, "A-r");
    assert_eq!(label(&editor), Some("rename branch: "));
    assert_eq!(
        editor.prompt().map(glyph_editor::Prompt::input),
        Some("main")
    );
    key(&mut editor, "ret");
    assert_eq!(selected(&editor), "*  branch  main");
    assert_eq!(switches(&mut editor), []);
    key(&mut editor, "A-r");
    key(&mut editor, "esc");
    assert_eq!(selected(&editor), "*  branch  main");

    key(&mut editor, "A-r");
    type_text(&mut editor, "2 ");
    key(&mut editor, "ret");
    let (seq, asked) = change(&mut editor);
    let (from, to) = ("main".to_owned(), "main2".to_owned());
    assert_eq!(
        asked,
        BranchChange::Rename {
            from: from.clone(),
            to: to.clone(),
        }
    );
    editor.git_branch_changed(seq, BranchOutcome::Renamed { from, to });
    assert_eq!(editor.message(), Some("renamed main to main2"));
    let seq = reread(&mut editor);
    let BranchOutcome::Refs { root, mut refs } = refs() else {
        panic!("refs");
    };
    refs[0].name = "main2".to_owned();
    assert!(editor.git_switch_refs(seq, BranchOutcome::Refs { root, refs }));
    assert_eq!(selected(&editor), "*  branch  main2");
    assert_eq!(editor.history().count(), 0);
}

#[test]
fn the_picker_comes_back_with_its_query() {
    let mut editor = editor();
    picker(&mut editor);
    key(&mut editor, "down");
    type_text(&mut editor, "de");
    key(&mut editor, "A-d");
    key(&mut editor, "n");
    assert_eq!(
        editor.picker().map(|picker| picker.query().to_owned()),
        Some("de".to_owned())
    );
}

#[test]
fn refs_asked_for_before_leaving_the_project_open_nothing_after_it() {
    let mut editor = editor();
    let (late, _, _) = asked(&mut editor);
    editor.leave_project();
    assert!(!editor.git_switch_refs(late, refs()));
    let (seq, _, _) = asked(&mut editor);
    assert!(!editor.git_switch_refs(late, refs()));
    assert!(editor.picker().is_none());
    assert!(editor.git_switch_refs(seq, refs()));
}

#[test]
fn renaming_a_branch_to_nothing_or_its_own_name_asks_nothing() {
    for name in ["", " ", "main", " main "] {
        let mut editor = editor();
        picker(&mut editor);
        key(&mut editor, "up");
        key(&mut editor, "A-r");
        key(&mut editor, "C-u");
        type_text(&mut editor, name);
        editor.take_requests();
        key(&mut editor, "ret");
        let requests = editor.take_requests();
        assert!(
            !requests
                .iter()
                .any(|request| matches!(request, Request::Git(GitRequest::BranchChange { .. }))),
            "{name:?}: {requests:?}"
        );
        assert_eq!(selected(&editor), "*  branch  main");
    }
}

#[test]
fn after_a_delete_the_next_row_is_selected_or_the_one_above_the_last() {
    let names = ["a", "b", "c"];
    for (deleted, next) in [(0, "branch  b"), (1, "branch  c"), (2, "branch  b")] {
        let mut editor = editor();
        let mut refs: Vec<RefEntry> = names
            .into_iter()
            .zip([3, 2, 1])
            .map(|(name, date)| entry(RefKind::Local, name, false, date))
            .collect();
        let of = |refs: &[RefEntry]| BranchOutcome::Refs {
            root: PathBuf::from("/r"),
            refs: refs.to_vec(),
        };
        let (seq, _, _) = asked(&mut editor);
        assert!(editor.git_switch_refs(seq, of(&refs)));
        for _ in 0..deleted {
            key(&mut editor, "down");
        }
        assert_eq!(selected(&editor), format!("branch  {}", names[deleted]));
        key(&mut editor, "A-d");
        key(&mut editor, "y");
        let (seq, _) = change(&mut editor);
        let outcome = BranchOutcome::Deleted {
            name: names[deleted].to_owned(),
            tip: tip(),
        };
        editor.git_branch_changed(seq, outcome);
        assert_eq!(selected(&editor), next, "before the refs came");
        let seq = reread(&mut editor);
        refs.remove(deleted);
        assert!(editor.git_switch_refs(seq, of(&refs)));
        assert_eq!(selected(&editor), next);
    }
}
