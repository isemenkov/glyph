//! Git requests on a repository of their own, from the keys to what the
//! editor shows of the answer.

use glyph_editor::PromptKind;

use super::harness::{Bench, Setup, write};
use crate::git::tests::git;

/// A project with `a.txt` committed as `first`, and what `change` does.
fn repo(change: impl FnOnce(&Setup)) -> Bench {
    let setup = Setup::new().file("a.txt");
    let root = &setup.project;
    git(root, &["init", "-q"]);
    for (key, value) in [
        ("user.name", "t"),
        ("user.email", "t@t"),
        ("commit.gpgsign", "false"),
        ("protocol.file.allow", "always"),
    ] {
        git(root, &["config", key, value]);
    }
    git(root, &["add", "a.txt"]);
    git(root, &["commit", "-qm", "first"]);
    change(&setup);
    setup.opened("a.txt")
}

fn run(bench: &Bench, args: &[&str]) -> String {
    git(&bench.setup.project, args)
}

/// Types the message of the document open and saves it.
fn save_message(bench: &mut Bench, name: &str, text: &str) {
    bench.until("the message file", |bench| {
        bench.doc().path().is_some_and(|path| path.ends_with(name))
    });
    bench.keys("% d i");
    bench.text(text);
    bench.keys("esc");
    bench.command("write");
}

fn hook(setup: &Setup, name: &str, script: &str) {
    super::harness::put_program(&setup.project.join(".git/hooks"), name, script);
}

#[test]
fn a_commit_takes_what_is_staged() {
    let mut bench = repo(|setup| write(&setup.project.join("a.txt"), "one\nnew\n"));
    bench.command("git-add a.txt");
    bench.until_message("staged 1 file");
    bench.keys("space g c");
    save_message(&mut bench, "COMMIT_EDITMSG", "second");
    bench.until_message("committed");
    assert_eq!(run(&bench, &["log", "--format=%s"]).trim(), "second\nfirst");
    assert_eq!(run(&bench, &["status", "--porcelain"]), "");
}

#[test]
fn a_commit_without_staged_changes_is_refused() {
    let mut bench = repo(|_| {});
    bench.keys("space g c");
    bench.until_message("nothing staged");
}

#[test]
fn a_commit_a_hook_refuses_is_told_and_its_message_stays() {
    let mut bench = repo(|setup| {
        write(&setup.project.join("a.txt"), "one\n");
        hook(setup, "pre-commit", "echo not today >&2; exit 1\n");
    });
    bench.command("git-add a.txt");
    bench.until_message("staged 1 file");
    bench.keys("space g c");
    save_message(&mut bench, "COMMIT_EDITMSG", "second");
    bench.until_message("commit failed: not today");
    assert_eq!(run(&bench, &["log", "--format=%s"]).trim(), "first");
    assert!(
        bench
            .doc()
            .path()
            .is_some_and(|path| path.ends_with("COMMIT_EDITMSG"))
    );
}

#[test]
fn a_quit_while_a_commit_fails_is_cancelled() {
    let mut bench = repo(|setup| {
        write(&setup.project.join("a.txt"), "one\n");
        hook(setup, "pre-commit", "sleep 0.3; exit 1\n");
    });
    bench.command("git-add a.txt");
    bench.until_message("staged 1 file");
    bench.keys("space g c");
    save_message(&mut bench, "COMMIT_EDITMSG", "second");
    bench.until("the save", |bench| !bench.doc().is_modified());
    bench.command("quit-all");
    bench.until_message("commit failed");
    assert!(!bench.desktop.exited);
}

#[test]
fn a_file_is_unstaged_in_the_status() {
    let mut bench = repo(|setup| {
        write(&setup.project.join("a.txt"), "one\n");
        git(&setup.project, &["add", "a.txt"]);
    });
    bench.keys("space g g");
    bench.until("the status", |bench| bench.app.editor.picker().is_some());
    bench.keys("A-u");
    bench.until_message("unstaged 1 file");
    assert_eq!(run(&bench, &["diff", "--cached", "--name-only"]), "");
    bench.keys("esc");
    bench.command("git-unstage");
    bench.until("the refusal", |bench| !bench.message().is_empty());
}

#[test]
fn a_hunk_is_staged_from_the_document() {
    let mut bench = repo(|setup| write(&setup.project.join("a.txt"), "ONE\ntwo\nthree\n"));
    bench.until("the changes", |bench| {
        bench
            .doc()
            .git_changes()
            .is_some_and(|changes| !changes.hunks_in(0..1).is_empty())
    });
    bench.keys("space g s");
    bench.until("the index", |bench| {
        run(bench, &["diff", "--cached", "--name-only"]).trim() == "a.txt"
    });
}

#[test]
fn the_log_shows_a_commit_and_its_files() {
    let mut bench = repo(|setup| {
        write(&setup.project.join("a.txt"), "one\n");
        git(&setup.project, &["commit", "-qam", "second"]);
    });
    bench.keys("space g l");
    bench.until("the log", |bench| bench.doc_text().contains("first"));
    bench.keys("d");
    bench.until_rows(1);
    bench.keys("ret");
    bench.until("the file of the commit", |bench| {
        bench.doc_text().contains("one") && !bench.doc_text().contains("first")
    });
}

#[test]
fn the_log_follows_a_commit_made_outside() {
    let mut bench = repo(|_| {});
    bench.keys("space g l");
    bench.until("the log", |bench| bench.doc_text().contains("first"));
    run(&bench, &["commit", "--allow-empty", "-qm", "outside"]);
    bench.until("the new commit", |bench| {
        bench.doc_text().contains("outside")
    });
}

#[test]
fn a_commit_is_reworded_from_the_log() {
    let mut bench = repo(|_| {});
    bench.keys("space g l");
    bench.until("the log", |bench| bench.doc_text().contains("first"));
    bench.keys("R");
    save_message(&mut bench, "REWORD_EDITMSG", "better");
    bench.until_message("reworded");
    assert_eq!(run(&bench, &["log", "--format=%s"]).trim(), "better");
}

#[test]
fn a_reword_without_a_message_changes_nothing() {
    let mut bench = repo(|_| {});
    bench.keys("space g l");
    bench.until("the log", |bench| bench.doc_text().contains("first"));
    bench.keys("R");
    save_message(&mut bench, "REWORD_EDITMSG", " ");
    bench.until_message("empty message, not reworded");
    assert_eq!(run(&bench, &["log", "--format=%s"]).trim(), "first");
}

#[test]
fn a_branch_is_made_switched_from_renamed_and_deleted() {
    let mut bench = repo(|setup| {
        git(&setup.project, &["branch", "-M", "main"]);
    });
    bench.keys("space g B");
    bench.text("topic");
    bench.keys("ret");
    bench.until_message("created and switched to topic");
    bench.keys("space g b");
    bench.until_rows(2);
    bench.text("main");
    bench.until_rows(1);
    bench.keys("ret");
    bench.until_message("switched to main");

    bench.keys("space g b");
    bench.until_rows(2);
    bench.text("topic");
    bench.until_rows(1);
    bench.keys("A-r");
    bench.until("the name", |bench| bench.prompts(|_| true));
    bench.typed("2");
    bench.keys("ret");
    bench.until_message("renamed topic to topic2");

    bench.keys("esc space g b");
    bench.until_rows(2);
    bench.text("topic2");
    bench.until_rows(1);
    bench.keys("A-d");
    bench.until("the question", |bench| bench.prompts(|_| true));
    bench.keys("y");
    bench.until_message("deleted topic2");
    assert_eq!(
        run(&bench, &["branch", "--format=%(refname:short)"]).trim(),
        "main"
    );
}

#[test]
fn a_branch_that_exists_is_not_made() {
    let mut bench = repo(|setup| {
        git(&setup.project, &["branch", "topic"]);
    });
    bench.keys("space g B");
    bench.text("topic");
    bench.keys("ret");
    bench.until_message("branch topic exists");
}

#[test]
fn changes_are_stashed_and_popped() {
    let mut bench = repo(|setup| write(&setup.project.join("a.txt"), "changed\n"));
    assert_eq!(bench.doc_text(), "changed\n");
    bench.keys("space g z");
    bench.until("the message", |bench| bench.prompts(|_| true));
    bench.keys("ret");
    bench.until_message("stashed the changes");
    bench.until("the file as committed", |bench| {
        bench.doc_text() == "one\ntwo\nthree\n"
    });
    bench.keys("space g Z");
    bench.until_rows(1);
    bench.keys("A-P");
    bench.until_message("stash popped");
    bench.until("the file changed again", |bench| {
        bench.doc_text() == "changed\n"
    });
    bench.keys("space g Z");
    bench.until_message("no stashes");
}

#[test]
fn a_stash_that_fails_and_one_with_nothing_are_told() {
    let mut bench = repo(|_| {});
    bench.keys("space g z");
    bench.until("the message", |bench| bench.prompts(|_| true));
    bench.keys("ret");
    bench.until_message("no changes to stash");
    write(&bench.path("a.txt"), "changed\n");
    bench.until("the change", |bench| bench.doc_text() == "changed\n");
    write(&bench.path(".git/index.lock"), "");
    bench.keys("space g z");
    bench.until("the message", |bench| bench.prompts(|_| true));
    bench.keys("ret");
    bench.until_message("git stash failed");
    assert_eq!(bench.read("a.txt"), "changed\n");
}

#[test]
fn commits_are_pushed_and_fetched_and_pulled() {
    let mut bench = repo(|setup| {
        let remote = setup.path("remote.git");
        let remote = remote.display().to_string();
        git(&setup.project, &["branch", "-M", "main"]);
        git(&setup.project, &["clone", "-q", "--bare", ".", &remote]);
        git(&setup.project, &["remote", "add", "origin", &remote]);
        git(&setup.project, &["fetch", "-q"]);
        git(&setup.project, &["branch", "-u", "origin/main"]);
        git(
            &setup.project,
            &["commit", "--allow-empty", "-qm", "second"],
        );
    });
    bench.keys("space g P");
    bench.until_message("pushed to origin");
    bench.keys("space g f");
    bench.until_message("fetched");
    bench.keys("space g p");
    bench.until_message("already up to date");
}

#[test]
fn a_push_without_a_remote_is_told() {
    let mut bench = repo(|_| {});
    bench.keys("space g P");
    bench.until_message("no remote to push to");
}

#[test]
fn a_merge_is_aborted_once_confirmed() {
    let mut bench = repo(|setup| {
        let root = &setup.project;
        git(root, &["branch", "-M", "main"]);
        git(root, &["switch", "-qc", "topic"]);
        write(&root.join("a.txt"), "topic\n");
        git(root, &["commit", "-qam", "topic"]);
        git(root, &["switch", "-q", "main"]);
        git(root, &["merge", "-q", "--no-ff", "--no-commit", "topic"]);
    });
    bench.keys("space g A");
    bench.until("the question", |bench| {
        bench.prompts(|kind| *kind == PromptKind::GitAbort)
    });
    bench.keys("y");
    bench.until_message("merge aborted");
    bench.until("the file as before", |bench| {
        bench.doc_text() == "one\ntwo\nthree\n"
    });
}

#[test]
fn the_blame_of_a_line_is_shown() {
    let mut bench = repo(|_| {});
    bench.until("the repository", |bench| {
        bench.doc().git_changes().is_some()
    });
    bench.keys("space g a");
    bench.until("the blame", |bench| bench.app.editor.popups().is_open());
}
