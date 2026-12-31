use std::ops::Range;

use glyph_core::{ChangeSet, Edit, Rope, Selection, Transaction};
use glyph_editor::{
    CommentKind, CommentOn, FileChange, FileText, PanelKind, Place, SavedComment, SavedPlace,
    SelectionTarget,
};

use super::review::{base, changed, snapshot};
use super::*;
use crate::git_hunks::hunk_editor;

const HEAD: &str = "\
I reviewed your changes. Handle every numbered comment.
- change: edit the files as asked.
- question: answer it and do not edit any file for it.
Line numbers are those of the files as they are now. Where a number and
the quoted text disagree, trust the text. Answer by number.";

const NET: &str = "/w/src/net.rs";
const TEXT: &str = "fn a() {\n    one();\n}\nfn b() {\n    two();\n}\n";

impl Talk {
    /// `text` open as the file at `path` in the focused view.
    pub(super) fn file(&mut self, path: &str, text: &str) -> DocumentId {
        let text = FileText::new(Rope::from_str(text));
        let document = self
            .editor
            .open_file(PathBuf::from(path), text, Place::Focused);
        let view = self.editor.focused();
        self.editor
            .set_view_size(view, 40, 80)
            .unwrap_or_else(|err| panic!("{err}"));
        self.editor.take_requests();
        document
    }

    pub(super) fn new_with(path: &str, text: &str) -> (Self, DocumentId) {
        let mut talk = Self::new();
        assert_eq!(talk.loaded(Vec::new()), []);
        let document = talk.file(path, text);
        (talk, document)
    }

    /// Answers the reading of the kept comments.
    fn loaded(&mut self, comments: Vec<SavedComment>) -> Vec<AgentRequest> {
        self.editor.agent_comments(Path::new(ROOT), Ok(comments));
        self.requests()
    }

    pub(super) fn select(&mut self, lines: Range<usize>) {
        let text = self.editor.focused_document().text().clone();
        let (from, to) = (text.line_to_char(lines.start), text.line_to_char(lines.end));
        let view = self.editor.focused();
        self.editor
            .set_selection(view, Selection::single(from, to))
            .unwrap_or_else(|err| panic!("{err}"));
    }

    pub(super) fn do_command(&mut self, name: &str) {
        run(&mut self.editor, name, 1, self.now);
    }

    /// `text` kept as a comment made by `command` on `lines`.
    fn comments(&mut self, command: &str, lines: Range<usize>, text: &str) {
        self.select(lines);
        self.do_command(command);
        self.write(text);
        self.keys("ret");
        assert!(self.editor.comment_box().is_none());
    }

    pub(super) fn write(&mut self, text: &str) {
        for (n, line) in text.split('\n').enumerate() {
            if n > 0 {
                self.keys("A-ret");
            }
            if !line.is_empty() {
                let typed = self.editor.insert_text(line, self.now);
                assert_eq!(typed, Ok(true));
            }
        }
    }

    /// The comment rows of the focused view, each block after its line.
    pub(super) fn comment_rows(&mut self) -> Vec<String> {
        self.editor.take_requests();
        let view = self.editor.focused_view();
        view.rows()
            .blocks()
            .iter()
            .flat_map(|block| {
                block
                    .rows
                    .iter()
                    .map(|row| format!("{}{}", block.line, row.sketch()))
            })
            .collect()
    }

    fn list(&mut self) -> Vec<String> {
        self.editor.settle_panels();
        self.editor
            .panel_of(PanelKind::Comments)
            .map_or_default(|panel| {
                panel
                    .list()
                    .rows()
                    .iter()
                    .map(|row| format!("{} | {} | {}", row.right, row.label, row.detail))
                    .collect()
            })
    }

    pub(super) fn edit(&mut self, document: DocumentId, from: usize, to: usize, text: &str) {
        self.now += PAUSE;
        let view = self
            .editor
            .views()
            .find(|(_, view)| view.document() == document)
            .unwrap_or_else(|| panic!("not shown"))
            .0;
        let len = self
            .editor
            .document(document)
            .map_or(0, |doc| doc.text().len_chars());
        let changes = ChangeSet::from_edits(len, [Edit::replace(from, to, text)])
            .unwrap_or_else(|err| panic!("{err}"));
        let tx = Transaction::new(changes);
        self.editor
            .apply(view, &tx, self.now)
            .unwrap_or_else(|err| panic!("{err}"));
    }

    fn kept(&mut self) -> Vec<SavedComment> {
        match self.requests().pop() {
            Some(AgentRequest::KeepComments { root, comments }) => {
                assert_eq!(root, Path::new(ROOT));
                comments
            }
            other => panic!("{other:?}"),
        }
    }

    /// What was sent after the head of a message of comments.
    fn told(&mut self) -> String {
        let mut sent = Vec::new();
        for request in std::iter::from_fn(|| Some(self.requests()).filter(|all| !all.is_empty()))
            .flatten()
            .collect::<Vec<_>>()
        {
            match request {
                AgentRequest::Send { message, .. } => sent.push(message),
                AgentRequest::Snapshot { step, .. } => {
                    self.editor.agent_snapshot(step, Err("not here".to_owned()));
                    sent.extend(
                        self.requests()
                            .into_iter()
                            .filter_map(|request| match request {
                                AgentRequest::Send { message, .. } => Some(message),
                                _ => None,
                            }),
                    );
                }
                _ => {}
            }
        }
        assert_eq!(sent.len(), 1, "{:?}", self.editor.message());
        let said = self.said();
        let quoted: String = said
            .lines()
            .filter_map(|line| line.strip_prefix('>'))
            .flat_map(|line| [line.strip_prefix(' ').unwrap_or(line), "\n"])
            .collect();
        let start = quoted.rfind(HEAD).unwrap_or_else(|| panic!("{said}"));
        let text = quoted[start..].trim_end().to_owned();
        assert_eq!(sent[0], glyph_agent::prompt(&text));
        text[HEAD.len()..].to_owned()
    }

    fn says(&self) -> &str {
        self.editor.message().unwrap_or_default()
    }
}

#[test]
fn a_comment_shows_under_its_lines() {
    let (mut talk, _) = Talk::new_with(NET, TEXT);
    talk.comments(
        "exp_agents_comment",
        1..2,
        "Take it from the config.\nNot here.",
    );
    talk.comments("exp_agents_ask", 3..5, "Why?");
    assert_eq!(
        talk.comment_rows(),
        [
            "2│ 1  change · not sent",
            "2│ Take it from the config.",
            "2│ Not here.",
            "5│ 2  question · not sent",
            "5│ Why?",
        ]
    );
}

#[test]
fn a_long_comment_wraps_in_a_narrow_view() {
    let (mut talk, _) = Talk::new_with(NET, TEXT);
    let view = talk.editor.focused();
    assert_eq!(talk.editor.set_view_size(view, 40, 30), Ok(()));
    talk.comments(
        "exp_agents_comment",
        0..1,
        "Take the count from the config, not a literal.",
    );
    assert_eq!(
        talk.comment_rows(),
        [
            "1│ 1  change · not sent",
            "1│ Take the count from the",
            "1│ config, not a literal.",
        ]
    );
}

#[test]
fn a_comment_on_the_file_shows_above_it() {
    let (mut talk, _) = Talk::new_with(NET, TEXT);
    talk.do_command("exp_agents_comment_file");
    assert_eq!(talk.editor.comment_box().map(|shown| shown.line), Some(0));
    talk.write("Split it.");
    talk.keys("ret");
    assert_eq!(
        talk.comment_rows(),
        ["0│ 1  change · not sent · whole file", "0│ Split it."]
    );
}

#[test]
fn the_box_takes_its_keys() {
    let (mut talk, _) = Talk::new_with(NET, TEXT);
    talk.select(1..2);
    talk.do_command("exp_agents_comment");
    talk.editor.take_requests();
    let shown = |talk: &Talk| {
        talk.editor
            .comment_box()
            .unwrap_or_else(|| panic!("no box"))
    };
    assert_eq!(shown(&talk).title, "comment · change");
    assert_eq!((shown(&talk).line, shown(&talk).index), (2, 0));
    talk.write("one\ntwo three");
    assert_eq!(shown(&talk).rows, ["one", "two three"]);
    assert_eq!(shown(&talk).caret, (1, 9));
    talk.keys("up");
    assert_eq!(shown(&talk).caret, (0, 3));
    talk.keys("down home");
    assert_eq!(shown(&talk).caret, (1, 0));
    talk.keys("up up end right");
    assert_eq!(shown(&talk).caret, (1, 0));
    talk.keys("end C-w C-u backspace");
    assert_eq!(shown(&talk).rows, ["one"]);
    talk.keys("tab");
    assert_eq!(shown(&talk).title, "comment · question");
    talk.keys("ret");
    assert_eq!(talk.comment_rows(), ["2│ 1  question · not sent", "2│ one"]);
}

#[test]
fn the_box_keeps_rows_free_for_itself() {
    let (mut talk, _) = Talk::new_with(NET, TEXT);
    talk.comments("exp_agents_comment", 1..2, "first");
    talk.select(1..2);
    talk.do_command("exp_agents_comment");
    talk.write("a\nb");
    let rows = talk.comment_rows();
    assert_eq!(rows.len(), 2 + 4, "{rows:?}");
    assert_eq!(rows[2..], ["2", "2", "2", "2"]);
    let shown = talk.editor.comment_box();
    assert_eq!(shown.map(|shown| (shown.line, shown.index)), Some((2, 2)));
}

#[test]
fn a_box_at_the_end_of_the_view_scrolls_into_it() {
    let text: String = (0..80)
        .flat_map(|n| [format!("line {n}"), "\n".to_owned()])
        .collect();
    let (mut talk, _) = Talk::new_with(NET, &text);
    talk.select(39..40);
    talk.do_command("exp_agents_comment");
    talk.write("a\nb\nc");
    talk.editor.take_requests();
    let view = talk.editor.focused();
    let layout = talk
        .editor
        .view_rows(view)
        .unwrap_or_else(|err| panic!("{err}"));
    let shown = talk
        .editor
        .comment_box()
        .unwrap_or_else(|| panic!("no box"));
    let top = talk.editor.focused_view().anchor();
    let last = glyph_editor::Top {
        line: shown.line,
        skip: shown.index + shown.height() - 1,
    };
    assert_eq!(layout.distance(top, last, 100), Some(39));
}

#[test]
fn esc_asks_before_it_drops_what_was_written() {
    let (mut talk, _) = Talk::new_with(NET, TEXT);
    talk.do_command("exp_agents_comment");
    talk.keys("esc");
    assert!(talk.editor.comment_box().is_none());
    talk.do_command("exp_agents_comment");
    talk.write("text");
    talk.keys("esc");
    let hint = |talk: &Talk| talk.editor.comment_box().map_or_default(|shown| shown.hint);
    assert!(hint(&talk).starts_with("drop what you wrote?"));
    assert_eq!(talk.editor.insert_text("y", talk.now), Ok(false));
    talk.keys("x");
    assert_eq!(
        talk.editor.comment_box().map(|shown| shown.rows),
        Some(vec!["text".to_owned()])
    );
    talk.keys("esc y");
    assert!(talk.editor.comment_box().is_none());
    assert_eq!(talk.comment_rows(), [""; 0]);
    talk.do_command("exp_agents_comment");
    talk.keys("space ret");
    assert_eq!(talk.comment_rows(), [""; 0]);
    assert_eq!(talk.requests(), []);
}

#[test]
fn a_paste_keeps_its_lines() {
    let (mut talk, _) = Talk::new_with(NET, TEXT);
    talk.editor.set_clipboard_available(true);
    talk.do_command("exp_agents_comment");
    talk.keys("C-v");
    let seq = talk
        .editor
        .waiting_paste()
        .unwrap_or_else(|| panic!("no paste"));
    let pasted = Ok("one\r\n\ttwo\n".to_owned());
    let target = SelectionTarget::Clipboard;
    assert_eq!(
        talk.editor.paste_result(seq, target, pasted, talk.now),
        Ok(())
    );
    let shown = talk.editor.comment_box().map(|shown| shown.rows);
    assert_eq!(shown, Some(vec!["one".to_owned(), "    two".to_owned()]));
}

#[test]
fn a_box_another_prompt_takes_keeps_its_text() {
    let (mut talk, _) = Talk::new_with(NET, TEXT);
    talk.select(0..1);
    talk.do_command("exp_agents_comment");
    talk.write("mine");
    talk.editor.take_requests();
    talk.editor.close_prompt();
    assert_eq!(talk.comment_rows(), ["1│ 1  change · not sent", "1│ mine"]);
}

#[test]
fn a_comment_is_edited_and_deleted_at_the_cursor() {
    let (mut talk, _) = Talk::new_with(NET, TEXT);
    talk.do_command("exp_agents_comment_edit");
    assert_eq!(talk.says(), "no comment here");
    talk.comments("exp_agents_comment", 0..2, "one");
    talk.comments("exp_agents_comment", 4..5, "two");
    talk.select(0..1);
    talk.do_command("exp_agents_comment_edit");
    talk.write(" more");
    talk.keys("tab ret");
    talk.select(4..5);
    talk.do_command("exp_agents_comment_edit");
    talk.keys("C-u ret");
    assert!(talk.says().starts_with("a comment without text"));
    talk.keys("esc");
    talk.do_command("exp_agents_comment_delete");
    assert_eq!(talk.says(), "comment deleted");
    assert_eq!(
        talk.comment_rows(),
        ["2│ 1  question · not sent", "2│ one more"]
    );
}

#[test]
fn a_comment_follows_its_line() {
    let (mut talk, document) = Talk::new_with(NET, TEXT);
    talk.comments("exp_agents_comment", 1..2, "x");
    talk.edit(document, 0, 0, "// new\n");
    assert_eq!(talk.comment_rows()[0], "3│ 1  change · not sent");
    talk.edit(document, 20, 23, "uno");
    assert_eq!(
        talk.comment_rows()[0],
        "3│ 1  change · not sent · changed since"
    );
    talk.edit(document, 16, 27, "");
    assert_eq!(
        talk.comment_rows()[0],
        "0│ 1  change · not sent · line is gone, was line 3"
    );
    assert_eq!(talk.editor.undo(talk.editor.focused()), Ok(true));
    assert_eq!(
        talk.comment_rows()[0],
        "3│ 1  change · not sent · changed since"
    );
}

#[test]
fn a_file_read_again_keeps_its_comments_in_place() {
    let (mut talk, document) = Talk::new_with(NET, TEXT);
    talk.comments("exp_agents_comment", 4..5, "x");
    talk.comments("exp_agents_comment", 1..2, "y");
    let text = "// head\nfn a() {\n}\nfn b() {\n    two();\n}\n";
    let (version, old) = talk.editor.document(document).map_or_else(
        |err| panic!("{err}"),
        |doc| (doc.version(), doc.text().clone()),
    );
    let file = FileText::new(Rope::from_str(text));
    let changes = glyph_core::diff::replace_lines(&old, &file.text);
    let reloaded = talk.editor.reload(document, version, &changes, &file);
    assert!(reloaded.is_ok(), "{reloaded:?}");
    assert_eq!(
        talk.comment_rows(),
        [
            "0│ 2  change · not sent · line is gone, was line 2",
            "0│ y",
            "5│ 1  change · not sent",
            "5│ x",
        ]
    );
}

#[test]
fn a_closed_file_keeps_its_comments_by_their_text() {
    let (mut talk, document) = Talk::new_with(NET, TEXT);
    talk.comments("exp_agents_comment", 1..2, "x");
    talk.comments("exp_agents_comment", 3..4, "y");
    talk.file("/w/a.rs", "a\n");
    assert_eq!(talk.editor.close_document(document), Ok(()));
    let list = talk.list();
    assert_eq!(list[1], "2 | change    x | not sent");
    talk.file(NET, "\n\nfn a() {\n    one();\n}\n");
    assert_eq!(
        talk.comment_rows(),
        [
            "0│ 2  change · not sent · line is gone, was line 4",
            "0│ y",
            "4│ 1  change · not sent",
            "4│ x",
        ]
    );
}

#[test]
fn a_renamed_file_takes_its_comments_along() {
    let mut talk = Talk::started();
    talk.loaded(Vec::new());
    talk.keys("h i ret");
    let step = talk.saving();
    talk.editor.agent_snapshot(step, Ok(snapshot(1)));
    talk.keys("esc");
    let document = talk.file(NET, TEXT);
    talk.comments("exp_agents_comment", 1..2, "x");
    assert_eq!(talk.editor.close_document(document), Ok(()));
    talk.requests();
    let mut renamed = changed(FileChange::Renamed, "src/wire.rs");
    renamed.old = Some(PathBuf::from("src/net.rs"));
    talk.reviews(2, vec![renamed]);
    talk.keys("esc");
    talk.file("/w/src/wire.rs", TEXT);
    assert_eq!(talk.comment_rows()[0], "2│ 1  change · not sent");
}

#[test]
fn a_line_of_a_deleted_file_is_a_removed_one() {
    let mut talk = Talk::started();
    talk.loaded(Vec::new());
    talk.prompted(1);
    talk.reviews(2, vec![changed(FileChange::Deleted, "old.rs")]);
    talk.opens(Ok(base("")));
    talk.select(0..1);
    talk.comments("exp_agents_comment", 0..1, "Keep it.");
    assert_eq!(
        talk.comment_rows(),
        [
            "1│ 1  change · not sent · removed line, was line 1",
            "1│ Keep it."
        ]
    );
    assert_eq!(
        talk.list()[1],
        "-1 | change    Keep it. | not sent · removed line, was line 1"
    );
}

#[test]
fn a_line_removed_in_the_side_by_side_diff_is_commented_on() {
    let head = "a\nb\nc\nd\n";
    let mut talk = Talk {
        editor: hunk_editor(Mode::Normal, head, head, "#[a|]#\nc\nd\n"),
        now: Instant::now(),
    };
    crate::common::bind(&mut talk.editor, "");
    talk.editor.set_experiments(experiments());
    talk.editor
        .set_directories(PathBuf::from("/r"), PathBuf::from("/r"));
    let view = talk.editor.focused();
    assert_eq!(talk.editor.set_view_size(view, 40, 160), Ok(()));
    talk.do_command("git_diff_split");
    talk.requests();
    let leaves = talk.editor.layout().leaves();
    let (base, now) = (leaves[leaves.len() - 2], leaves[leaves.len() - 1]);
    for view in [base, now] {
        assert_eq!(talk.editor.set_view_size(view, 40, 80), Ok(()));
    }
    let shown = |talk: &mut Talk, view| {
        talk.editor.take_requests();
        talk.editor.view_rows(view).map_or(Vec::new(), |rows| {
            let first = glyph_editor::Top::default();
            let at = rows.rows_from(first, 20).into_iter();
            at.map(|row| match row {
                glyph_editor::ViewRow::Line { line, .. } => {
                    rows.text().line(line).to_string().trim_end().to_owned()
                }
                glyph_editor::ViewRow::Virtual { line, index } => rows
                    .map()
                    .virtual_row(line, index, rows.lines())
                    .map_or_default(glyph_editor::VirtualRow::sketch),
            })
            .collect::<Vec<_>>()
        })
    };
    assert_eq!(talk.editor.focus(base), Ok(()));
    talk.comments("exp_agents_comment", 1..2, "Keep it.");
    let header = "│ 1  change · not sent · removed line, was line 2";
    assert_eq!(
        shown(&mut talk, base),
        ["a", "b", header, "│ Keep it.", "c", "d", ""]
    );
    assert_eq!(shown(&mut talk, now), ["a", "", "", "", "c", "d", ""]);
    talk.comments("exp_agents_comment", 2..3, "Why here?");
    assert_eq!(
        talk.editor.focused(),
        now,
        "a line still there is the file's"
    );
    assert_eq!(
        shown(&mut talk, now),
        [
            "a",
            "",
            "",
            "",
            "c",
            "│ 2  change · not sent",
            "│ Why here?",
            "d",
            ""
        ]
    );
    assert_eq!(
        shown(&mut talk, base),
        ["a", "b", header, "│ Keep it.", "c", "", "", "d", ""]
    );
    talk.do_command("git_diff_split");
    assert_eq!(shown(&mut talk, now)[1..3], [header, "│ Keep it."]);
}

#[test]
fn comments_go_only_where_the_agent_can_read() {
    let mut talk = Talk::started();
    talk.loaded(Vec::new());
    talk.keys("esc");
    talk.do_command("exp_agents_comment");
    assert_eq!(
        talk.says(),
        "comments go on files of the project, on the conversation and on plans"
    );
}

#[test]
fn the_comments_are_sent_as_one_message() {
    let mut talk = Talk::started();
    talk.loaded(Vec::new());
    talk.keys("esc");
    talk.file(NET, TEXT);
    talk.comments(
        "exp_agents_comment",
        1..2,
        "Take it from the config.\nReally.",
    );
    talk.comments("exp_agents_ask", 3..5, "Why?");
    talk.comments("exp_agents_comment", 2..3, "Here only.");
    talk.do_command("exp_agents_comment_file");
    talk.write("Split it.");
    talk.keys("ret");
    talk.do_command("exp_agents_send");
    assert_eq!(talk.says(), "4 comments sent");
    assert_eq!(
        talk.told(),
        "

1. change, src/net.rs line 2
   >     one();
   Take it from the config.
   Really.

2. question, src/net.rs lines 4-5
   > fn b() {
   >     two();
   Why?

3. change, src/net.rs line 3
   > }
   This text is there more than once; with the lines around it:
   > fn a() {
   >     one();
   > }
   > fn b() {
   >     two();
   > }
   Here only.

4. change, src/net.rs, the whole file
   Split it."
    );
    assert_eq!(talk.state(), "Claude · manual · waiting for the model");
    assert_eq!(talk.comment_rows()[2], "2│ 1  change · sent");
    talk.do_command("exp_agents_send");
    assert_eq!(talk.says(), "no comments to send");
}

#[test]
fn the_agent_changing_a_line_after_it_was_sent_is_marked() {
    let mut talk = Talk::started();
    talk.loaded(Vec::new());
    talk.keys("esc");
    let document = talk.file(NET, TEXT);
    talk.comments("exp_agents_comment", 1..2, "x");
    talk.do_command("exp_agents_send");
    talk.told();
    talk.edit(document, 13, 16, "uno");
    assert_eq!(
        talk.comment_rows()[0],
        "2│ 1  change · sent · changed since"
    );
    talk.do_command("exp_agents_comment_edit");
    assert_eq!(
        talk.says(),
        "this comment was sent already, write another one"
    );
}

#[test]
fn comments_sent_while_the_agent_works_are_queued() {
    let mut talk = Talk::started();
    talk.loaded(Vec::new());
    talk.keys("h i ret");
    talk.sent();
    talk.keys("esc");
    talk.file(NET, TEXT);
    talk.comments("exp_agents_comment", 1..2, "x");
    talk.do_command("exp_agents_send");
    assert_eq!(talk.says(), "1 comment queued, Claude is working");
    talk.told();
    assert_eq!(talk.comment_rows()[0], "2│ 1  change · queued");
    talk.event(Event::End(End::Done));
    assert_eq!(talk.comment_rows()[0], "2│ 1  change · sent");
    talk.comments("exp_agents_comment", 0..1, "y");
    assert_eq!(talk.comment_rows()[0], "1│ 2  change · not sent");
    talk.do_command("exp_agents_send");
    assert_eq!(talk.comment_rows(), ["1│ 2  change · sent", "1│ y"]);
}

#[test]
fn queued_comments_of_an_agent_that_ends_are_not_sent() {
    let mut talk = Talk::started();
    talk.loaded(Vec::new());
    talk.keys("h i ret");
    talk.sent();
    talk.keys("esc");
    talk.file(NET, TEXT);
    talk.comments("exp_agents_comment", 1..2, "x");
    talk.do_command("exp_agents_send");
    talk.told();
    talk.editor.agent_ended(1, AgentEnd::Missing);
    assert_eq!(talk.comment_rows()[0], "2│ 1  change · not sent");
    talk.do_command("exp_agents_send");
    assert_eq!(talk.says(), "1 comment sent");
}

#[test]
fn comments_are_queued_and_numbered_for_each_conversation() {
    let mut talk = Talk::three();
    talk.loaded(Vec::new());
    talk.keys("esc");
    talk.file(NET, TEXT);
    let file = talk.editor.focused();
    talk.comments("exp_agents_comment", 1..2, "x");
    talk.do_command("exp_agents_send");
    talk.event_in(1, Event::End(End::Done));
    assert_eq!(talk.comment_rows()[0], "2│ 1  change · queued");
    talk.event_in(3, Event::End(End::Done));
    assert_eq!(talk.comment_rows()[0], "2│ 1  change · sent");

    talk.do_command("exp_agents_list");
    talk.picks("two");
    talk.keys("esc");
    assert_eq!(talk.editor.focus(file), Ok(()));
    talk.comments("exp_agents_comment", 0..1, "y");
    assert_eq!(talk.comment_rows()[0], "1│ 1  change · not sent");
    talk.do_command("exp_agents_send");
    talk.editor.agent_ended(3, AgentEnd::Missing);
    assert_eq!(talk.comment_rows()[0], "1│ 1  change · queued");
    talk.editor.agent_ended(2, AgentEnd::Missing);
    let rows = talk.comment_rows();
    assert_eq!(rows[0], "1│ 1  change · not sent");
    assert_eq!(rows[2], "2│ 1  change · sent");
}

#[test]
fn a_file_with_unsaved_changes_is_saved_first() {
    let mut talk = Talk::started();
    talk.loaded(Vec::new());
    talk.keys("esc");
    let document = talk.file(NET, TEXT);
    talk.comments("exp_agents_comment", 1..2, "x");
    talk.edit(document, 0, 0, "// new\n");
    talk.do_command("exp_agents_send");
    assert_eq!(
        talk.says(),
        "save src/net.rs first, Claude reads the files from the disk"
    );
    assert_eq!(talk.comment_rows()[0], "3│ 1  change · not sent");
}

#[test]
fn sending_marks_what_was_opened_as_reviewed() {
    let mut talk = Talk::started();
    talk.loaded(Vec::new());
    talk.prompted(1);
    talk.answered(2);
    talk.reviews(3, vec![changed(FileChange::Modified, "a.rs")]);
    talk.opens(Ok(base("old\n")));
    talk.file_read("a.rs");
    talk.comments("exp_agents_comment", 0..1, "x");
    talk.do_command("exp_agents_send");
    let seq = talk
        .requests()
        .into_iter()
        .find_map(|request| match request {
            AgentRequest::Reviewed { seq, .. } => Some(seq),
            _ => None,
        });
    let seq = seq.unwrap_or_else(|| panic!("nothing marked"));
    assert!(talk.editor.agent_reviewed(seq, Ok(super::review::id(5))));
    assert_eq!(talk.says(), "1 comment sent, 1 file reviewed");
}

#[test]
fn an_answer_is_commented_on() {
    let mut talk = Talk::started();
    talk.loaded(Vec::new());
    talk.event(whole(1, "It is safe.\nReally."));
    talk.event(Event::End(End::Done));
    talk.keys("esc");
    let conversation = talk.view("Claude");
    assert_eq!(talk.editor.focus(conversation), Ok(()));
    talk.comments("exp_agents_ask", 0..1, "Is it?");
    talk.do_command("exp_agents_send");
    assert_eq!(
        talk.told(),
        "\n\n1. question, your answer\n   > It is safe.\n   Is it?"
    );
}

#[test]
fn comments_are_kept_and_read_again() {
    let (mut talk, document) = Talk::new_with(NET, TEXT);
    talk.comments("exp_agents_ask", 2..3, "x");
    let kept = talk.kept();
    let around = "fn a() {\n    one();\n}\nfn b() {\n    two();\n}";
    assert_eq!(
        kept,
        [SavedComment {
            kind: CommentKind::Question,
            on: CommentOn::Lines,
            path: Some(PathBuf::from(NET)),
            text: "x".to_owned(),
            quote: "}".to_owned(),
            lines: 2..3,
            place: Some(SavedPlace {
                lines: 2..3,
                text: "}".to_owned(),
                around: Some(around.to_owned()),
            }),
        }]
    );
    talk.edit(document, 0, 0, "// new\n");
    assert_eq!(talk.requests(), []);
    talk.editor
        .mark_saved(document, glyph_core::Revision::ROOT)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(talk.kept()[0].lines, 3..4);

    let mut next = Talk::new();
    assert_eq!(next.loaded(kept).len(), 1);
    assert_eq!(next.list()[1], "3 | question  x | not sent");
    next.file(NET, TEXT);
    assert_eq!(next.comment_rows()[0], "3│ 1  question · not sent");
}

#[test]
fn nothing_is_written_before_the_kept_ones_are_read() {
    let mut talk = Talk::new();
    talk.file(NET, TEXT);
    talk.comments("exp_agents_comment", 0..1, "x");
    assert_eq!(talk.requests(), []);
    talk.editor
        .agent_comments(Path::new(ROOT), Err("broken".to_owned()));
    assert_eq!(
        talk.says(),
        "cannot read the comments kept, new ones are not kept either: broken"
    );
    talk.comments("exp_agents_comment", 0..1, "y");
    assert_eq!(talk.requests(), []);
}

#[test]
fn the_list_goes_to_a_comment_and_edits_it() {
    let (mut talk, _) = Talk::new_with(NET, TEXT);
    talk.comments("exp_agents_comment", 4..5, "two");
    talk.file("/w/a.rs", "a\n");
    talk.comments("exp_agents_ask", 0..1, "one");
    assert_eq!(
        talk.list(),
        [
            "1 | a.rs | ",
            "1 | question  one | not sent",
            "1 | net.rs | src",
            "5 | change    two | not sent",
        ]
    );
    let note = talk
        .editor
        .panel_of(PanelKind::Comments)
        .map(glyph_editor::Panel::count);
    assert_eq!(note.as_deref(), Some("2 not sent"));
    talk.do_command("exp_agents_comment_next");
    assert_eq!(talk.says(), "comment 2 of 2");
    assert_eq!(talk.editor.focused_document().path(), Some(Path::new(NET)));
    talk.do_command("exp_agents_comment_prev");
    assert_eq!(talk.says(), "comment 1 of 2");
    talk.do_command("exp_agents_comments");
    talk.do_command("panel_last");
    talk.do_command("exp_agents_comment_edit");
    assert_eq!(talk.editor.focused_document().path(), Some(Path::new(NET)));
    assert_eq!(
        talk.editor.comment_box().map(|shown| shown.rows),
        Some(vec!["two".to_owned()])
    );
}

#[test]
fn the_comments_panel_is_there_with_the_experiment_only() {
    let mut talk = Talk::new();
    let placed = |talk: &Talk| {
        let id = talk
            .editor
            .panel_of(PanelKind::Comments)
            .map(glyph_editor::Panel::id);
        id.and_then(|id| talk.editor.docks().side_of(id)).is_some()
    };
    assert!(placed(&talk));
    talk.editor.set_experiments(Experiments::none(EXPERIMENTS));
    assert!(!placed(&talk));
}
