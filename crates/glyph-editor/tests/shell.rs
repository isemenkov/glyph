use std::path::PathBuf;
use std::time::Instant;

use glyph_core::{Rope, Selection};
use glyph_editor::{
    Document, Editor, EditorError, FileText, Mode, Place, PromptKind, ReadOnly, Request,
    ShellAction, ShellOutput, ShellRequest,
};
use glyph_remote::Target;

use crate::common::{file_editor, keys, state, try_keys};

const N: Mode = Mode::Normal;

/// A run asked for: its job, line, directory, inputs and whether its
/// output is wanted.
type Asked = (u64, String, PathBuf, Vec<Option<String>>, bool);

fn asked(editor: &mut Editor) -> Vec<Asked> {
    editor
        .take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Shell(ShellRequest::Run {
                job,
                line,
                dir,
                inputs,
                output,
            }) => {
                let inputs = inputs
                    .into_iter()
                    .map(|input| input.map(|text| text.to_string()))
                    .collect();
                Some((job, line, dir, inputs, output))
            }
            _ => None,
        })
        .collect()
}

fn stopped(editor: &mut Editor) -> Vec<u64> {
    editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Shell(ShellRequest::Stop { jobs }) => Some(jobs),
            _ => None,
        })
        .unwrap_or_default()
}

fn editor(mode: Mode, before: &str) -> Editor {
    let mut editor = file_editor(mode, before, "/w/notes.txt");
    editor.set_directories(PathBuf::from("/w/src"), PathBuf::from("/w"));
    editor
}

/// Types `key`, a command line and `ret`; the job it asked for with what
/// its runs read.
fn start(editor: &mut Editor, key: &str) -> (u64, Vec<Option<String>>) {
    keys(editor, &format!("{key} c m d ret"));
    let mut runs = asked(editor);
    assert_eq!(runs.len(), 1, "{runs:?}");
    let (job, line, dir, inputs, _) = runs.remove(0);
    assert_eq!((line.as_str(), dir), ("cmd", PathBuf::from("/w")));
    (job, inputs)
}

fn printed(texts: &[&str]) -> ShellOutput {
    ShellOutput {
        texts: texts.iter().map(|&text| text.to_owned()).collect(),
        lossy: false,
    }
}

fn some(texts: &[&str]) -> Vec<Option<String>> {
    texts.iter().map(|&text| Some(text.to_owned())).collect()
}

/// `key` in `mode` on `before`, answered with `outputs`.
fn check_in(mode: Mode, before: &str, key: &str, outputs: &[&str], after: &str) -> Editor {
    let mut e = editor(mode, before);
    let (job, _) = start(&mut e, key);
    e.shell_result(job, Ok(printed(outputs)), Instant::now());
    assert_eq!(state(&e), after, "{key} on {before:?}");
    assert_eq!(e.mode(), mode, "{key} on {before:?}");
    e
}

fn check(before: &str, key: &str, outputs: &[&str], after: &str) -> Editor {
    check_in(N, before, key, outputs, after)
}

fn revisions(e: &Editor) -> usize {
    e.focused_document().history().revision_count()
}

#[test]
fn pipe_replaces_each_selection_with_its_own_output() {
    let mut e = editor(N, "#[c\na\nb\n|]#d");
    let (job, inputs) = start(&mut e, "|");
    assert_eq!(inputs, some(&["c\na\nb\n"]));
    e.shell_result(job, Ok(printed(&["a\nb\nc\n"])), Instant::now());
    assert_eq!(state(&e), "#[a\nb\nc\n|]#d");

    let mut e = editor(N, "#(on|)# x #[|two]#");
    let (job, inputs) = start(&mut e, "|");
    assert_eq!(inputs, some(&["on", "two"]));
    e.shell_result(job, Ok(printed(&["1234\n", "56\n"])), Instant::now());
    assert_eq!(state(&e), "#(1234|)# x #[|56]#");
    assert_eq!(revisions(&e), 2);
    keys(&mut e, "u");
    assert_eq!(
        e.focused_document().text().to_string(),
        "on x two",
        "one undo step"
    );
}

#[test]
fn a_break_at_the_end_stays_only_when_the_selection_had_one() {
    check("#[ab|]#c", "|", &["xy\n"], "#[xy|]#c");
    check("#[ab|]#c", "|", &["xy\n\n"], "#[xy\n|]#c");
    check("#[ab\n|]#c", "|", &["xy\n"], "#[xy\n|]#c");
    check("#[ab\n|]#c", "|", &["xy"], "#[xy|]#c");
    check("#[ab|]#\r\nc", "|", &["x\ny\r\n"], "#[x\r\ny|]#\r\nc");
}

#[test]
fn pipe_with_no_output_deletes() {
    check("#[ab|]#c", "|", &[""], "#[c|]#");
}

#[test]
fn the_same_output_is_no_change() {
    let e = check("#[ab|]#c", "|", &["ab"], "#[ab|]#c");
    assert_eq!(revisions(&e), 1);
    assert!(!e.focused_document().is_modified());
}

#[test]
fn output_goes_before_and_after_each_selection() {
    let mut e = editor(N, "#[ab|]# #(cd|)#");
    let (job, inputs) = start(&mut e, "!");
    assert_eq!(inputs, [None, None]);
    e.shell_result(job, Ok(printed(&["hi\n", "yo\n"])), Instant::now());
    assert_eq!(state(&e), "#[hi|]#ab #(yo|)#cd");
    check(
        "#[ab|]# #(cd|)#",
        "A-!",
        &["hi\n", "yo\n"],
        "ab#[hi|]# cd#(yo|)#",
    );
    check("#[ab|]# #(cd|)#", "A-!", &["", "yo\n"], "#[ab|]# cd#(yo|)#");
    check("#[|]#", "!", &["hi\n"], "#[hi|]#");
    check_in(Mode::Select, "#[ab|]#c", "|", &["xyz"], "#[xyz|]#c");
    let e = check("#[ab|]#", "!", &["\n"], "#[ab|]#");
    assert_eq!(e.message(), None);
    let e = check("#[ab|]#", "!", &[""], "#[ab|]#");
    assert_eq!(e.message(), Some("the command printed nothing"));
}

#[test]
fn pipe_to_keeps_the_text() {
    let mut e = editor(N, "#[ab|]#c");
    keys(&mut e, "A-| c m d ret");
    let runs = asked(&mut e);
    let (job, _, _, inputs, output) = &runs[0];
    assert_eq!(*inputs, some(&["ab"]));
    assert!(!output);
    e.shell_result(*job, Ok(printed(&[""])), Instant::now());
    assert_eq!(state(&e), "#[ab|]#c");
    assert_eq!(revisions(&e), 1);
}

#[test]
fn a_failure_changes_nothing_and_says_why() {
    let mut e = editor(N, "#[ab|]#c");
    let (job, _) = start(&mut e, "|");
    e.shell_result(job, Err("sort: bad".to_owned()), Instant::now());
    assert_eq!(state(&e), "#[ab|]#c");
    assert_eq!(e.message(), Some("sort: bad"));
}

#[test]
fn replaced_bytes_are_told() {
    let mut e = editor(N, "#[ab|]#c");
    let (job, _) = start(&mut e, "|");
    let output = ShellOutput {
        texts: vec!["\u{fffd}".to_owned()],
        lossy: true,
    };
    e.shell_result(job, Ok(output), Instant::now());
    assert_eq!(state(&e), "#[\u{fffd}|]#c");
    assert_eq!(
        e.message(),
        Some("the output was not UTF-8, its bad bytes were replaced")
    );
}

#[test]
fn an_edit_meanwhile_drops_the_output() {
    let mut e = editor(N, "#[ab|]#c");
    let (job, _) = start(&mut e, "|");
    keys(&mut e, "d");
    e.shell_result(job, Ok(printed(&["x"])), Instant::now());
    assert_eq!(state(&e), "#[c|]#");
    assert_eq!(
        e.message(),
        Some("output not used: the document changed while the command ran")
    );
}

#[test]
fn a_moved_cursor_stays_where_it_is() {
    let mut e = editor(N, "#[ab|]#cde");
    let (job, _) = start(&mut e, "|");
    keys(&mut e, "l l");
    assert_eq!(state(&e), "abc#[d|]#e");
    e.shell_result(job, Ok(printed(&["wxyz"])), Instant::now());
    assert_eq!(state(&e), "wxyzc#[d|]#e");
}

#[test]
fn escape_and_control_c_stop_the_command() {
    for key in ["esc", "C-c"] {
        let mut e = editor(N, "#[ab|]#c");
        let (job, _) = start(&mut e, "|");
        keys(&mut e, key);
        assert_eq!(stopped(&mut e), [job], "{key}");
        assert_eq!(e.message(), Some("stopped"));
        e.shell_result(job, Ok(printed(&["x"])), Instant::now());
        assert_eq!(state(&e), "#[ab|]#c", "{key}");
        assert_eq!(e.message(), Some("stopped"), "{key}");
        try_keys(&mut e, key).ok();
        assert_eq!(stopped(&mut e), Vec::<u64>::new(), "{key}");
    }
    let mut e = editor(N, "#[ab|]#c");
    let (job, _) = start(&mut e, "A-|");
    keys(&mut e, "i esc");
    assert_eq!(e.mode(), N);
    assert_eq!(stopped(&mut e), [job]);
}

#[test]
fn leaving_the_project_stops_the_command() {
    let mut e = editor(N, "#[ab|]#c");
    let (job, _) = start(&mut e, "|");
    e.leave_project();
    assert_eq!(stopped(&mut e), [job]);
}

#[test]
fn the_prompt_has_a_history_of_its_own() {
    let mut e = editor(N, "#[ab|]#c");
    keys(&mut e, "|");
    assert_eq!(
        e.prompt().map(|prompt| prompt.kind().clone()),
        Some(PromptKind::Shell(ShellAction::Pipe))
    );
    keys(&mut e, "ret");
    assert_eq!(asked(&mut e), [], "a blank line runs nothing");
    start(&mut e, "|");
    keys(&mut e, "! up");
    assert_eq!(e.prompt().map(glyph_editor::Prompt::input), Some("cmd"));
    keys(&mut e, "tab esc");
    assert_eq!(e.history().count(), 0);
    let state = e.history_state();
    assert_eq!(state.history.shell, ["cmd"]);
    let mut next = editor(N, "#[ab|]#c");
    next.seed_history(state.history);
    keys(&mut next, "A-! up");
    assert_eq!(next.prompt().map(glyph_editor::Prompt::input), Some("cmd"));
}

#[test]
fn a_read_only_document_can_only_be_read() {
    let mut e = editor(N, "#[ab|]#c");
    let file = FileText {
        read_only: Some(ReadOnly::Binary),
        ..FileText::new(Rope::from_str("text"))
    };
    e.open_file(PathBuf::from("/w/fixed.txt"), file, Place::Focused);
    assert!(e.focused_document().read_only().is_some());
    for key in ["|", "!", "A-!"] {
        assert!(matches!(
            try_keys(&mut e, key),
            Err(EditorError::ReadOnly(_))
        ));
        assert!(e.prompt().is_none());
    }
    start(&mut e, "A-|");
}

#[test]
fn a_remote_glyph_runs_it_here_in_the_home_directory() {
    let mut e = editor(N, "#[ab|]#c");
    let target = Target::parse(b"ssh://box").unwrap_or_else(|err| panic!("{err}"));
    e.set_remote(Some(&target));
    e.set_home(Some(PathBuf::from("/home/me")));
    keys(&mut e, "| c m d ret");
    let runs = asked(&mut e);
    assert_eq!(runs[0].2, PathBuf::from("/home/me"));
    assert_eq!(
        e.message(),
        Some("running on this machine in ~, not on box")
    );
    assert!(
        !e.document(e.focused_view().document())
            .is_ok_and(Document::is_modified)
    );
}

#[test]
fn repeat_keeps_the_change_before_the_command() {
    let mut e = editor(N, "#[a|]#bcdef");
    keys(&mut e, "d");
    let (job, _) = start(&mut e, "|");
    e.shell_result(job, Ok(printed(&["x"])), Instant::now());
    keys(&mut e, ".");
    assert_eq!(e.focused_document().text().to_string(), "cdef");
}

#[test]
fn an_empty_range_after_a_line_break_takes_no_break() {
    check("a\n#[|]#", "|", &["hi\n"], "a\n#[hi|]#");
}

#[test]
fn every_prompt_says_what_becomes_of_the_output() {
    for (key, label) in [
        ("|", "pipe: "),
        ("A-|", "pipe-to: "),
        ("!", "insert-output: "),
        ("A-!", "append-output: "),
    ] {
        let mut e = editor(N, "#[ab|]#c");
        keys(&mut e, key);
        assert_eq!(e.prompt().map(glyph_editor::Prompt::label), Some(label));
    }
}

#[test]
fn two_commands_at_once_each_get_their_own_output() {
    let mut e = editor(N, "#[ab|]# cd");
    let (first, _) = start(&mut e, "|");
    e.set_selection(e.focused(), Selection::single(3, 5))
        .unwrap_or_else(|err| panic!("{err}"));
    let (second, inputs) = start(&mut e, "A-|");
    assert_eq!(inputs, some(&["cd"]));
    assert_ne!(first, second);
    e.shell_result(second, Ok(printed(&[""])), Instant::now());
    assert_eq!(e.focused_document().text().to_string(), "ab cd");
    e.shell_result(first, Ok(printed(&["xy"])), Instant::now());
    assert_eq!(e.focused_document().text().to_string(), "xy cd");
}
