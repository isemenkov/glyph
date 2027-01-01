//! Searches, file lists and outlines: answered, stopped and failed.

use std::fs;

use super::harness::{Bench, Setup};
use crate::files::walk::Listed;
use crate::outcome::{Outcome, SearchOutcome};

fn two_files() -> Bench {
    Setup::new()
        .write("b.txt", "two again\n")
        .file("a.txt")
        .opened("a.txt")
}

fn note(bench: &Bench) -> String {
    bench
        .app
        .editor
        .picker()
        .and_then(|picker| picker.note().map(str::to_owned))
        .unwrap_or_default()
}

#[test]
fn a_search_goes_to_its_match_and_marks_all() {
    let mut bench = Setup::new()
        .write("a.txt", "one\ntwo\nthree\ntwo\n")
        .file("a.txt")
        .opened("a.txt");
    bench.keys("/");
    bench.text("two");
    bench.keys("ret");
    bench.until("the hits", |bench| bench.app.editor.search_hits().is_some());
    bench.keys("d");
    assert_eq!(bench.doc_text(), "one\n\nthree\ntwo\n");
}

#[test]
fn a_search_given_up_leaves_the_cursor() {
    let mut bench = Bench::with_file();
    bench.keys("/");
    bench.text("three");
    bench.keys("esc");
    assert!(bench.app.search.prompts.is_empty());
    bench.keys("d");
    assert_eq!(bench.doc_text(), "ne\ntwo\nthree\n");
}

#[test]
fn every_file_with_the_text_is_listed() {
    let mut bench = two_files();
    bench.keys("space /");
    bench.text("two");
    bench.until_rows(2);
    bench.text(" again");
    bench.until_rows(1);
    bench.keys("ret");
    bench.until("the file of the match", |bench| {
        bench.doc_text() == "two again\n"
    });
    assert!(bench.app.search.greps.is_empty());
}

#[test]
fn a_bad_pattern_is_told_in_the_picker() {
    let mut bench = two_files();
    bench.keys("space / A-r");
    bench.text("(two");
    bench.until("the reason", |bench| !note(bench).is_empty());
}

#[test]
fn closing_the_picker_stops_its_search_and_list() {
    let mut bench = two_files();
    bench.keys("space /");
    bench.text("two");
    bench.until("the search starts", |bench| {
        !bench.app.search.greps.is_empty()
            || bench.app.editor.picker().is_some_and(|p| !p.is_empty())
    });
    bench.keys("esc");
    assert!(bench.app.search.greps.is_empty());
    bench.keys("space f");
    assert!(!bench.app.search.walks.is_empty());
    bench.keys("esc");
    assert!(bench.app.search.walks.is_empty());
}

#[test]
fn a_list_that_fails_is_told_in_its_picker() {
    let mut bench = two_files();
    bench.keys("space f");
    let picker = bench
        .app
        .editor
        .picker()
        .unwrap_or_else(|| panic!("no picker"))
        .id();
    bench
        .app
        .workers
        .spawner()
        .deliver(Outcome::Search(SearchOutcome::Listed(Listed::Failed {
            picker,
            message: "no such disk".to_owned(),
        })));
    bench.until("the reason", |bench| {
        note(bench).contains("no such disk") || bench.message().contains("no such disk")
    });
    assert!(bench.app.search.walks.is_empty());
}

#[test]
fn a_directory_gone_while_its_explorer_is_open_is_told() {
    let mut bench = Setup::new()
        .write("dir/c.txt", "")
        .file("dir/c.txt")
        .opened("dir/c.txt");
    fs::remove_dir_all(bench.path("dir")).unwrap_or_else(|err| panic!("{err}"));
    bench.keys("space E");
    bench.until("the reason", |bench| {
        bench.message().contains("cannot")
            || bench
                .app
                .editor
                .explorer()
                .is_some_and(|explorer| explorer.error().is_some())
    });
}

#[test]
fn a_document_is_colored_and_outlined_without_a_server() {
    let mut bench = Setup::new()
        .write("m.rs", "fn first() {}\nfn second() {}\n")
        .file("m.rs")
        .opened("m.rs");
    bench.until("the tree", |bench| bench.doc().syntax().is_some());
    bench.keys("space s");
    bench.until_rows(2);
    bench.text("second");
    bench.until_rows(1);
    bench.keys("ret d");
    bench.until("the next parse", |bench| bench.doc().syntax().is_some());
    assert!(bench.doc_text().starts_with("fn first() {}\n"));
    assert_ne!(bench.doc_text(), "fn first() {}\nfn second() {}\n");
}
