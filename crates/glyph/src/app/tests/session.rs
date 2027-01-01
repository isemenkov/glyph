//! What a start restores, recovers after a crash and reads from the
//! config.

use std::fs;
use std::path::PathBuf;

use glyph_editor::PromptKind;

use super::harness::{Bench, Setup, write};

fn left(mut bench: Bench) -> Setup {
    bench.command("quit-all!");
    bench.until("the exit", |bench| bench.desktop.exited);
    let (ended, setup) = bench.finish();
    assert_eq!(ended, Ok(()));
    setup
}

/// A session that died with `text` unsaved in `path`, or in a scratch
/// document.
fn crashed(setup: Setup, path: Option<PathBuf>, text: &str) -> Setup {
    let dir = setup.path("state/glyph/recovery/1-dead");
    let path = path.map_or_else(|| "-".to_owned(), |path| path.display().to_string());
    write(&dir.join("lock"), "");
    write(
        &dir.join("1.txt"),
        &format!("glyph-recovery 1\npath {path}\nencoding UTF-8\nwritten-ms 1\n\n{text}"),
    );
    setup
}

fn offered(setup: Setup) -> Bench {
    let mut bench = setup.start();
    bench.until("the offer", |bench| {
        bench.prompts(|kind| *kind == PromptKind::Recover)
    });
    bench
}

#[test]
fn a_start_without_a_file_restores_the_session() {
    let mut bench = Setup::new().start();
    assert!(bench.app.editor.dashboard().is_some());
    bench.command(&format!("open {}", bench.path("a.txt").display()));
    bench.until("the file", |bench| bench.doc_text() == "one\ntwo\nthree\n");
    bench.keys("j j");
    let setup = left(bench);
    let bench = setup.opened("a.txt");
    assert_eq!(bench.doc_text(), "one\ntwo\nthree\n");
    assert!(bench.app.editor.dashboard().is_none());
}

#[test]
fn a_file_of_the_session_that_is_gone_leaves_the_dashboard() {
    let mut bench = Setup::new().start();
    bench.command(&format!("open {}", bench.path("a.txt").display()));
    bench.until("the file", |bench| bench.doc_text() == "one\ntwo\nthree\n");
    let setup = left(bench);
    fs::remove_file(setup.project.join("a.txt")).unwrap_or_else(|err| panic!("{err}"));
    let mut bench = setup.start();
    bench.until("the end of restoring", |bench| {
        !bench.app.editor.is_restoring()
    });
    assert!(bench.app.editor.dashboard().is_some());
}

#[test]
fn a_recovered_document_comes_back_modified() {
    let setup = Setup::new().file("a.txt");
    let path = setup.project.join("a.txt");
    let mut bench = offered(crashed(setup, Some(path), "one\nlost\nthree\n"));
    bench.keys("y");
    bench.until_message("restored 1 document");
    assert_eq!(bench.doc_text(), "one\nlost\nthree\n");
    assert!(bench.doc().is_modified());
    assert_eq!(bench.read("a.txt"), "one\ntwo\nthree\n");
}

#[test]
fn a_recovered_document_already_on_disk_is_not_restored() {
    let setup = Setup::new().file("a.txt");
    let path = setup.project.join("a.txt");
    let mut bench = offered(crashed(setup, Some(path), "one\ntwo\nthree\n"));
    bench.keys("y");
    bench.until_message("already saved");
    assert!(!bench.doc().is_modified());
}

#[test]
fn a_refused_recovery_removes_what_it_offered() {
    let mut bench = offered(crashed(Setup::new(), None, "scratch text"));
    let dir = bench.setup.path("state/glyph/recovery/1-dead");
    bench.keys("n");
    bench.until("the files gone", |_| !dir.exists());
    bench.command("recover");
    bench.until_message("nothing to recover");
}

#[test]
fn a_recovery_put_off_is_offered_again_when_asked() {
    let mut bench = offered(crashed(Setup::new(), None, "scratch text"));
    bench.keys("esc");
    assert!(!bench.prompts(|_| true));
    bench.command("recover");
    bench.until("the offer", |bench| {
        bench.prompts(|kind| *kind == PromptKind::Recover)
    });
    bench.keys("y");
    bench.until_message("restored 1 document");
    assert_eq!(bench.doc_text(), "scratch text");
}

#[test]
fn a_config_read_again_changes_what_is_in_use() {
    let mut bench = Bench::with_file();
    bench.command("config-reload");
    bench.until("the first reload", |bench| !bench.message().is_empty());
    bench.command("config-reload");
    bench.until_message("config unchanged");
    write(
        &bench.setup.path("config/glyph/config.toml"),
        "scroll-lines = 7\nmouse = false\nfont-size = 20.0\n",
    );
    bench.until("the watched change", |bench| {
        (bench.app.scroll_lines, bench.app.pointer_on) == (7, false)
    });
}

#[test]
fn a_broken_config_is_told_and_the_old_one_stays() {
    let mut bench = Setup::new()
        .config("scroll-lines = 7\n")
        .file("a.txt")
        .opened("a.txt");
    assert_eq!(bench.app.scroll_lines, 7);
    write(
        &bench.setup.path("config/glyph/config.toml"),
        "scroll-lines = \n",
    );
    bench.command("config-reload");
    bench.until_message("config.toml");
    assert_eq!(bench.app.scroll_lines, 7);
}

#[test]
fn a_broken_config_at_the_start_is_told() {
    let bench = Setup::new().config("no-such-key = 1\n").start();
    assert!(
        bench.message().contains("no-such-key"),
        "{}",
        bench.message()
    );
}

#[test]
fn a_setting_is_shown_changed_and_taken_back() {
    let mut bench = Bench::with_file();
    bench.command("set scroll-lines");
    assert_eq!(bench.message(), "scroll-lines 3");
    bench.command("set scroll-lines 9");
    assert_eq!(bench.message(), "scroll-lines 9");
    assert_eq!(bench.app.scroll_lines, 9);
    bench.command("set! scroll-lines");
    assert_eq!(bench.app.scroll_lines, 3);
    bench.command("set! scroll-lines");
    assert_eq!(bench.message(), "scroll-lines was not changed with :set");
    bench.command("set scroll-lines many");
    assert_eq!(bench.app.scroll_lines, 3);
}

#[test]
fn a_dock_takes_the_size_set() {
    let mut bench = Bench::with_file();
    for side in ["left", "right", "bottom"] {
        bench.command(&format!("set panels.{side}-size 25"));
        assert_eq!(bench.message(), format!("panels.{side}-size 25"));
    }
}

#[test]
fn a_theme_is_read_from_its_file_or_refused() {
    let setup = Setup::new().file("a.txt");
    write(
        &setup.path("config/glyph/themes/mine.toml"),
        "[ui]\nbackground = \"#010203\"\n",
    );
    write(&setup.path("config/glyph/themes/bad.toml"), "[ui\n");
    let mut bench = setup.opened("a.txt");
    bench.command("theme mine");
    bench.until("the theme", |bench| bench.app.editor.theme_name() == "mine");
    bench.command("theme bad");
    bench.until_message("bad");
    assert_eq!(bench.app.editor.theme_name(), "mine");
    bench.command("set theme none-such");
    assert_eq!(bench.message(), "no theme named none-such");
}
