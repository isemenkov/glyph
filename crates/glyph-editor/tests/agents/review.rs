use std::collections::{BTreeMap, BTreeSet};

use glyph_core::{Revision, Rope};
use glyph_editor::{
    Base, ChangedFile, ChangesBase, CommitText, FileChange, FileRequest, FileSide, FileText,
    GitRequest, ObjectId, PickerKind, Place, ReviewAsk, ReviewFile, ReviewList, ReviewRange, Side,
    Snapshot,
};

use super::*;

pub(super) fn id(n: usize) -> ObjectId {
    ObjectId::parse(&format!("{n:040x}")).unwrap_or_else(|| panic!("{n}"))
}

pub(super) fn snapshot(n: usize) -> Snapshot {
    Snapshot {
        tree: id(n),
        large: Vec::new(),
        unread: Vec::new(),
    }
}

pub(super) fn changed(change: FileChange, path: &str) -> ChangedFile {
    let side = || Some(FileSide { blob: Some(id(90)) });
    ChangedFile {
        change,
        path: PathBuf::from(path),
        old: None,
        before: side().filter(|_| change != FileChange::Added),
        new: side().filter(|_| change != FileChange::Deleted),
        added: Some(1),
        deleted: Some(1),
    }
}

fn list(ask: &ReviewAsk, to: usize, files: Vec<ChangedFile>) -> ReviewList {
    ReviewList {
        root: PathBuf::from(ROOT),
        from: ask.from.clone(),
        lost: false,
        to: snapshot(to),
        files,
        partly: BTreeSet::new(),
        names: ask
            .edited
            .iter()
            .filter_map(|path| Some((path.clone(), path.strip_prefix(ROOT).ok()?.to_path_buf())))
            .collect::<BTreeMap<_, _>>(),
    }
}

pub(super) fn base(text: &str) -> CommitText {
    CommitText {
        text: Some(Rope::from_str("new\n")),
        base: Some(Base {
            head: Some(Side {
                oid: id(90),
                text: Some(Rope::from_str(text)),
            }),
            index: None,
        }),
    }
}

impl Talk {
    /// A prompt sent, its state saved as tree `n`, and insert mode left.
    pub(super) fn prompted(&mut self, n: usize) {
        self.keys("esc i h i ret");
        let step = self.saving();
        self.editor.agent_snapshot(step, Ok(snapshot(n)));
        assert_eq!(self.requests().len(), 1);
        self.keys("esc");
    }

    /// The turn done, the state after it saved as tree `n`.
    pub(super) fn answered(&mut self, n: usize) {
        self.event(Event::End(End::Done));
        let step = self.saving();
        self.editor.agent_snapshot(step, Ok(snapshot(n)));
    }

    pub(super) fn saving(&mut self) -> u64 {
        match self.requests().as_slice() {
            [AgentRequest::Snapshot { step, root }] => {
                assert_eq!(root, Path::new(ROOT));
                *step
            }
            other => panic!("{other:?}"),
        }
    }

    fn command(&mut self, name: &str) {
        run(&mut self.editor, name, 1, self.now);
    }

    fn asked(&mut self) -> ReviewAsk {
        match self.requests().pop() {
            Some(AgentRequest::Review(ask)) => *ask,
            other => panic!("{other:?}: {:?}", self.editor.message()),
        }
    }

    /// The review listed with `files`, the files now saved as tree `to`.
    pub(super) fn reviews(&mut self, to: usize, files: Vec<ChangedFile>) -> ReviewAsk {
        self.command("exp_agents_review");
        let ask = self.asked();
        let list = list(&ask, to, files);
        assert!(self.editor.agent_review(ask.seq, Ok(list)));
        ask
    }

    /// The names and notes of the picker's rows.
    fn rows(&self) -> Vec<String> {
        let Some(picker) = self.editor.picker() else {
            return Vec::new();
        };
        (0..picker.len())
            .filter_map(|n| {
                let cells: Vec<&str> = picker.row(n)?.0.cells[3..]
                    .iter()
                    .map(|cell| &*cell.text)
                    .filter(|text| !text.is_empty())
                    .collect();
                Some(cells.join(" "))
            })
            .collect()
    }

    /// The row chosen, its texts read as `read`.
    pub(super) fn opens(&mut self, read: Result<CommitText, String>) -> ReviewFile {
        self.keys("ret");
        match self.requests().pop() {
            Some(AgentRequest::ReviewFile { seq, file }) => {
                assert!(self.editor.agent_review_file(seq, &file, read));
                *file
            }
            other => panic!("{other:?}"),
        }
    }

    pub(super) fn message(&self) -> &str {
        self.editor.message().unwrap_or_default()
    }

    /// Answers the opening of `path`; the document.
    pub(super) fn file_read(&mut self, path: &str) -> DocumentId {
        let path = Path::new(ROOT).join(path);
        let asked = self.editor.take_requests().into_iter().any(|request| {
            matches!(request, Request::File(FileRequest::Open { path: asked, .. }) if asked == path)
        });
        assert!(asked, "{} is not opened", path.display());
        let text = FileText::new(Rope::from_str("new\n"));
        self.editor.open_file(path, text, Place::Focused)
    }

    fn marks(&mut self) -> (u64, ObjectId, Vec<(ObjectId, Vec<PathBuf>)>) {
        self.command("exp_agents_reviewed");
        match self.requests().pop() {
            Some(AgentRequest::Reviewed {
                seq, tree, files, ..
            }) => (seq, tree, files),
            other => panic!("{other:?}: {}", self.message()),
        }
    }
}

#[test]
fn a_prompt_waits_until_the_state_is_saved() {
    let mut talk = Talk::started();
    talk.keys("h i ret");
    let step = talk.saving();
    assert_eq!(talk.state(), "Claude · manual · saves the project's state");
    talk.keys("y o ret");
    talk.command("exp_agents_stop");
    assert_eq!(talk.requests(), []);
    talk.editor.agent_snapshot(step + 1, Ok(snapshot(9)));
    assert_eq!(talk.requests(), [], "another state is not waited for");
    talk.editor.agent_snapshot(step, Err("no space".to_owned()));
    assert_eq!(
        talk.sent(),
        [
            glyph_agent::prompt("hi"),
            glyph_agent::prompt("yo"),
            glyph_agent::interrupt("glyph-stop-1"),
        ]
    );
}

#[test]
fn a_review_needs_a_saved_state() {
    let mut talk = Talk::new();
    talk.command("exp_agents_review");
    assert_eq!(talk.message(), "no conversation is open");
    talk.command("exp_agents_reviewed");
    assert_eq!(talk.message(), "no conversation is open");
    let mut talk = Talk::started();
    talk.command("exp_agents_review");
    assert_eq!(talk.message(), "nothing was sent yet");
    talk.keys("h i ret");
    let step = talk.saving();
    talk.command("exp_agents_review");
    assert_eq!(
        talk.message(),
        "the project is still being saved, try again"
    );
    talk.editor
        .agent_snapshot(step, Err("it is not in a git repository".to_owned()));
    talk.command("exp_agents_review");
    assert_eq!(
        talk.message(),
        "the project could not be saved: it is not in a git repository"
    );
}

#[test]
fn a_state_saved_later_stands_in_and_says_so() {
    let mut talk = Talk::started();
    talk.keys("h i ret");
    let step = talk.saving();
    talk.editor.agent_snapshot(step, Err("slow".to_owned()));
    talk.requests();
    talk.keys("esc");
    talk.answered(2);
    let ask = talk.reviews(3, vec![changed(FileChange::Modified, "a.rs")]);
    assert_eq!(ask.from, id(2));
    assert!(
        talk.message()
            .contains("could not be saved at the start, changes until then are missing"),
        "{}",
        talk.message()
    );
    talk.keys("A-o");
    assert_eq!(
        talk.message(),
        "the project could not be saved before the last answer"
    );
}

#[test]
fn an_answer_to_someone_typing_opens_nothing() {
    let mut talk = Talk::started();
    talk.prompted(1);
    talk.command("exp_agents_review");
    let ask = talk.asked();
    talk.keys("i");
    let listed = list(&ask, 2, vec![changed(FileChange::Modified, "a.rs")]);
    assert!(talk.editor.agent_review(ask.seq, Ok(listed)));
    assert!(talk.editor.picker().is_none());
    assert_eq!(
        talk.message(),
        "the review is ready, ask for it again outside insert mode"
    );
}

#[test]
fn the_ranges_start_at_their_states() {
    let mut talk = Talk::started();
    talk.prompted(1);
    talk.answered(2);
    talk.prompted(3);
    talk.answered(4);
    let ask = talk.reviews(5, vec![changed(FileChange::Modified, "a.rs")]);
    assert_eq!((&ask.from, &ask.to), (&id(1), &None));
    let picker = |talk: &Talk| match talk.editor.picker().map(glyph_editor::Picker::kind) {
        Some(PickerKind::Review { range }) => *range,
        other => panic!("{other:?}"),
    };
    assert_eq!(picker(&talk), ReviewRange::Reviewed);
    for (range, from, to) in [
        (ReviewRange::Answer, 3, Some(snapshot(4))),
        (ReviewRange::Conversation, 1, None),
        (ReviewRange::Reviewed, 1, None),
    ] {
        talk.keys("A-o");
        let ask = talk.asked();
        assert_eq!((&ask.from, &ask.to), (&id(from), &to), "{range:?}");
        assert_eq!(ask.reviewed, id(1));
        let files = vec![changed(FileChange::Modified, "a.rs")];
        let listed = list(&ask, 5, files);
        assert!(talk.editor.agent_review(ask.seq, Ok(listed)));
        assert_eq!(picker(&talk), range);
    }
}

#[test]
fn files_say_who_is_known_to_have_changed_them() {
    let mut talk = Talk::started();
    talk.prompted(1);
    for (call, path, failed) in [
        ("a", "/w/claude.rs", false),
        ("b", "both.rs", false),
        ("c", "failed.rs", true),
    ] {
        talk.event(Event::ToolCall(ToolCall {
            id: call.to_owned(),
            action: Action::Write {
                path: path.to_owned(),
                text: String::new(),
            },
            parent: None,
        }));
        talk.event(Event::ToolResult(ToolResult {
            call: call.to_owned(),
            text: String::new(),
            failed,
            parent: None,
        }));
    }
    talk.keys("esc");
    for name in ["both.rs", "you.rs"] {
        let path = Path::new(ROOT).join(name);
        let text = FileText::new(Rope::from_str("x\n"));
        let document = talk.editor.open_file(path, text, Place::Focused);
        talk.editor
            .mark_saved(document, Revision::ROOT)
            .unwrap_or_else(|err| panic!("{err}"));
    }
    talk.requests();
    let files = ["both.rs", "claude.rs", "failed.rs", "you.rs"]
        .map(|path| changed(FileChange::Modified, path));
    talk.reviews(2, files.to_vec());
    assert_eq!(
        talk.rows(),
        [
            "both.rs you and Claude +1 −1 M",
            "claude.rs Claude +1 −1 M",
            "failed.rs agent or another program +1 −1 M",
            "you.rs you +1 −1 M",
        ]
    );
}

#[test]
fn opened_files_are_marked_and_the_others_stay() {
    let mut talk = Talk::started();
    talk.prompted(1);
    talk.command("exp_agents_reviewed");
    assert_eq!(
        talk.message(),
        "no changed file was opened, exp_agents_review lists them"
    );
    talk.keys("esc");
    let files = || {
        vec![
            changed(FileChange::Modified, "a.rs"),
            changed(FileChange::Modified, "b.rs"),
        ]
    };
    talk.reviews(2, files());
    let file = talk.opens(Ok(base("old\n")));
    assert_eq!(file.file.path, Path::new("a.rs"));
    let document = talk.file_read("a.rs");
    assert_eq!(
        talk.editor.focused_view().changes_base(),
        Some(ChangesBase::Review)
    );
    let asked = talk
        .editor
        .take_requests()
        .into_iter()
        .any(|request| match request {
            Request::Git(GitRequest::ReviewDiff {
                document: of, base, ..
            }) => {
                of == document
                    && base.head.and_then(|side| side.text) == Some(Rope::from_str("old\n"))
            }
            _ => false,
        });
    assert!(asked);

    talk.reviews(3, files());
    assert_eq!(
        talk.rows(),
        [
            "a.rs agent or another program · opened +1 −1 M",
            "b.rs agent or another program +1 −1 M"
        ]
    );
    talk.keys("esc");
    let (seq, tree, marked) = talk.marks();
    assert_eq!(tree, id(1));
    assert_eq!(
        marked,
        [(id(2), vec![PathBuf::from("a.rs")])],
        "as it was shown"
    );
    assert!(talk.editor.agent_reviewed(seq, Ok(id(7))));
    assert!(!talk.editor.agent_reviewed(seq, Ok(id(8))), "taken once");
    assert_eq!(talk.message(), "1 file reviewed");
    assert_eq!(talk.editor.focused_view().changes_base(), None);
    talk.command("exp_agents_review");
    assert_eq!(talk.asked().from, id(7));
}

#[test]
fn a_file_shown_only_in_part_is_not_marked() {
    let mut talk = Talk::started();
    talk.prompted(1);
    talk.answered(2);
    talk.command("exp_agents_review");
    talk.requests();
    talk.keys("esc");
    let mut listed = {
        talk.command("exp_agents_review");
        let ask = talk.asked();
        let listed = list(&ask, 2, vec![changed(FileChange::Deleted, "a.txt")]);
        (ask.seq, listed)
    };
    listed.1.partly.insert(PathBuf::from("a.txt"));
    assert!(talk.editor.agent_review(listed.0, Ok(listed.1)));
    talk.opens(Ok(base("old\n")));
    talk.command("exp_agents_reviewed");
    assert_eq!(
        talk.message(),
        "only a part of the changes was shown, open the files since your last review"
    );
}

#[test]
fn a_deleted_file_shows_what_it_held() {
    let mut talk = Talk::started();
    talk.prompted(1);
    talk.keys("esc");
    talk.reviews(2, vec![changed(FileChange::Deleted, "gone.txt")]);
    talk.opens(Ok(CommitText {
        text: Some(Rope::from_str("was\n")),
        base: None,
    }));
    let doc = talk.editor.focused_document();
    assert_eq!(doc.name(), "gone.txt @ last review");
    assert_eq!(doc.text(), "was\n");
    assert!(doc.is_generated());
}

#[test]
fn a_lost_state_falls_back_to_head() {
    let mut talk = Talk::started();
    talk.prompted(1);
    talk.keys("esc");
    talk.command("exp_agents_review");
    let ask = talk.asked();
    let mut listed = list(&ask, 2, vec![changed(FileChange::Modified, "a.rs")]);
    listed.lost = true;
    listed.from = id(6);
    assert!(talk.editor.agent_review(ask.seq, Ok(listed)));
    assert_eq!(
        talk.message(),
        "the saved state is gone, compared with HEAD"
    );
    talk.opens(Err("its saved text cannot be read".to_owned()));
    assert_eq!(
        talk.message(),
        "the reviewed state is gone, a.rs is compared with HEAD: its saved text cannot be read"
    );
    talk.file_read("a.rs");
    assert_eq!(
        talk.editor.focused_view().changes_base(),
        Some(ChangesBase::Head)
    );
    let (_, tree, _) = talk.marks();
    assert_eq!(tree, id(6));
}

#[test]
fn left_out_files_and_an_empty_review_are_named() {
    let mut talk = Talk::started();
    talk.prompted(1);
    talk.command("exp_agents_review");
    let ask = talk.asked();
    let mut listed = list(&ask, 2, Vec::new());
    listed.to.large = ["a", "b", "c", "d", "e"].map(PathBuf::from).to_vec();
    listed.to.unread = vec![PathBuf::from("s")];
    assert!(talk.editor.agent_review(ask.seq, Ok(listed)));
    assert_eq!(
        talk.message(),
        "nothing changed since your last review; over 10 MB and left out: a, b, c, 2 more; \
         could not be read: s"
    );
    assert!(talk.editor.picker().is_none());
}

#[test]
fn a_new_conversation_keeps_what_was_not_reviewed() {
    let mut talk = Talk::started();
    talk.prompted(1);
    talk.editor.agent_ended(1, AgentEnd::Missing);
    let step = talk.saving();
    talk.editor.agent_snapshot(step, Ok(snapshot(2)));
    talk.open();
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), true);
    talk.requests();
    talk.command("exp_agents_review");
    assert_eq!(talk.asked().from, id(1));
    talk.keys("A-o");
    talk.requests();
    let view = talk.view("prompt to Claude");
    talk.editor
        .focus(view)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.keys("esc : b c ret");
    assert!(
        talk.requests().contains(&AgentRequest::ForgetSnapshots),
        "closing deletes the states"
    );
}
