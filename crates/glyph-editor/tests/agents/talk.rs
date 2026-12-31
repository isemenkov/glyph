use glyph_core::{ChangeSet, Edit, Range, Rope, Selection};
use glyph_editor::{FileFacts, FileQuestion, FileText, OnDisk};
use serde_json::json;

use super::accounts::two;
use super::files::plain;
use super::plans::{choice, colors, plan};
use super::*;

const NET: &str = "/w/src/net.rs";
const TEXT: &str = "fn a() {\n    one();\n}\nfn b() {\n    two();\n}\n";

/// What is sent about the second line.
const ABOUT_ONE: &str = "\n\nI ask about these lines:\n\
    - src/net.rs, line 2, as they were when asked:\n```\n    one();\n```";

fn told(message: &[u8]) -> String {
    let message: serde_json::Value =
        serde_json::from_slice(message).unwrap_or_else(|err| panic!("{err}"));
    let content = &message["message"]["content"];
    content
        .as_str()
        .or_else(|| content[0]["text"].as_str())
        .unwrap_or_else(|| panic!("{message}"))
        .to_owned()
}

impl Talk {
    /// The file with the cursor on its second line, no conversation.
    fn at_line() -> (Self, DocumentId) {
        let (mut talk, document) = Self::new_with(NET, TEXT);
        talk.cursor_to(1);
        (talk, document)
    }

    fn cursor_to(&mut self, line: usize) {
        let at = self.editor.focused_document().text().line_to_char(line);
        let view = self.editor.focused();
        self.editor
            .set_selection(view, Selection::point(at))
            .unwrap_or_else(|err| panic!("{err}"));
    }

    fn select_chars(&mut self, from: usize, to: usize) {
        let view = self.editor.focused();
        self.editor
            .set_selection(view, Selection::single(from, to))
            .unwrap_or_else(|err| panic!("{err}"));
    }

    /// What Glyph asks its app for, answered until it asks no more: the
    /// folder is trusted, `facts` say what the disk holds. The prompts sent
    /// and their conversations.
    fn settle(&mut self, facts: impl Fn(&Path) -> FileFacts) -> Vec<(u64, String)> {
        let mut sent = Vec::new();
        loop {
            let requests = self.requests();
            if requests.is_empty() {
                return sent;
            }
            for request in requests {
                match request {
                    AgentRequest::Trusted { root } => self.editor.agent_trust(&root, true),
                    AgentRequest::LookAt { ask, paths, .. } => {
                        let found = paths.iter().map(|path| facts(path)).collect();
                        self.editor.agent_files(ask, Ok(found));
                    }
                    AgentRequest::Snapshot { step, .. } => {
                        self.editor.agent_snapshot(step, Err("not here".to_owned()));
                    }
                    AgentRequest::Send {
                        conversation,
                        message,
                    } => sent.push((conversation, told(&message))),
                    AgentRequest::Trust { .. } => {}
                    other => panic!("{other:?}"),
                }
            }
        }
    }

    /// Writes `text` in the box and sends it.
    fn ask(&mut self, text: &str) -> Vec<(u64, String)> {
        self.write(text);
        self.keys("ret");
        self.settle(plain)
    }

    /// The first question about the cursor's line, sent and answered.
    fn told_why(answer: &str) -> (Self, DocumentId) {
        let (mut talk, document) = Self::at_line();
        talk.do_command("exp_agents_talk");
        assert_eq!(talk.ask("Why?"), [(1, format!("Why?{ABOUT_ONE}"))]);
        talk.event(whole(1, answer));
        talk.event(Event::End(End::Done));
        (talk, document)
    }

    fn box_text(&self) -> Option<String> {
        self.editor.comment_box().map(|shown| shown.rows.join("\n"))
    }

    /// The rows with text of the focused view.
    fn talk_rows(&mut self) -> Vec<String> {
        let mut rows = self.comment_rows();
        rows.retain(|row| row.len() > 1);
        rows
    }

    fn noted(&self) -> String {
        self.editor.message().unwrap_or_default().to_owned()
    }
}

#[test]
fn a_question_about_the_cursors_line_starts_a_conversation_and_shows_its_answer() {
    let (mut talk, _) = Talk::at_line();
    talk.do_command("exp_agents_talk");
    assert_eq!(talk.requests(), []);
    let shown = talk
        .editor
        .comment_box()
        .unwrap_or_else(|| panic!("no box"));
    assert_eq!((shown.line, shown.index), (2, 0));
    assert_eq!(shown.title, "question");
    assert_eq!(talk.ask("Why?"), [(1, format!("Why?{ABOUT_ONE}"))]);
    assert_eq!(talk.editor.focused_document().name(), "net.rs");
    assert_eq!(talk.editor.views().count(), 1);
    assert_eq!(talk.box_text().as_deref(), Some(""));
    assert_eq!(talk.editor.tabs().len(), 1);
    assert_eq!(
        talk.talk_rows(),
        ["2│ Claude · manual · waiting for the model", "2│ > Why?"]
    );
    talk.event(piece(1, "It is "));
    talk.event(piece(1, "**one**"));
    assert_eq!(talk.talk_rows()[2..], ["2│ It is one"]);
    talk.event(whole(1, "It is **one**."));
    talk.event(Event::End(End::Done));
    assert_eq!(
        talk.talk_rows(),
        [
            "2│ Claude · manual · done in 0:08",
            "2│ > Why?",
            "2│ It is one."
        ]
    );
    let shown = talk
        .editor
        .comment_box()
        .unwrap_or_else(|| panic!("no box"));
    assert_eq!((shown.line, shown.index), (2, 3));
    assert_eq!(shown.title, "reply");
    assert_eq!(
        talk.said(),
        "> Why?\n> \n> about src/net.rs line 2\n\nIt is **one**.\n\nDone in 0:08"
    );
}

#[test]
fn a_part_of_a_line_and_several_selections_are_told() {
    let (mut talk, _) = Talk::at_line();
    talk.select_chars(13, 16);
    talk.do_command("exp_agents_talk");
    assert_eq!(
        talk.ask("What?"),
        [(
            1,
            format!("What?{ABOUT_ONE}\nThe selected part:\n```\none\n```")
        )]
    );
    talk.keys("esc");
    let view = talk.editor.focused();
    let ranges = vec![Range::new(0, 9), Range::new(24, 32), Range::new(35, 40)];
    let selection = Selection::new(ranges, 0).unwrap_or_else(|err| panic!("{err}"));
    talk.editor
        .set_selection(view, selection)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.do_command("exp_agents_talk");
    let shown = talk.editor.comment_box().map(|shown| shown.line);
    assert_eq!(shown, Some(5));
    let sent = talk.ask("All?");
    let [(2, message)] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert!(
        message.starts_with(
            "All?\n\nI ask about these lines:\n- src/net.rs, line 1, as they were when asked:\n\
         ```\nfn a() {\n```\n- src/net.rs, lines 4-5, as they were when asked:\n\
         ```\nfn b() {\n    two();\n```"
        ),
        "{message}"
    );
}

#[test]
fn whole_lines_name_no_selected_part() {
    let (mut talk, _) = Talk::at_line();
    talk.select(0..3);
    talk.do_command("exp_agents_talk");
    assert_eq!(
        talk.ask("Why?"),
        [(
            1,
            "Why?\n\nI ask about these lines:\n- src/net.rs, lines 1-3, as they were when asked:\n\
             ```\nfn a() {\n    one();\n}\n```"
                .to_owned()
        )]
    );
}

#[test]
fn leaving_an_empty_box_leaves_nothing_and_a_text_is_kept() {
    let (mut talk, _) = Talk::at_line();
    for leave in ["esc", "C-c", "ret esc"] {
        talk.do_command("exp_agents_talk");
        talk.keys(leave);
        assert_eq!(talk.box_text(), None, "{leave}");
        assert_eq!(talk.comment_rows(), Vec::<String>::new(), "{leave}");
    }
    talk.do_command("exp_agents_talk_fold");
    assert_eq!(
        talk.noted(),
        "nothing was asked about this line, exp_agents_talk asks"
    );
    talk.do_command("exp_agents_talk");
    talk.write("Wh");
    talk.keys("esc");
    assert_eq!(talk.talk_rows(), ["2│ Claude · not sent", "2│ > Wh"]);
    talk.do_command("exp_agents_talk");
    assert_eq!(talk.box_text().as_deref(), Some("Wh"));
    assert_eq!(talk.ask("y?"), [(1, format!("Why?{ABOUT_ONE}"))]);
}

#[test]
fn the_conversation_under_way_stays_the_current_one() {
    let mut talk = Talk::started();
    talk.keys("f i r s t ret");
    talk.settle(plain);
    talk.keys("esc");
    talk.do_command("wclose");
    talk.file(NET, TEXT);
    talk.cursor_to(1);
    talk.do_command("exp_agents_talk");
    assert_eq!(talk.ask("Why?"), [(2, format!("Why?{ABOUT_ONE}"))]);
    talk.event_in(2, whole(1, "So."));
    talk.keys("esc");
    talk.do_command("exp_agents_add");
    assert_eq!(talk.looked_with(plain), [PathBuf::from(NET)]);
    assert_eq!(talk.noted(), "added src/net.rs to \"first\"");
    talk.back();
    talk.size(30);
    assert!(talk.editor.focused_document().name().ends_with(": first"));
    talk.keys("g o ret");
    let sent = talk.settle(plain);
    assert_eq!(
        sent,
        [(
            1,
            "go\n\nThe user added these files:\n- src/net.rs".to_owned()
        )]
    );
}

#[test]
fn an_unused_conversation_is_not_taken() {
    let mut talk = Talk::started();
    talk.keys("d r a f t esc");
    talk.do_command("wclose");
    talk.file(NET, TEXT);
    talk.cursor_to(1);
    talk.do_command("exp_agents_talk");
    assert_eq!(talk.ask("Why?"), [(2, format!("Why?{ABOUT_ONE}"))]);
    talk.keys("esc");
    talk.open();
    assert_eq!(talk.requests(), []);
    assert_eq!(talk.editor.focused_document().text().to_string(), "draft");
}

#[test]
fn a_folder_not_trusted_is_asked_about_first() {
    for no in ["n", "esc"] {
        let (mut talk, _) = Talk::at_line();
        talk.do_command("exp_agents_talk");
        talk.write("Why?");
        talk.keys("ret");
        let root = PathBuf::from(ROOT);
        assert_eq!(
            talk.requests(),
            [AgentRequest::Trusted { root: root.clone() }]
        );
        talk.editor.agent_trust(Path::new(ROOT), false);
        assert_eq!(talk.requests(), []);
        let rows = talk.talk_rows();
        assert_eq!(rows[0], "2│ Claude · waits for your trust");
        assert_eq!(rows[2], "2│ Start Claude in /w?");
        assert!(rows.iter().any(|row| row.contains("Glyph does not limit")));
        let label = |talk: &Talk| talk.editor.prompt().map(|prompt| prompt.label().to_owned());
        assert_eq!(label(&talk).as_deref(), Some("trust /w? y yes, n no "));
        talk.quick_keys("y");
        assert_eq!(talk.requests(), [], "too soon");
        talk.keys(no);
        assert_eq!(talk.requests(), []);
        assert_eq!(talk.box_text().as_deref(), Some("Why?"));
        assert_eq!(talk.editor.documents().count(), 1);
        talk.keys("ret");
        assert_eq!(
            talk.requests(),
            [AgentRequest::Trusted { root: root.clone() }]
        );
        talk.editor.agent_trust(Path::new(ROOT), false);
        talk.requests();
        talk.keys("y");
        assert_eq!(talk.box_text().as_deref(), Some(""));
        let requests = talk.requests();
        assert_eq!(requests[0], AgentRequest::Trust { root });
        let [_, AgentRequest::LookAt { ask, .. }] = requests.as_slice() else {
            panic!("{requests:?}");
        };
        talk.editor
            .agent_files(*ask, Ok(vec![plain(Path::new(NET))]));
        assert_eq!(talk.settle(plain), [(1, format!("Why?{ABOUT_ONE}"))]);
    }
}

#[test]
fn lines_that_may_hold_secrets_or_are_outside_are_asked_about() {
    for path in ["/w/.env", "/other/a.rs"] {
        let (mut talk, _) = Talk::new_with(path, TEXT);
        talk.cursor_to(1);
        talk.do_command("exp_agents_talk");
        assert_eq!(talk.ask("Why?"), []);
        let asked = talk.asked_about_file().map(|(question, _)| question);
        assert_eq!(asked, Some(FileQuestion::Care), "{path}");
        talk.keys("n");
        assert_eq!(talk.settle(plain), []);
        assert_eq!(talk.box_text().as_deref(), Some("Why?"));
        assert_eq!(talk.editor.documents().count(), 1);
        talk.keys("ret");
        assert_eq!(talk.settle(plain), []);
        talk.keys("y");
        let sent = talk.settle(plain);
        assert_eq!(sent.len(), 1, "{path}");
        assert_eq!(talk.box_text().as_deref(), Some(""));
    }
}

#[test]
fn a_file_that_cannot_be_looked_at_puts_the_text_back() {
    let (mut talk, _) = Talk::at_line();
    talk.do_command("exp_agents_talk");
    talk.write("Why?");
    talk.keys("ret");
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), true);
    talk.write("More");
    let requests = talk.requests();
    let [AgentRequest::LookAt { ask, .. }] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    talk.editor.agent_files(*ask, Err("no disk".to_owned()));
    assert_eq!(talk.noted(), "cannot look at the file: no disk");
    assert_eq!(talk.box_text().as_deref(), Some("Why?\nMore"));
    talk.keys("ret");
    let missing = |path: &Path| FileFacts {
        on_disk: OnDisk::Missing,
        ..plain(path)
    };
    assert_eq!(talk.settle(missing), []);
    assert_eq!(talk.noted(), "not sent: src/net.rs is not on the disk");
    assert_eq!(talk.box_text().as_deref(), Some("Why?\nMore"));
}

#[test]
fn what_happens_before_the_file_is_looked_at_misleads_nothing() {
    let (mut talk, document) = Talk::at_line();
    talk.do_command("exp_agents_talk");
    talk.write("Why?");
    talk.keys("ret");
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), true);
    let requests = talk.requests();
    let [AgentRequest::LookAt { ask, .. }] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    talk.keys("esc");
    talk.file("/w/other.rs", "other\n");
    talk.editor
        .close_document(document)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.editor
        .agent_files(*ask, Ok(vec![plain(Path::new(NET))]));
    assert_eq!(talk.settle(plain), [(1, format!("Why?{ABOUT_ONE}"))]);
    assert_eq!(talk.editor.focused_document().name(), "other.rs");
    assert!(talk.editor.prompt().is_none());
    assert_eq!(talk.editor.mode(), Mode::Normal);
    assert_eq!(talk.comment_rows(), Vec::<String>::new());
    talk.event(whole(1, "So."));
    talk.event(Event::End(End::Done));
    talk.file(NET, TEXT);
    assert_eq!(talk.talk_rows()[2..], ["2│ So."]);
}

#[test]
fn a_reply_goes_to_the_same_conversation_with_the_lines_when_they_changed() {
    let (mut talk, document) = Talk::told_why("So.");
    assert_eq!(talk.ask("And?"), [(1, "And?".to_owned())]);
    assert_eq!(talk.talk_rows()[1..], ["2│ > And?"]);
    talk.event(whole(2, "Yes."));
    talk.event(Event::End(End::Done));
    assert_eq!(talk.talk_rows()[1..], ["2│ > And?", "2│ Yes."]);
    talk.keys("esc");
    talk.edit(document, 13, 16, "three");
    talk.edit(document, 0, 0, "// new\n");
    assert!(talk.talk_rows()[0].starts_with("3│"));
    talk.cursor_to(2);
    talk.do_command("exp_agents_talk");
    assert_eq!(
        talk.ask("Now?"),
        [(
            1,
            "Now?\n\nThe lines I asked about are others now:\n\
             - src/net.rs, line 3, as they were when asked. The user has changes in this file \
             that are not saved: do not edit it. The lines:\n```\n    three();\n```"
                .to_owned()
        )]
    );
    talk.event(Event::End(End::Done));
    assert_eq!(talk.ask("Sure?"), [(1, "Sure?".to_owned())]);
}

#[test]
fn lines_that_go_are_said_to_be_gone_and_come_back() {
    let (mut talk, document) = Talk::told_why("So.");
    talk.keys("esc");
    talk.edit(document, 9, 20, "");
    assert_eq!(
        talk.talk_rows()[0],
        "0│ Claude · manual · done in 0:04 · lines are gone"
    );
    talk.cursor_to(0);
    talk.do_command("exp_agents_talk");
    assert_eq!(talk.editor.comment_box().map(|shown| shown.line), Some(0));
    talk.keys("esc");
    talk.keys("u");
    assert_eq!(talk.talk_rows()[0], "2│ Claude · manual · done in 0:04");
}

#[test]
fn rows_follow_a_file_closed_and_opened_again() {
    let (mut talk, document) = Talk::told_why("So.");
    talk.keys("esc");
    talk.file("/w/other.rs", "other\n");
    talk.editor
        .close_document(document)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.file(NET, &format!("// new\n{TEXT}"));
    assert!(talk.talk_rows()[0].starts_with("3│"));
}

#[test]
fn rows_follow_a_reload_of_the_file() {
    let (mut talk, document) = Talk::told_why("So.");
    talk.keys("esc");
    let text = FileText::new(Rope::from_str(&format!("// new\n{TEXT}")));
    let version = talk.editor.focused_document().version();
    let changes = ChangeSet::from_edits(TEXT.chars().count(), [Edit::insert(0, "// new\n")])
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        talk.editor.reload(document, version, &changes, &text),
        Ok(true)
    );
    assert!(talk.talk_rows()[0].starts_with("3│"));
}

#[test]
fn a_long_answer_is_cut_and_scrolls_in_the_box() {
    let answer: Vec<String> = (1..=30).map(|n| format!("row {n}\n")).collect();
    let (mut talk, _) = Talk::told_why(&answer.join("\n"));
    let rows = talk.talk_rows();
    assert_eq!(rows.len(), 20);
    let last = rows.last().map(String::as_str);
    assert!(
        last.is_some_and(|last| last.ends_with(" more rows")),
        "{last:?}"
    );
    assert_eq!(rows[2], "2│ row 1");
    for _ in 0..9 {
        talk.keys("pagedown");
    }
    let rows = talk.talk_rows();
    assert_eq!(rows.len(), 20);
    assert_eq!(rows[18], "2│ row 30");
    assert!(rows[19].ends_with(" more rows above"));
    for _ in 0..9 {
        talk.keys("pageup");
    }
    assert_eq!(talk.talk_rows()[2], "2│ row 1");
    talk.keys("esc");
    let view = talk.editor.focused();
    for (height, rows) in [(3, 1), (4, 2), (6, 3)] {
        talk.editor
            .set_view_size(view, height, 80)
            .unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(talk.talk_rows().len(), rows, "{height}");
    }
}

#[test]
fn growing_rows_move_no_line_above_them() {
    let text = "line\n".repeat(100);
    let (mut talk, document) = Talk::new_with(NET, &text);
    talk.cursor_to(50);
    talk.do_command("exp_agents_talk");
    talk.ask("Why?");
    talk.keys("esc");
    let first = talk.editor.focused();
    let second = talk
        .editor
        .open_view(document)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.editor
        .set_view_size(second, 40, 80)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.cursor_to(95);
    talk.requests();
    let tops = |talk: &Talk| {
        [first, second].map(|view| {
            let view = talk.editor.view(view).unwrap_or_else(|err| panic!("{err}"));
            (view.top(), view.selection().primary().head)
        })
    };
    let before = tops(&talk);
    assert!(before[0].0 < 50 && before[1].0 > 51, "{before:?}");
    for n in 0..6 {
        talk.event(piece(1, &format!("row {n}\n\n")));
        talk.requests();
        assert_eq!(tops(&talk), before);
    }
    talk.cursor_to(55);
    for n in 6..40 {
        talk.event(piece(1, &format!("row {n}\n\n")));
        talk.requests();
        let top = talk.editor.focused_view().top();
        assert!(
            (top..top + 40 - if top <= 51 { 20 } else { 0 }).contains(&55),
            "{top}"
        );
    }
}

#[test]
fn no_key_in_the_box_answers_the_agent() {
    for (event, asks) in [
        (question("q", "rm a"), "asks: "),
        (plan("p", "Do it"), "asks: carry out this plan"),
        (choice(&json!([colors(false)])), "asks: choose"),
    ] {
        let (mut talk, _) = Talk::at_line();
        talk.do_command("exp_agents_talk");
        talk.ask("Why?");
        talk.event(event);
        assert_eq!(talk.settle(plain), []);
        assert!(talk.talk_rows()[0].contains(asks), "{:?}", talk.talk_rows());
        assert!(talk.box_text().is_some());
        talk.keys("y ret");
        assert_eq!(talk.settle(plain), []);
        assert_eq!(
            talk.noted(),
            "Claude waits for an answer first, A-o goes there"
        );
        assert_eq!(talk.box_text().as_deref(), Some("y"));
        talk.keys("backspace A-o");
        assert_eq!(talk.settle(plain), []);
        let open = talk.editor.prompt().is_some() || talk.editor.picker().is_some();
        let plan = talk.editor.focused_document().name().contains("plan");
        assert!(open || plan, "{asks}");
    }
}

#[test]
fn the_whole_conversation_opens_beside_the_code_with_what_was_typed() {
    for (width, beside) in [(160, true), (80, false)] {
        let (mut talk, document) = Talk::told_why("So.");
        let code = talk.editor.focused();
        talk.editor
            .set_view_size(code, 40, width)
            .unwrap_or_else(|err| panic!("{err}"));
        talk.write("And");
        talk.settle(plain);
        talk.keys("A-o");
        assert_eq!(talk.settle(plain), []);
        assert!(talk.box_text().is_none());
        assert_eq!(talk.editor.tabs().len(), 2);
        assert_eq!(talk.editor.views().count(), 3);
        let shown = talk.editor.view(code).map(glyph_editor::View::document);
        assert_eq!(shown, Ok(document));
        assert_eq!(talk.editor.mode(), Mode::Insert);
        assert_eq!(talk.editor.focused_document().text().to_string(), "And");
        talk.keys("? ret");
        assert_eq!(talk.settle(plain), [(1, "And?".to_owned())], "{beside}");
        assert_eq!(talk.said().matches("Why?").count(), 1);
    }
}

#[test]
fn the_whole_conversation_takes_the_place_of_one_shown() {
    let mut talk = Talk::started();
    talk.keys("f i r s t ret");
    talk.settle(plain);
    talk.keys("esc");
    talk.do_command("vsplit");
    talk.file(NET, TEXT);
    talk.cursor_to(1);
    talk.do_command("exp_agents_talk_open");
    assert_eq!(
        talk.noted(),
        "nothing was asked about this line, exp_agents_talk asks"
    );
    talk.do_command("exp_agents_talk");
    talk.keys("A-o");
    assert_eq!(
        talk.noted(),
        "there is no conversation before the first question is sent"
    );
    talk.ask("Why?");
    talk.keys("esc");
    let views = talk.editor.views().count();
    talk.do_command("exp_agents_talk_open");
    assert_eq!(talk.editor.views().count(), views);
    assert!(talk.editor.focused_document().name().contains("Why?"));
    let code = talk.editor.views().any(|(_, view)| {
        talk.editor
            .document(view.document())
            .is_ok_and(|doc| doc.name() == "net.rs")
    });
    assert!(code);
}

#[test]
fn a_talk_folds_and_is_taken_off() {
    let (mut talk, _) = Talk::told_why("So.");
    talk.keys("esc");
    talk.do_command("exp_agents_talk_fold");
    assert_eq!(
        talk.talk_rows(),
        ["2│ Claude · manual · done in 0:04 · > Why?"]
    );
    talk.do_command("exp_agents_talk_fold");
    assert_eq!(talk.talk_rows().len(), 3);
    talk.do_command("exp_agents_talk_fold");
    talk.do_command("exp_agents_talk");
    assert_eq!(talk.talk_rows().len(), 3);
    talk.keys("A-d");
    assert_eq!(talk.comment_rows(), Vec::<String>::new());
    assert_eq!(talk.box_text(), None);
    assert_eq!(
        talk.noted(),
        "taken off, exp_agents_list has the conversation"
    );
    talk.do_command("exp_agents_list");
    talk.all_requests();
    let rows = talk.editor.picker().map(glyph_editor::Picker::len);
    assert_eq!(rows, Some(1));
    talk.keys("ret");
    assert!(talk.editor.focused_document().name().contains("Why?"));
}

#[test]
fn closing_the_conversation_takes_the_rows_away() {
    let (mut talk, _) = Talk::told_why("So.");
    talk.editor
        .close_document(talk.document("Claude"))
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(talk.comment_rows(), Vec::<String>::new());
    assert_eq!(talk.box_text(), None);
    assert!(talk.editor.prompt().is_none());
}

#[test]
fn talks_and_comments_on_one_line_show_in_order() {
    let (mut talk, _) = Talk::told_why("So.");
    talk.keys("esc");
    talk.select_chars(13, 16);
    talk.do_command("exp_agents_talk");
    assert_eq!(talk.ask("Two?").len(), 1);
    talk.keys("esc");
    talk.do_command("exp_agents_ask");
    talk.write("Note");
    talk.keys("ret");
    let rows = talk.talk_rows();
    assert!(rows[0].contains("question"), "{rows:?}");
    assert_eq!(rows[3], "2│ > Why?");
    assert_eq!(rows.last().map(String::as_str), Some("2│ > Two?"));
    talk.do_command("exp_agents_talk");
    let shown = talk.editor.comment_box().map(|shown| shown.index);
    assert_eq!(shown, Some(rows.len()));
}

#[test]
fn a_failed_turn_says_why() {
    let (mut talk, _) = Talk::at_line();
    talk.do_command("exp_agents_talk");
    talk.ask("Why?");
    talk.event(failed(FailureKind::Other, "no network"));
    let rows = talk.talk_rows();
    assert_eq!(rows[0], "2│ Claude · manual · failed after 0:02");
    assert!(
        rows.iter().any(|row| row.contains("no network")),
        "{rows:?}"
    );
}

#[test]
fn commands_after_a_slash_are_held_back() {
    let (mut talk, _) = Talk::at_line();
    talk.do_command("exp_agents_talk");
    assert_eq!(talk.ask("/clear"), []);
    assert_eq!(
        talk.noted(),
        "/clear works in the prompt of a conversation only"
    );
    assert_eq!(talk.box_text().as_deref(), Some("/clear"));
}

#[test]
fn what_is_no_file_of_the_project_is_refused() {
    let mut talk = Talk::started();
    talk.keys("esc");
    talk.do_command("exp_agents_talk");
    assert_eq!(talk.box_text(), None);
    assert_eq!(talk.noted(), "this is no file, save it to a file first");
}

#[test]
fn turned_off_the_rows_and_the_box_go() {
    let (mut talk, _) = Talk::told_why("So.");
    talk.editor.set_experiments(Experiments::none(EXPERIMENTS));
    assert_eq!(talk.comment_rows(), Vec::<String>::new());
    assert!(talk.editor.prompt().is_none());
    assert_eq!(talk.editor.documents().count(), 1);
}

#[test]
fn a_reply_to_a_conversation_closed_meanwhile_goes_nowhere() {
    let (mut talk, document) = Talk::told_why("So.");
    talk.keys("esc");
    talk.settle(plain);
    talk.edit(document, 13, 16, "three");
    talk.do_command("exp_agents_talk");
    talk.write("Now?");
    talk.keys("ret");
    let requests = talk.requests();
    let [AgentRequest::LookAt { ask, .. }] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    talk.editor
        .close_document(talk.document("Claude"))
        .unwrap_or_else(|err| panic!("{err}"));
    talk.requests();
    talk.editor
        .agent_files(*ask, Ok(vec![plain(Path::new(NET))]));
    assert_eq!(talk.requests(), []);
    assert_eq!(talk.box_text(), None);
}

#[test]
fn a_window_closed_meanwhile_keeps_the_text() {
    let (mut talk, document) = Talk::at_line();
    let first = talk.editor.active_window();
    let second = talk.editor.new_window();
    talk.editor
        .activate(second)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(talk.editor.focused_view().document(), document);
    talk.do_command("exp_agents_talk");
    talk.write("Why?");
    talk.keys("ret");
    talk.requests();
    talk.editor
        .close_window(second)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(talk.editor.active_window(), first);
    assert_eq!(talk.settle(plain), []);
    talk.editor.agent_trust(Path::new(ROOT), true);
    assert_eq!(talk.settle(plain), []);
    assert_eq!(talk.talk_rows(), ["2│ Claude · not sent", "2│ > Why?"]);
    talk.do_command("exp_agents_talk");
    assert_eq!(talk.box_text().as_deref(), Some("Why?"));
}

#[test]
fn a_second_window_keeps_its_code_when_the_conversation_opens() {
    let (mut talk, document) = Talk::told_why("So.");
    talk.settle(plain);
    let first = talk.editor.active_window();
    let second = talk.editor.new_window();
    talk.keys("A-o");
    assert_eq!(talk.editor.active_window(), first);
    talk.editor
        .activate(second)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(talk.editor.focused_view().document(), document);
    assert_eq!(talk.talk_rows().len(), 3);
}

#[test]
fn the_account_is_chosen_before_the_first_question_is_sent() {
    for chooses in [true, false] {
        let (mut talk, _) = Talk::at_line();
        talk.editor.set_agent_accounts(two());
        talk.do_command("exp_agents_talk");
        talk.write("Why?");
        talk.keys("ret");
        let root = Path::new(ROOT);
        assert_eq!(
            talk.requests(),
            [AgentRequest::Account {
                root: root.to_path_buf()
            }]
        );
        talk.editor.agent_account(root, None);
        assert!(talk.editor.picker().is_some());
        assert_eq!(talk.requests(), []);
        if !chooses {
            talk.keys("esc");
            assert_eq!(talk.settle(plain), []);
            assert_eq!(talk.box_text().as_deref(), Some("Why?"));
            continue;
        }
        talk.keys("ret");
        let requests = talk.requests();
        let [AgentRequest::UseAccount { folder, .. }] = requests.as_slice() else {
            panic!("{requests:?}");
        };
        talk.editor.agent_account_found(folder, Ok(()));
        assert_eq!(talk.settle(plain), [(1, format!("Why?{ABOUT_ONE}"))]);
        assert!(talk.talk_rows()[0].starts_with("2│ Claude personal · manual"));
        assert_eq!(talk.box_text().as_deref(), Some(""));
    }
}
