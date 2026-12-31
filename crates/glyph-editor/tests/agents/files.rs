use std::sync::Arc;

use glyph_core::{Rope, Selection};
use glyph_editor::{
    FileFacts, FileOp, FileQuestion, FileRequest, FileText, GrepAnswer, GrepLine, GrepMatch,
    OnDisk, Place, SearchRequest,
};
use glyph_git::{EntryKind, Status};

use super::*;
use crate::explorer::{answer as list_dir, run as command};
use crate::file_ops;
use crate::git_status::{entry, opened};

const NET: &str = "/w/src/net.rs";
const TEXT: &str = "fn a() {\n    one();\n}\nfn b() {\n    two();\n}\n";
const PROMPT: &str = "prompt to Claude";

pub(super) fn plain(path: &Path) -> FileFacts {
    FileFacts {
        path: path.to_path_buf(),
        on_disk: OnDisk::Text,
        ignored: false,
        real: None,
        outside: !path.starts_with(ROOT),
    }
}

impl Talk {
    pub(super) fn show(&mut self, path: &str, text: &str) -> DocumentId {
        let text = FileText::new(Rope::from_str(text));
        self.editor
            .open_file(PathBuf::from(path), text, Place::Focused)
    }

    /// The file shown in a window whose conversation has started, the
    /// conversation out of sight.
    fn with_file(path: &str, text: &str) -> Self {
        let mut talk = Self::started();
        talk.keys("esc");
        command(&mut talk.editor, "wclose");
        talk.show(path, text);
        talk.requests();
        talk
    }

    /// Answers what is asked of the disk with `facts`; the paths asked
    /// about.
    pub(super) fn looked_with(&mut self, facts: impl Fn(&Path) -> FileFacts) -> Vec<PathBuf> {
        let mut asked = Vec::new();
        for request in self.requests() {
            match request {
                AgentRequest::LookAt { ask, root, paths } => {
                    assert_eq!(root, Path::new(ROOT));
                    let found = paths.iter().map(|path| facts(path)).collect();
                    asked.extend(paths);
                    self.editor.agent_files(ask, Ok(found));
                }
                other => panic!("{other:?}"),
            }
        }
        asked
    }

    fn looked(&mut self) -> Vec<PathBuf> {
        self.looked_with(plain)
    }

    pub(super) fn asked_about_file(&self) -> Option<(FileQuestion, String)> {
        let prompt = self.editor.prompt()?;
        match prompt.kind() {
            PromptKind::AgentFile { question, .. } => Some((*question, prompt.label().to_owned())),
            _ => None,
        }
    }

    /// The conversation gone to, its views given their sizes.
    fn at_prompt(&mut self) {
        self.back();
        self.size(30);
        assert_eq!(self.editor.mode(), Mode::Insert);
    }

    fn file_rows(&mut self) -> Vec<String> {
        assert_eq!(self.requests(), []);
        let view = self.view(PROMPT);
        self.editor
            .blocks(view)
            .unwrap_or_else(|err| panic!("{err}"))
            .iter()
            .flat_map(|block| block.rows.iter())
            .map(|row| {
                let mark = if row.background.is_some() { "* " } else { "" };
                format!("{mark}{}", row.text)
            })
            .collect()
    }

    fn hints(&self) -> String {
        self.editor
            .agent_status(self.document(PROMPT))
            .map_or_default(|status| status.hints)
    }

    /// Writes `text` at the prompt and sends it; what the agent reads.
    fn told_with(&mut self, text: &str) -> String {
        self.at_prompt();
        self.keys("i");
        self.keys("backspace");
        self.now += PAUSE;
        assert_eq!(self.editor.insert_text(text, self.now), Ok(true));
        self.keys("ret");
        let sent = self.sent();
        let [message] = sent.as_slice() else {
            panic!("{sent:?}");
        };
        let message: serde_json::Value =
            serde_json::from_slice(message).unwrap_or_else(|err| panic!("{err}"));
        let content = &message["message"]["content"];
        content
            .as_str()
            .or_else(|| content[0]["text"].as_str())
            .unwrap_or_else(|| panic!("{message}"))
            .to_owned()
    }

    pub(super) fn select_lines(&mut self, ranges: &[(usize, usize)]) {
        let text = self.editor.focused_document().text().clone();
        let ranges: Vec<glyph_core::Range> = ranges
            .iter()
            .map(|&(from, to)| {
                glyph_core::Range::new(text.line_to_char(from), text.line_to_char(to))
            })
            .collect();
        let view = self.editor.focused();
        self.editor
            .set_selection(
                view,
                Selection::new(ranges, 0).unwrap_or_else(|err| panic!("{err}")),
            )
            .unwrap_or_else(|err| panic!("{err}"));
    }

    /// Changes the focused file without saving it.
    fn change(&mut self) {
        command(&mut self.editor, "insert_mode");
        self.editor
            .insert_text("// new\n", self.now)
            .unwrap_or_else(|err| panic!("{err}"));
        self.keys("esc");
        assert!(self.editor.focused_document().is_modified());
        self.requests();
    }
}

#[test]
fn the_file_is_added_as_a_link_and_sent_with_the_next_prompt() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.do_command("agent_add");
    assert_eq!(talk.looked(), [PathBuf::from(NET)]);
    assert_eq!(
        talk.message(),
        "added src/net.rs to the conversation with Claude"
    );
    assert_eq!(talk.sent().len(), 0);
    assert_eq!(talk.editor.focused_document().name(), "net.rs");
    assert_eq!(
        talk.told_with("Look."),
        "Look.\n\nThe user added these files:\n- src/net.rs"
    );
    assert!(talk.said().contains("> Look.\n> \n> with src/net.rs"));
    assert_eq!(talk.file_rows(), [""; 0]);
    talk.event(Event::End(End::Done));
    talk.sent();
    assert_eq!(talk.told_with("Again."), "Again.");
}

#[test]
fn selected_lines_go_as_text_with_their_path() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.select_lines(&[(0, 1), (1, 2), (4, 5)]);
    talk.do_command("agent_add");
    assert_eq!(talk.looked(), [PathBuf::from(NET)]);
    assert_eq!(
        talk.message(),
        "added 2 files to the conversation with Claude"
    );
    talk.at_prompt();
    assert_eq!(talk.file_rows(), ["net.rs:1-2 · net.rs:5"]);
    talk.keys("up");
    assert_eq!(
        talk.file_rows(),
        [
            "src/net.rs  lines 1-2, text  0.1 KB",
            "* src/net.rs  line 5, text     0.1 KB"
        ]
    );
    assert_eq!(
        talk.told_with("Why?"),
        "Why?\n\nThe user added these files:\n\
         - src/net.rs, lines 1-2, as they were when added:\n```\nfn a() {\n    one();\n```\n\
         - src/net.rs, line 5, as they were when added:\n```\n    two();\n```"
    );
}

#[test]
fn an_unsaved_file_is_saved_first_or_sent_as_its_text() {
    let unsaved = || {
        let mut talk = Talk::with_file(NET, TEXT);
        talk.change();
        talk.do_command("agent_add");
        talk.looked();
        let (question, label) = talk
            .asked_about_file()
            .unwrap_or_else(|| panic!("no question"));
        assert_eq!(question, FileQuestion::Save);
        assert!(label.starts_with("save src/net.rs first?"), "{label}");
        talk
    };

    let mut talk = unsaved();
    talk.keys("x");
    assert!(talk.asked_about_file().is_some());
    talk.keys("y");
    let saves = talk
        .editor
        .take_requests()
        .into_iter()
        .filter(|request| matches!(request, Request::File(FileRequest::Save { .. })))
        .count();
    assert_eq!(saves, 1);
    assert_eq!(
        talk.message(),
        "added src/net.rs to the conversation with Claude"
    );
    talk.at_prompt();
    talk.keys("up");
    assert_eq!(
        talk.file_rows(),
        ["* src/net.rs  link, without your unsaved changes"]
    );

    let mut talk = unsaved();
    talk.keys("n");
    talk.at_prompt();
    assert_eq!(talk.file_rows(), ["net.rs (unsaved text)"]);
    talk.keys("up");
    assert_eq!(
        talk.file_rows(),
        ["* src/net.rs  unsaved, whole text  0.1 KB"]
    );
    assert_eq!(
        talk.told_with("Why?"),
        format!(
            "Why?\n\nThe user added these files:\n- src/net.rs, with changes the user has not \
             saved. The file on the disk is older: do not edit it. Its text now:\n\
             ```\n// new\n{TEXT}```"
        )
    );

    let mut talk = unsaved();
    talk.keys("esc");
    assert_eq!(talk.message(), "nothing was added");
    talk.at_prompt();
    assert_eq!(talk.file_rows(), [""; 0]);
}

#[test]
fn lines_of_an_unsaved_file_say_so() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.change();
    talk.select_lines(&[(0, 1)]);
    talk.do_command("agent_add");
    talk.looked();
    assert_eq!(talk.asked_about_file(), None);
    assert!(talk.told_with("Why?").ends_with(
        "- src/net.rs, line 1, as they were when added. The user has changes in this file that \
         are not saved: do not edit it. The lines:\n```\n// new\n```"
    ));
}

#[test]
fn a_large_unsaved_text_is_refused() {
    let line = "x".repeat(1023);
    let text = format!("{line}\n").repeat(256);
    let mut talk = Talk::with_file(NET, &text);
    talk.change();
    talk.do_command("agent_add");
    talk.looked();
    assert_eq!(talk.asked_about_file(), None);
    assert_eq!(
        talk.message(),
        "src/net.rs has over 256 KB not saved, save it first or add a selection"
    );
    talk.select_lines(&[(0, 256)]);
    talk.do_command("agent_add");
    talk.looked();
    assert_eq!(
        talk.message(),
        "added src/net.rs lines 1-256 to the conversation with Claude"
    );
    talk.select_lines(&[(0, 257)]);
    talk.do_command("agent_add");
    talk.looked();
    assert_eq!(
        talk.message(),
        "src/net.rs has over 256 KB selected, add the whole file"
    );
}

#[test]
fn an_unsaved_text_that_grew_too_large_is_not_sent() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.change();
    talk.do_command("agent_add");
    talk.looked();
    talk.keys("n");
    command(&mut talk.editor, "insert_mode");
    let more = "y".repeat(256 * 1024);
    assert_eq!(talk.editor.insert_text(&more, talk.now), Ok(true));
    talk.keys("esc");
    talk.at_prompt();
    talk.editor
        .insert_text("Why?", talk.now)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.keys("ret");
    assert_eq!(talk.sent().len(), 0);
    assert_eq!(
        talk.message(),
        "src/net.rs has over 256 KB not saved now, save it first"
    );
    assert_eq!(talk.typed(), "Why?");
}

#[test]
fn a_file_that_may_hold_secrets_is_added_only_with_a_yes() {
    for (key, added) in [("ret", false), ("n", false), ("esc", false), ("y", true)] {
        let mut talk = Talk::with_file("/w/.env", "KEY=1\n");
        talk.do_command("agent_add");
        talk.looked();
        assert_eq!(
            talk.asked_about_file(),
            Some((
                FileQuestion::Care,
                "add .env? it may hold secrets, which Claude can also read by itself without \
                 this; n no, y yes "
                    .to_owned()
            ))
        );
        talk.keys(key);
        assert_eq!(talk.asked_about_file(), None, "{key}");
        assert_eq!(talk.message().starts_with("added .env"), added, "{key}");
    }
}

#[test]
fn a_yes_typed_too_soon_adds_nothing() {
    let mut talk = Talk::with_file("/w/.env", "KEY=1\n");
    talk.keys("esc");
    talk.do_command("agent_add");
    talk.looked();
    talk.quick_keys("y");
    assert!(talk.asked_about_file().is_some());
    talk.keys("y");
    assert!(talk.message().starts_with("added .env"));
}

#[test]
fn a_file_outside_the_project_is_asked_about_with_its_path() {
    let mut talk = Talk::with_file("/w/link", "a\n");
    talk.do_command("agent_add");
    talk.looked_with(|path| FileFacts {
        real: Some(PathBuf::from("/home/u/id_rsa")),
        outside: true,
        ..plain(path)
    });
    assert_eq!(
        talk.asked_about_file().map(|(_, label)| label).as_deref(),
        Some(
            "add link? it may hold secrets, which Claude can also read by itself without this \
             and is /home/u/id_rsa, outside the project; n no, y yes "
        )
    );
    talk.keys("n");

    talk.show("/other/a.rs", "a\n");
    talk.do_command("agent_add");
    talk.looked();
    assert_eq!(
        talk.asked_about_file().map(|(_, label)| label).as_deref(),
        Some("add /other/a.rs? it is /other/a.rs, outside the project; n no, y yes ")
    );
    talk.keys("y");
    assert!(talk.told_with("Why?").ends_with("\n- /other/a.rs"));
}

#[test]
fn marks_of_the_other_kinds_show_in_their_rows() {
    let mut talk = Talk::with_file(NET, TEXT);
    let paths: Vec<&str> = vec!["data.bin", "logo.png", "out.log", "src", "gone", "pipe"];
    let names = |talk: &mut Talk| {
        command(&mut talk.editor, "file_explorer");
        list_dir_of(
            talk,
            &["src/", "data.bin", "gone", "logo.png", "out.log", "pipe"],
        );
        talk.keys("A-a i");
        talk.looked_with(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let on_disk = match name.as_ref() {
                "data.bin" | "logo.png" => OnDisk::Binary,
                "src" => OnDisk::Folder,
                "gone" => OnDisk::Missing,
                "pipe" => OnDisk::Other,
                _ => OnDisk::Text,
            };
            FileFacts {
                on_disk,
                ignored: name == "out.log",
                ..plain(path)
            }
        })
    };
    let mut asked = names(&mut talk);
    asked.sort();
    let mut expected: Vec<PathBuf> = paths
        .iter()
        .map(|name| Path::new(ROOT).join(name))
        .collect();
    expected.sort();
    assert_eq!(asked, expected);
    assert_eq!(
        talk.message(),
        "added 4 files to the conversation with Claude; gone is not on the disk; pipe is neither \
         a file nor a folder"
    );
    talk.at_prompt();
    talk.keys("up");
    assert_eq!(
        talk.file_rows(),
        [
            "data.bin  link, binary",
            "logo.png  link",
            "out.log   link, ignored",
            "* src/      folder"
        ]
    );
    assert_eq!(
        talk.told_with("Why?"),
        "Why?\n\nThe user added these files:\n- data.bin\n- logo.png\n- out.log\n- src, a folder"
    );
}

/// Answers the listing the explorer asked for.
pub(super) fn list_dir_of(talk: &mut Talk, names: &[&str]) {
    list_dir(&mut talk.editor, names);
}

#[test]
fn a_path_with_a_line_break_arrives_as_one_path() {
    let mut talk = Talk::with_file("/w/a \"b\"\n- c.rs", "a\n");
    talk.do_command("agent_add");
    talk.looked();
    assert!(
        talk.told_with("Why?")
            .ends_with("The user added these files:\n- \"a \\\"b\\\"\\n- c.rs\"")
    );
}

#[test]
fn rows_are_walked_and_removed() {
    let mut talk = Talk::with_file("/w/a.rs", "a\n");
    for path in ["/w/a.rs", "/w/b.rs", "/w/c.rs", "/w/b.rs"] {
        talk.show(path, "a\n");
        talk.do_command("agent_add");
        talk.looked();
    }
    talk.at_prompt();
    assert_eq!(talk.file_rows(), ["a.rs · b.rs · c.rs"]);
    assert_eq!(talk.hints(), "ret send · A-ret new line · up 3 files");
    talk.keys("up up");
    assert_eq!(talk.hints(), "A-d remove · down back");
    assert_eq!(
        talk.file_rows(),
        ["a.rs  link", "* b.rs  link", "c.rs  link"]
    );
    talk.keys("A-d");
    assert_eq!(talk.file_rows(), ["a.rs  link", "* c.rs  link"]);
    talk.keys("A-d");
    assert_eq!(talk.file_rows(), ["* a.rs  link"]);
    talk.keys("up down");
    assert_eq!(talk.file_rows(), ["a.rs"]);
    talk.keys("up x");
    assert_eq!(
        (talk.file_rows(), talk.typed()),
        (vec!["a.rs".to_owned()], "x".to_owned())
    );
    talk.keys("up esc");
    assert_eq!(talk.file_rows(), ["a.rs"]);
    assert_eq!(talk.editor.mode(), Mode::Insert);
    talk.keys("up A-d");
    assert_eq!(talk.file_rows(), [""; 0]);
    assert_eq!(
        talk.hints(),
        "ret send · S-tab edits unasked · A-ret new line · @ file"
    );
}

#[test]
fn up_moves_the_cursor_until_the_first_row() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.do_command("agent_add");
    talk.looked();
    talk.at_prompt();
    talk.keys("a A-ret b up");
    assert_eq!(talk.file_rows(), ["net.rs"]);
    talk.keys("up");
    assert_eq!(talk.file_rows(), ["* src/net.rs  link"]);
}

#[test]
fn the_rows_scroll_to_the_one_chosen() {
    let mut talk = Talk::with_file(NET, TEXT);
    for n in 0..9 {
        talk.show(&format!("/w/{n}.rs"), "a\n");
        talk.do_command("agent_add");
        talk.looked();
    }
    talk.at_prompt();
    talk.keys("up");
    talk.file_rows();
    let top = |talk: &Talk| {
        let view = talk.view(PROMPT);
        talk.editor.view(view).map(|view| view.anchor().skip).ok()
    };
    let height = talk
        .editor
        .view(talk.view(PROMPT))
        .map_or(0, glyph_editor::View::height);
    assert_eq!(top(&talk), Some(10 - height));
    talk.keys("up up up up up up up up");
    talk.file_rows();
    assert_eq!(top(&talk), Some(0));
}

#[test]
fn files_alone_are_not_sent() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.do_command("agent_add");
    talk.looked();
    talk.at_prompt();
    talk.keys("ret");
    assert_eq!(talk.sent().len(), 0);
    assert_eq!(talk.message(), "write what to do with the files first");
}

#[test]
fn without_a_conversation_adding_starts_one_and_sends_nothing() {
    for name in ["agent_add", "agent_new_with"] {
        let mut talk = Talk::new();
        talk.show(NET, TEXT);
        talk.requests();
        talk.do_command(name);
        assert_eq!(
            talk.requests(),
            [AgentRequest::Trusted {
                root: PathBuf::from(ROOT)
            }]
        );
        talk.editor.agent_trust(Path::new(ROOT), false);
        assert_eq!(talk.looked(), [PathBuf::from(NET)]);
        assert_eq!(
            talk.editor.prompt().map(|prompt| prompt.kind().clone()),
            Some(PromptKind::AgentTrust)
        );
        talk.keys("y");
        talk.size(30);
        assert_eq!(
            talk.all_requests(),
            [AgentRequest::Trust {
                root: PathBuf::from(ROOT)
            }]
        );
        assert_eq!(talk.file_rows(), ["net.rs"]);
        assert_eq!(talk.sent().len(), 0);
    }
}

#[test]
fn a_no_to_the_folder_forgets_the_files() {
    let mut talk = Talk::new();
    talk.show("/w/.env", TEXT);
    talk.requests();
    talk.do_command("agent_add");
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), false);
    talk.looked();
    talk.keys("n");
    assert_eq!(talk.requests(), []);
    assert_eq!(talk.asked_about_file(), None);
    talk.open();
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), true);
    talk.size(30);
    talk.requests();
    assert_eq!(talk.asked_about_file(), None);
    assert_eq!(talk.file_rows(), [""; 0]);
}

#[test]
fn new_with_starts_a_conversation_unless_one_is_unused() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.do_command("agent_new_with");
    talk.looked();
    assert_eq!(talk.editor.focused_document().name(), PROMPT);
    assert_eq!(talk.editor.mode(), Mode::Insert);
    assert_eq!(talk.file_rows(), ["net.rs"]);
    talk.keys("h i ret");
    talk.sent();
    talk.keys("esc");
    talk.show("/w/b.rs", "b\n");
    talk.do_command("agent_new_with");
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), true);
    talk.looked();
    assert_eq!(talk.editor.focused_document().name(), PROMPT);
    assert_eq!(
        talk.editor.message(),
        Some("added b.rs to a new conversation")
    );
}

#[test]
fn files_go_along_when_the_agent_starts_again() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.do_command("agent_add");
    talk.looked();
    talk.editor.agent_ended(1, AgentEnd::Missing);
    talk.requests();
    talk.show("/w/b.rs", "b\n");
    talk.do_command("agent_add");
    talk.looked();
    talk.at_prompt();
    assert_eq!(talk.file_rows(), ["net.rs · b.rs"]);
}

#[test]
fn text_without_a_file_is_refused() {
    let mut talk = Talk::new();
    for add in ["agent_add", "agent_new_with"] {
        talk.do_command(add);
        assert_eq!(talk.message(), "this is no file, save it to a file first");
        assert_eq!(talk.requests(), []);
    }
}

#[test]
fn from_an_empty_document_adding_opens_the_conversation() {
    let empty = |talk: &mut Talk| {
        let scratch = talk.editor.open_document(Rope::new(), None);
        assert_eq!(talk.editor.show_document(scratch), Ok(()));
        talk.editor.set_mode(Mode::Normal);
    };
    for add in ["space i i", "space i I"] {
        let mut talk = Talk::new();
        empty(&mut talk);
        talk.keys(add);
        assert_eq!(
            talk.requests(),
            [AgentRequest::Trusted {
                root: PathBuf::from(ROOT)
            }]
        );
        talk.editor.agent_trust(Path::new(ROOT), true);
        assert_eq!(talk.editor.focused_document().name(), PROMPT);

        talk.keys("o n e ret");
        talk.requests();
        empty(&mut talk);
        talk.keys(add);
        let new = talk
            .requests()
            .iter()
            .any(|request| matches!(request, AgentRequest::Trusted { .. }));
        assert_eq!(new, add == "space i I");
        if !new {
            let name = talk.editor.focused_document().name();
            assert_eq!(name, "prompt to Claude: one");
        }
    }
}

#[test]
fn a_failed_look_says_so() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.do_command("agent_add");
    let look = talk.requests();
    let [AgentRequest::LookAt { ask, .. }] = look.as_slice() else {
        panic!("{look:?}");
    };
    talk.editor.agent_files(*ask, Err("no thread".to_owned()));
    assert_eq!(talk.message(), "cannot add the files: no thread");
    talk.editor
        .agent_files(*ask, Ok(vec![plain(Path::new(NET))]));
    talk.at_prompt();
    assert_eq!(talk.file_rows(), [""; 0]);
}

#[test]
fn a_file_renamed_in_glyph_keeps_its_place() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.do_command("agent_add");
    talk.looked();
    talk.editor
        .run_typed("explorer-move /w/lib/net.rs", talk.now)
        .unwrap_or_else(|err| panic!("{err}"));
    let requests = file_ops::asked(&mut talk.editor);
    let [Request::File(FileRequest::ResolveFileOps { op, .. })] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    let ops = vec![FileOp::Move {
        from: PathBuf::from(NET),
        to: PathBuf::from("/w/lib/net.rs"),
    }];
    talk.editor.file_ops_resolved(*op, ops);
    let (op, ops) = file_ops::renamed(&mut talk.editor, Vec::new());
    file_ops::all_done(&mut talk.editor, op, ops);
    assert!(talk.told_with("Why?").ends_with("\n- lib/net.rs"));
}

/// Opens the file picker over `names`.
fn pick(talk: &mut Talk, names: &[&str]) {
    let listed = talk
        .editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Search(SearchRequest::ListFiles { picker, .. }) => Some(picker),
            _ => None,
        });
    let picker = listed.unwrap_or_else(|| panic!("no files asked for"));
    let names = names.iter().map(|&name| name.to_owned()).collect();
    assert!(talk.editor.picker_items(picker, names, true));
    talk.editor.set_picker_room(20, None);
}

#[test]
fn marked_files_of_the_picker_are_added() {
    let mut talk = Talk::with_file(NET, TEXT);
    command(&mut talk.editor, "file_picker");
    pick(&mut talk, &["a.rs", "b.rs", "c.rs"]);
    let hints = talk
        .editor
        .picker()
        .map_or_default(glyph_editor::Picker::hints);
    assert!(
        hints.contains("A-i add to Claude  A-I new with Claude"),
        "{hints}"
    );
    talk.keys("tab tab A-i");
    assert!(talk.editor.picker().is_none());
    assert_eq!(
        talk.looked(),
        [PathBuf::from("/w/a.rs"), PathBuf::from("/w/b.rs")]
    );
    assert_eq!(talk.editor.focused_document().name(), "net.rs");
    command(&mut talk.editor, "file_picker");
    pick(&mut talk, &["a.rs", "b.rs", "c.rs"]);
    talk.keys("down down A-I");
    assert_eq!(talk.looked(), [PathBuf::from("/w/c.rs")]);
    assert_eq!(talk.file_rows(), ["a.rs · b.rs · c.rs"]);
}

#[test]
fn a_picker_without_rows_stays_open() {
    let mut talk = Talk::with_file(NET, TEXT);
    command(&mut talk.editor, "file_picker");
    pick(&mut talk, &[]);
    talk.keys("A-i A-I");
    assert!(talk.editor.picker().is_some());
    assert_eq!(talk.requests(), []);
}

#[test]
fn open_tabs_are_added_but_those_without_a_file() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.show("/w/b.rs", "b\n");
    command(&mut talk.editor, "buffer_picker");
    talk.keys("A-a A-i");
    let mut asked = talk.looked();
    asked.sort();
    assert_eq!(asked, [PathBuf::from("/w/b.rs"), PathBuf::from(NET)]);
}

#[test]
fn marked_matches_add_each_file_once() {
    let mut talk = Talk::with_file(NET, TEXT);
    command(&mut talk.editor, "global_search");
    talk.now += PAUSE;
    talk.editor
        .insert_text("x", talk.now)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.now += PAUSE;
    talk.editor.tick(talk.now);
    let asked = talk
        .editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::Search(SearchRequest::Grep { picker, search, .. }) => Some((picker, search)),
            _ => None,
        });
    let (picker, search) = asked.unwrap_or_else(|| panic!("no search"));
    let found = |path: &str, line| GrepMatch {
        path: PathBuf::from(path),
        line,
        line_text: Arc::new(GrepLine::new("x".to_owned())),
        bytes: 0..1,
        range: 0..1,
        start: None,
    };
    let answer = GrepAnswer::Matches {
        matches: vec![
            found("/w/a.rs", 0),
            found("/w/a.rs", 3),
            found("/w/b.rs", 1),
        ],
        done: true,
        capped: false,
    };
    assert!(talk.editor.grep_result(picker, search, answer));
    talk.keys("A-a A-i");
    assert_eq!(
        talk.looked(),
        [PathBuf::from("/w/a.rs"), PathBuf::from("/w/b.rs")]
    );
}

#[test]
fn a_folder_row_of_git_status_adds_its_files() {
    let mut talk = Talk::with_file(NET, TEXT);
    let status = Status {
        head: true,
        entries: vec![
            entry(EntryKind::Changed, ".M", "src/a.rs"),
            entry(EntryKind::Changed, ".M", "src/b.rs"),
            entry(EntryKind::Changed, ".M", "z.rs"),
        ],
    };
    opened(&mut talk.editor, status);
    talk.keys("up");
    talk.keys("A-i");
    assert_eq!(
        talk.looked(),
        [PathBuf::from("/w/src/a.rs"), PathBuf::from("/w/src/b.rs")]
    );
}

#[test]
fn an_at_picks_a_file_and_names_it_in_the_text() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.at_prompt();
    talk.keys("a @");
    assert_eq!(
        (talk.typed().as_str(), talk.editor.picker().is_some()),
        ("a@", false)
    );
    talk.keys("space @");
    assert!(talk.editor.picker().is_some());
    pick(&mut talk, &["a b.rs", "c.rs"]);
    talk.keys("b ret");
    assert!(talk.editor.picker().is_none());
    assert_eq!(talk.looked(), [PathBuf::from("/w/a b.rs")]);
    assert_eq!(talk.typed(), "a@ \"a b.rs\"");
    assert_eq!(talk.editor.mode(), Mode::Insert);
    talk.keys(".");
    assert_eq!(talk.typed(), "a@ \"a b.rs\".");
    assert_eq!(talk.file_rows(), ["a b.rs"]);
}

#[test]
fn a_closed_picker_leaves_the_at_and_a_no_names_nothing() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.at_prompt();
    talk.keys("@");
    pick(&mut talk, &[".env"]);
    talk.keys("esc b");
    assert_eq!(talk.typed(), "@b");
    talk.keys("space @");
    pick(&mut talk, &[".env"]);
    talk.keys("ret");
    talk.looked();
    talk.keys("n");
    assert_eq!(talk.typed(), "@b @");
    assert_eq!(talk.file_rows(), [""; 0]);
}

#[test]
fn the_explorer_adds_its_row_or_the_marked_ones() {
    let mut talk = Talk::with_file(NET, TEXT);
    command(&mut talk.editor, "file_explorer");
    list_dir_of(&mut talk, &["src/", "a.rs"]);
    let keys = |talk: &Talk| {
        talk.editor
            .explorer()
            .map_or(0, |explorer| explorer.keys().count())
    };
    let with = keys(&talk);
    talk.keys("I");
    assert!(talk.editor.explorer().is_none());
    assert_eq!(talk.looked(), [PathBuf::from("/w/src")]);
    assert_eq!(talk.editor.focused_document().name(), PROMPT);

    let mut off = Talk::new();
    let target = Target::parse(b"ssh://host/w").unwrap_or_else(|err| panic!("{err}"));
    off.editor.set_remote(Some(&target));
    command(&mut off.editor, "file_explorer");
    list_dir_of(&mut off, &["src/", "a.rs"]);
    assert_eq!(keys(&off), with - 1);
    let hints = off
        .editor
        .explorer()
        .map_or_default(glyph_editor::Explorer::hints);
    assert!(!hints.contains("Claude"), "{hints}");
    off.keys("i I");
    assert!(off.editor.explorer().is_some());
    assert_eq!(off.requests(), []);
}

#[test]
fn over_ssh_the_pickers_add_no_files() {
    let mut talk = Talk::new();
    let target = Target::parse(b"ssh://host/w").unwrap_or_else(|err| panic!("{err}"));
    talk.editor.set_remote(Some(&target));
    command(&mut talk.editor, "file_picker");
    pick(&mut talk, &["a.rs"]);
    let hints = talk
        .editor
        .picker()
        .map_or_default(glyph_editor::Picker::hints);
    assert_eq!(hints, "ret open  C-v/C-s split  tab mark  A-p preview");
    talk.keys("A-i A-I");
    assert!(talk.editor.picker().is_some());
    assert_eq!(talk.requests(), []);
}

#[test]
fn the_files_not_sent_go_along_to_a_cleared_conversation() {
    let mut talk = Talk::with_file(NET, TEXT);
    talk.at_prompt();
    talk.told_with("one");
    talk.event(Event::End(End::Done));
    talk.sent();
    talk.show(NET, TEXT);
    talk.do_command("agent_add");
    talk.looked();
    talk.do_command("agent_clear");
    talk.requests();
    assert_eq!(talk.editor.focused_document().name(), PROMPT);
    let hints = |talk: &Talk| {
        let shown = talk.editor.focused_view().document();
        talk.editor
            .agent_status(shown)
            .map_or_default(|status| status.hints)
    };
    assert!(hints(&talk).ends_with("up 1 file"), "{}", hints(&talk));
    let old = talk
        .editor
        .documents()
        .find(|(_, doc)| doc.name() == "prompt to Claude: one")
        .and_then(|(id, _)| talk.editor.agent_status(id))
        .map_or_default(|status| status.hints);
    assert!(old.ends_with("@ file"), "{old}");
}
