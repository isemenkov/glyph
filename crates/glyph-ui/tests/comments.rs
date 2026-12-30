#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::time::Instant;

use common::Case;
use glyph_config::{EXPERIMENTS, Experiments};
use glyph_editor::{CommentKind, CommentOn, Invocation, PanelKind, SavedComment, SavedPlace};
use glyph_ui::Hit;
use insta::assert_snapshot;

const TEXT: &str = "fn main() {\n    let tries = 3;\n    send(tries);\n}\n";
const SIZE: (f32, f32) = (420.0, 320.0);

fn saved(kind: CommentKind, line: usize, quote: &str, text: &str) -> SavedComment {
    SavedComment {
        kind,
        on: CommentOn::Lines,
        path: Some(PathBuf::from("/w/net/a.txt")),
        text: text.to_owned(),
        quote: quote.to_owned(),
        lines: line..line + 1,
        place: Some(SavedPlace {
            lines: line..line + 1,
            text: quote.to_owned(),
            around: None,
        }),
    }
}

/// A file of a project with two comments kept from the last run.
fn commented() -> Case {
    let mut case = Case::sized(TEXT, Some("/w/net/a.txt"), SIZE).with_comment_box();
    let mut experiments = Experiments::none(EXPERIMENTS);
    experiments.set("agents", true);
    case.editor.set_experiments(experiments);
    let root = PathBuf::from("/w/net");
    case.editor.set_directories(root.clone(), root);
    case.editor.take_requests();
    let kept = vec![
        saved(
            CommentKind::Change,
            1,
            "    let tries = 3;",
            "Take the count from the settings rather than from a literal here.",
        ),
        saved(CommentKind::Question, 3, "}", "Why?"),
    ];
    case.editor.agent_comments(Path::new("/w/net"), Ok(kept));
    case.editor.take_requests();
    case
}

fn command(case: &mut Case, name: &str) {
    case.editor
        .run(name, Invocation::new(Instant::now()))
        .unwrap_or_else(|err| panic!("{err}"));
}

fn write(case: &mut Case, text: &str) {
    case.editor
        .insert_text(text, Instant::now())
        .unwrap_or_else(|err| panic!("{err}"));
    case.editor.take_requests();
}

#[test]
fn comments_show_wrapped_under_their_lines() {
    assert_snapshot!(commented().snapshot(true));
}

#[test]
fn the_box_lies_over_its_free_rows() {
    let mut case = commented();
    command(&mut case, "exp_agents_ask");
    write(
        &mut case,
        "Is this the only place where the count of the tries is given?",
    );
    assert_snapshot!(case.snapshot(true));
    let caret = case.caret();
    assert!(caret.is_some(), "the input method has no place");
    let text = case.text_area(case.editor.focused());
    let inside = (text.x + 20.0, text.y + 30.0);
    assert_eq!(case.hit(inside), Hit::Popup);
    let mut case = case.keys("ret");
    case.editor.take_requests();
    let _ = case.snapshot(true);
    assert_ne!(case.hit(inside), Hit::Popup);
}

#[test]
fn the_question_to_drop_stands_in_place_of_the_keys() {
    let mut case = commented();
    command(&mut case, "exp_agents_comment_file");
    write(&mut case, "Split it.");
    let mut case = case.keys("esc");
    case.editor.take_requests();
    assert_snapshot!(case.snapshot(true));
}

#[test]
fn the_list_shows_every_comment() {
    let mut case = commented().with_docks();
    command(&mut case, "exp_agents_comments");
    case.resize();
    assert_eq!(
        case.editor
            .panel_of(PanelKind::Comments)
            .map(glyph_editor::Panel::count)
            .as_deref(),
        Some("2 not sent")
    );
    assert_snapshot!(case.snapshot(true));
}
