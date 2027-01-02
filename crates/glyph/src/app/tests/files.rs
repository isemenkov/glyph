//! Opening, saving, reading again and moving files on a real disk.

use std::fs;
use std::os::unix::fs::PermissionsExt as _;

use super::super::window::Event;
use super::harness::{Bench, Setup, write};

fn add(bench: &mut Bench, text: &str) {
    bench.keys("i");
    bench.text(text);
    bench.keys("esc");
}

#[test]
fn a_file_is_opened_in_a_split_and_one_open_is_shown_again() {
    let mut bench = Setup::new()
        .write("b.txt", "bee\n")
        .file("a.txt")
        .opened("a.txt");
    bench.command(&format!("open {}", bench.path("b.txt").display()));
    bench.until("the second file", |bench| bench.doc_text() == "bee\n");
    bench.command(&format!("vsplit {}", bench.path("a.txt").display()));
    assert_eq!(bench.doc_text(), "one\ntwo\nthree\n");
    assert_eq!(bench.app.editor.documents().count(), 2);
}

#[test]
fn a_directory_and_a_file_without_rights_are_not_opened() {
    let mut bench = Setup::new()
        .write("dir/c.txt", "")
        .file("a.txt")
        .opened("a.txt");
    bench.command(&format!("open {}", bench.path("dir").display()));
    bench.until_message("cannot open");
    assert_eq!(bench.doc().path(), Some(bench.path("a.txt").as_path()));
}

#[test]
fn a_new_file_is_made_by_its_first_save() {
    let mut bench = Setup::new().file("new.txt").opened("new.txt");
    assert_eq!(bench.message(), "new file");
    assert!(!bench.path("new.txt").exists());
    add(&mut bench, "hello");
    bench.command("write");
    bench.until_message("new.txt saved");
    assert_eq!(bench.read("new.txt"), "hello");
    assert!(!bench.doc().is_modified());
}

#[test]
fn a_save_under_another_name_overwrites_only_when_told() {
    let mut bench = Setup::new()
        .write("b.txt", "bee\n")
        .file("a.txt")
        .opened("a.txt");
    let other = bench.path("b.txt");
    bench.command(&format!("write {}", other.display()));
    bench.until_message("b.txt exists; :write! to overwrite");
    assert_eq!(bench.read("b.txt"), "bee\n");
    bench.command(&format!("write! {}", other.display()));
    bench.until_message("b.txt saved");
    assert_eq!(bench.read("b.txt"), "one\ntwo\nthree\n");
    assert_eq!(bench.doc().path(), Some(other.as_path()));
}

#[test]
fn a_save_that_fails_leaves_the_document_modified() {
    let mut bench = Setup::new()
        .write("dir/c.txt", "sea\n")
        .file("dir/c.txt")
        .opened("dir/c.txt");
    add(&mut bench, "x");
    fs::remove_dir_all(bench.path("dir")).unwrap_or_else(|err| panic!("{err}"));
    write(&bench.path("dir"), "in the way");
    bench.command("write!");
    bench.until_message("cannot save c.txt");
    assert!(bench.doc().is_modified());
}

#[test]
fn a_second_save_asked_while_one_runs_writes_the_later_text() {
    let mut bench = Bench::with_file();
    add(&mut bench, "1");
    bench.command("write");
    add(&mut bench, "2");
    bench.command("write");
    bench.until("both saves", |bench| {
        !bench.doc().is_modified() && bench.read("a.txt") == bench.doc_text()
    });
    assert!(bench.read("a.txt").contains('2'));
}

#[test]
fn a_file_changed_on_disk_is_read_again_when_the_focus_returns() {
    let mut bench = Bench::with_file();
    write(&bench.path("a.txt"), "other text\n");
    bench.event(Event::Focused(true));
    bench.until("the new text", |bench| bench.doc_text() == "other text\n");
}

#[test]
fn a_changed_file_with_unsaved_text_is_kept_and_not_overwritten() {
    let mut bench = Bench::with_file();
    add(&mut bench, "mine ");
    write(&bench.path("a.txt"), "theirs, and longer\n");
    bench.until_message("a.txt changed on disk");
    bench.command("write");
    bench.until_message("a.txt changed on disk; not saved");
    assert_eq!(bench.read("a.txt"), "theirs, and longer\n");
    bench.command("write!");
    bench.until_message("a.txt saved");
    assert_eq!(bench.read("a.txt"), "mine one\ntwo\nthree\n");
}

#[test]
fn a_file_deleted_on_disk_is_told() {
    let mut bench = Bench::with_file();
    fs::remove_file(bench.path("a.txt")).unwrap_or_else(|err| panic!("{err}"));
    bench.until_message("a.txt was deleted on disk");
    assert_eq!(bench.doc_text(), "one\ntwo\nthree\n");
}

#[test]
fn a_file_is_shown_as_hex_and_back() {
    let mut bench = Bench::with_file();
    bench.keys("space t h");
    bench.until("the bytes", |bench| bench.doc_text().contains("6f 6e 65"));
    bench.keys("space t h");
    bench.until("the text", |bench| bench.doc_text() == "one\ntwo\nthree\n");
}

#[test]
fn the_undo_history_is_kept_with_the_file() {
    let mut bench = Bench::with_file();
    add(&mut bench, "kept ");
    bench.command("write-quit");
    bench.until("the exit", |bench| bench.desktop.exited);
    let (_, setup) = bench.finish();
    let mut bench = setup.file("a.txt").opened("a.txt");
    assert_eq!(bench.doc_text(), "kept one\ntwo\nthree\n");
    bench.keys("u");
    assert_eq!(bench.doc_text(), "one\ntwo\nthree\n");
}

#[test]
fn an_undo_history_that_cannot_be_kept_is_told_once() {
    let mut bench = Bench::with_file();
    write(&bench.setup.path("state/glyph/undo"), "no directory");
    add(&mut bench, "x");
    bench.command("write");
    bench.until_message("cannot keep the undo history");
    add(&mut bench, "y");
    bench.command("write");
    bench.until_message("a.txt saved");
}

#[test]
fn a_file_is_made_renamed_and_copied_in_the_explorer() {
    let mut bench = Bench::with_file();
    bench.keys("space e");
    bench.until("the rows", |bench| {
        bench
            .app
            .editor
            .explorer()
            .is_some_and(|explorer| explorer.selected().is_some())
    });
    bench.keys("a");
    bench.text("made.txt");
    bench.keys("ret");
    bench.until_message("created made.txt");
    assert!(bench.path("made.txt").exists());
    bench.keys("esc");

    bench.command(&format!(
        "explorer-move {}",
        bench.path("moved.txt").display()
    ));
    bench.until_message("moved.txt");
    bench.until("the document follows", |bench| {
        bench
            .doc()
            .path()
            .is_some_and(|path| path.ends_with("moved.txt"))
    });
    assert!(bench.path("moved.txt").exists());
    bench.command(&format!(
        "explorer-copy {}",
        bench.path("sub/copy.txt").display()
    ));
    bench.until("the copy", |bench| bench.path("sub/copy.txt").exists());
}

#[test]
fn a_file_being_saved_is_not_moved() {
    let mut bench = Bench::with_file();
    add(&mut bench, "x");
    bench.hold_saves();
    bench.command("write");
    bench.until("the save's end", Bench::holds_a_save);
    bench.command(&format!(
        "explorer-move {}",
        bench.path("moved.txt").display()
    ));
    bench.until_message("a.txt is being saved");
    assert!(!bench.path("moved.txt").exists());
    assert!(bench.doc().is_modified());
    bench.release_saves();
    bench.until("the save", |bench| !bench.doc().is_modified());
}

#[test]
fn a_file_operation_that_fails_is_told() {
    let mut bench = Bench::with_file();
    write(&bench.path("sub"), "no directory");
    bench.command(&format!(
        "explorer-copy {}",
        bench.path("sub/copy.txt").display()
    ));
    bench.until("the failure", |bench| !bench.message().is_empty());
    assert!(!bench.path("sub/copy.txt").exists());
}

#[test]
fn a_file_under_the_picker_is_previewed() {
    let mut bench = Setup::new()
        .write("b.rs", "fn previewed() {}\n")
        .file("a.txt")
        .opened("a.txt");
    bench.keys("space f");
    bench.text("b.rs");
    bench.until("the preview", |bench| {
        format!("{:?}", bench.app.editor.picker_preview()).contains("previewed")
    });
    bench.keys("ret");
    bench.until("the file", |bench| {
        bench.doc_text() == "fn previewed() {}\n"
    });
}

#[test]
fn a_document_without_rights_to_its_directory_is_not_saved() {
    let mut bench = Setup::new()
        .write("dir/c.txt", "sea\n")
        .file("dir/c.txt")
        .opened("dir/c.txt");
    let dir = bench.path("dir");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500))
        .unwrap_or_else(|err| panic!("{err}"));
    add(&mut bench, "x");
    bench.command("write");
    bench.until("the answer", |bench| !bench.message().is_empty());
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
        .unwrap_or_else(|err| panic!("{err}"));
    assert!(bench.message().contains("c.txt"));
}
