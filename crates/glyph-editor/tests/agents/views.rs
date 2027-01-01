use glyph_core::Rope;
use glyph_editor::{
    Axis, ChangesBase, Diagnostic, EditorError, FileChange, FileRequest, FileText, Focus,
    PanelKind, Place, Severity,
};

use super::files::list_dir_of;
use super::plans::FIRST;
use super::review::{base, changed};
use super::*;
use crate::common::taken;
use crate::picker::{answer, type_text};

pub(super) const CLAUDE: &str = "Claude";
pub(super) const PROMPT: &str = "prompt to Claude";
pub(super) const PLAN: &str = "plan by Claude";
pub(super) const PAGE: &str = "Claude usage";

fn text(text: &str) -> FileText {
    FileText::new(Rope::from_str(text))
}

impl Talk {
    /// The names of what the window's views show, in order.
    pub(super) fn views(&self) -> Vec<String> {
        self.editor
            .layout()
            .leaves()
            .into_iter()
            .map(|view| {
                let document = self.editor.view(view).map(glyph_editor::View::document);
                let name = document
                    .and_then(|document| self.editor.document(document))
                    .map_or_default(glyph_editor::Document::name);
                match name.split_once(": ") {
                    Some((part, _)) => part.to_owned(),
                    None => name,
                }
            })
            .collect()
    }

    pub(super) fn at_view(&self) -> String {
        let name = self.editor.focused_document().name();
        match name.split_once(": ") {
            Some((part, _)) => part.to_owned(),
            None => name,
        }
    }

    pub(super) fn reads(&mut self, path: &str) -> DocumentId {
        self.editor
            .open_file(PathBuf::from(path), text("one\ntwo\n"), Place::Focused)
    }

    /// The file in a split asked for beside the agent's views.
    pub(super) fn reads_beside(&mut self, path: &str) -> DocumentId {
        let split = Place::Split {
            from: self.editor.focused(),
            axis: Axis::Vertical,
        };
        self.editor
            .open_file(PathBuf::from(path), text("one\ntwo\n"), split)
    }

    pub(super) fn goes_to(&mut self, name: &str) {
        let view = self.view(name);
        self.editor
            .focus(view)
            .unwrap_or_else(|err| panic!("{err}"));
    }

    pub(super) fn clicks(&mut self, document: DocumentId) {
        assert_eq!(self.editor.click_tab(document), Ok(true));
    }

    fn wide(&mut self, columns: usize) {
        for view in self.editor.layout().leaves() {
            let rows = self.editor.view(view).map_or(0, glyph_editor::View::height);
            self.editor
                .set_view_size(view, rows, columns)
                .unwrap_or_else(|err| panic!("{err}"));
        }
    }

    /// A conversation beside `a.rs`, the keys in the prompt.
    pub(super) fn beside() -> (Self, DocumentId) {
        let mut talk = Self::started();
        let file = talk.reads_beside("/w/a.rs");
        talk.goes_to(PROMPT);
        talk.editor.set_mode(Mode::Insert);
        (talk, file)
    }
}

#[test]
fn a_split_asked_for_opens_left_of_the_agents_views_or_above_them() {
    let mut talk = Talk::started();
    talk.keys("h i");
    let (conversation, prompt) = (talk.view(CLAUDE), talk.view(PROMPT));
    talk.reads_beside("/w/a.rs");
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    assert_eq!(talk.at_view(), "a.rs");
    assert_eq!(talk.editor.mode(), Mode::Normal);
    assert_eq!(talk.typed(), "hi");
    assert_eq!(
        (talk.view(CLAUDE), talk.view(PROMPT)),
        (conversation, prompt)
    );
    let area = glyph_editor::Area::new(0, 0, 100, 100);
    let areas = talk
        .editor
        .layout()
        .areas(area, glyph_editor::Gaps::default());
    assert_eq!(areas[0].1, glyph_editor::Area::new(0, 0, 50, 100));

    let mut above = Talk::started();
    let split = Place::Split {
        from: above.editor.focused(),
        axis: Axis::Horizontal,
    };
    above
        .editor
        .open_file(PathBuf::from("/w/a.rs"), text("a\n"), split);
    assert_eq!(above.views(), ["a.rs", CLAUDE, PROMPT]);
    let areas = above
        .editor
        .layout()
        .areas(area, glyph_editor::Gaps::default());
    assert_eq!(areas[0].1, glyph_editor::Area::new(0, 0, 100, 50));
}

#[test]
fn a_file_takes_the_place_of_the_agents_views_and_the_tab_gives_it_back() {
    type Part = fn() -> Talk;
    let parts: [(&str, Part); 4] = [
        (CLAUDE, Talk::started),
        (PROMPT, Talk::started),
        (PLAN, Talk::planned),
        (PAGE, || {
            let mut talk = Talk::started();
            talk.command("agent_usage");
            talk
        }),
    ];
    for (from, part) in parts {
        let mut talk = part();
        talk.goes_to(PROMPT);
        talk.editor.set_mode(Mode::Insert);
        talk.keys("h i");
        talk.goes_to(from);
        let conversation = talk.document(CLAUDE);
        talk.reads("/w/a.rs");
        assert_eq!(talk.views(), ["a.rs"], "{from}");
        assert_eq!(talk.editor.mode(), Mode::Normal, "{from}");
        talk.event(question("q", "make"));
        assert!(talk.editor.agent_waiting().is_some(), "{from}");
        talk.clicks(conversation);
        assert_eq!(talk.views(), [CLAUDE, PROMPT], "{from}");
        assert_eq!(talk.at_view(), PROMPT, "{from}");
        assert_eq!(talk.typed(), "hi", "{from}");
    }
}

#[test]
fn a_file_opens_in_the_view_for_files_from_every_view_of_the_agent() {
    let (mut talk, _) = Talk::beside();
    talk.reads("/w/b.rs");
    assert_eq!(talk.views(), ["b.rs", CLAUDE, PROMPT]);
    talk.goes_to(CLAUDE);
    talk.reads("/w/c.rs");
    assert_eq!(talk.views(), ["c.rs", CLAUDE, PROMPT]);

    talk.goes_to(PROMPT);
    talk.command("agent_usage");
    assert_eq!(talk.views(), ["c.rs", PAGE, PROMPT]);
    talk.reads("/w/d.rs");
    assert_eq!(talk.views(), ["d.rs", PAGE, PROMPT]);
    assert_eq!(talk.at_view(), "d.rs");
}

#[test]
fn a_file_opens_beside_a_plan() {
    let mut talk = Talk::planned();
    assert_eq!(talk.at_view(), PLAN);
    talk.reads_beside("/w/a.rs");
    assert_eq!(talk.views(), ["a.rs", PLAN, PROMPT]);
    assert_eq!(talk.text_of(PLAN), FIRST);
}

#[test]
fn of_several_views_the_one_used_last_takes_the_file() {
    let (mut talk, _) = Talk::beside();
    talk.goes_to("a.rs");
    talk.editor
        .split_view(Axis::Horizontal)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.reads("/w/b.rs");
    let below = talk.editor.focused();
    talk.goes_to("a.rs");
    talk.goes_to("b.rs");
    talk.goes_to(PROMPT);
    talk.reads("/w/c.rs");
    assert_eq!(talk.editor.focused(), below);
    talk.goes_to("a.rs");
    talk.goes_to(PROMPT);
    talk.reads("/w/d.rs");
    assert_eq!(talk.views(), ["d.rs", "c.rs", CLAUDE, PROMPT]);
}

type Way = fn(&mut Talk, DocumentId);

#[test]
fn every_way_to_an_open_file_leaves_the_agents_views() {
    let ways: [(&str, Way); 6] = [
        ("tab", |talk, file| talk.clicks(file)),
        ("open", |talk, _| {
            talk.editor
                .run_typed("open /w/a.rs", talk.now)
                .unwrap_or_else(|err| panic!("{err}"));
        }),
        ("buffer picker", |talk, _| {
            talk.editor.set_mode(Mode::Normal);
            talk.command("buffer_picker");
            type_text(&mut talk.editor, "a.rs");
            answer(&mut talk.editor);
            talk.keys("ret");
        }),
        ("explorer", |talk, _| {
            talk.editor.set_mode(Mode::Normal);
            talk.command("file_explorer");
            list_dir_of(talk, &["a.rs"]);
            talk.keys("ret");
        }),
        ("binary", |talk, file| {
            assert_eq!(talk.editor.show_document_at(file, Place::Focused), Ok(()));
        }),
        ("mark", |talk, _| {
            talk.editor.set_mode(Mode::Normal);
            talk.keys("' m");
        }),
    ];
    for (name, way) in ways {
        for from in [CLAUDE, PROMPT] {
            let (mut talk, file) = Talk::beside();
            talk.goes_to("a.rs");
            talk.editor.set_mode(Mode::Normal);
            talk.keys("M m");
            talk.reads("/w/b.rs");
            talk.goes_to(from);
            if from == PROMPT {
                talk.editor.set_mode(Mode::Insert);
            }
            way(&mut talk, file);
            assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT], "{name} {from}");
            assert_eq!(talk.at_view(), "a.rs", "{name} {from}");
            assert_eq!(talk.editor.mode(), Mode::Normal, "{name} {from}");
        }
    }
}

#[test]
fn a_file_is_shown_once_it_was_read() {
    let mut talk = Talk::started();
    talk.editor
        .run_typed("open /w/a.rs", talk.now)
        .unwrap_or_else(|err| panic!("{err}"));
    let asked = taken(&mut talk.editor);
    assert!(
        matches!(asked.as_slice(), [Request::File(FileRequest::Open { .. })]),
        "{asked:?}"
    );
    assert_eq!(talk.views(), [CLAUDE, PROMPT]);
    assert_eq!(talk.at_view(), PROMPT);
    assert_eq!(talk.editor.mode(), Mode::Insert);
    talk.reads("/w/a.rs");
    assert_eq!(talk.views(), ["a.rs"]);
}

#[test]
fn a_jump_out_of_the_conversation_goes_to_the_view_for_files() {
    let mut talk = Talk::new();
    talk.reads("/w/a.rs");
    talk.keys("j");
    talk.open();
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), true);
    talk.size(30);
    talk.goes_to(CLAUDE);
    talk.editor.set_mode(Mode::Normal);
    talk.keys("C-o");
    assert_eq!(talk.views(), ["a.rs"]);
    assert_eq!(talk.editor.focused_view().selection().primary().from(), 4);

    talk.clicks(talk.document(CLAUDE));
    talk.reads_beside("/w/c.rs");
    talk.goes_to("c.rs");
    talk.reads("/w/a.rs");
    talk.goes_to(PROMPT);
    talk.reads("/w/b.rs");
    talk.keys("C-o");
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    assert_eq!(talk.at_view(), "a.rs", "the file left is a jump");
}

#[test]
fn a_jump_to_a_closed_file_lands_in_the_view_it_gets() {
    for with_view in [true, false] {
        let (mut talk, file) = Talk::beside();
        talk.goes_to("a.rs");
        talk.editor.set_mode(Mode::Normal);
        talk.keys("j M m");
        if with_view {
            talk.reads("/w/b.rs");
        }
        talk.goes_to(CLAUDE);
        assert_eq!(talk.editor.close_document(file), Ok(()));
        talk.keys("' m");
        assert_eq!(talk.at_view(), CLAUDE);
        talk.reads("/w/a.rs");
        if with_view {
            assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
        } else {
            assert_eq!(talk.views(), ["a.rs"]);
        }
        assert_eq!(talk.editor.focused_view().selection().primary().from(), 4);
    }
}

#[test]
fn a_reviewed_file_shows_its_changes_in_the_view_for_files() {
    let mut talk = Talk::started();
    talk.prompted(1);
    talk.reads_beside("/w/b.rs");
    talk.goes_to(PROMPT);
    talk.reviews(2, vec![changed(FileChange::Modified, "a.rs")]);
    talk.opens(Ok(base("old\n")));
    talk.file_read("a.rs");
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    assert_eq!(
        talk.editor.focused_view().changes_base(),
        Some(ChangesBase::Review)
    );
}

#[test]
fn a_split_asked_for_splits_the_view_for_files() {
    let split = |talk: &mut Talk| {
        talk.editor
            .run_typed("vsplit /w/a.rs", talk.now)
            .unwrap_or_else(|err| panic!("{err}"));
    };
    let (mut talk, _) = Talk::beside();
    talk.reads("/w/b.rs");
    talk.goes_to(PROMPT);
    split(&mut talk);
    assert_eq!(talk.views(), ["b.rs", "a.rs", CLAUDE, PROMPT]);
    assert_eq!(talk.at_view(), "a.rs");

    let mut alone = Talk::started();
    split(&mut alone);
    let place = alone
        .editor
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::File(FileRequest::Open { place, .. }) => Some(place),
            _ => None,
        })
        .unwrap_or_else(|| panic!("not asked for"));
    alone
        .editor
        .open_file(PathBuf::from("/w/a.rs"), text("a\n"), place);
    assert_eq!(alone.views(), ["a.rs", CLAUDE, PROMPT]);

    let mut narrow = Talk::started();
    narrow.wide(19);
    assert_eq!(
        narrow.editor.run_typed("vsplit /w/a.rs", narrow.now),
        Err(EditorError::NoRoom)
    );
}

#[test]
fn files_marked_in_a_picker_split_the_view_for_files() {
    for with_view in [true, false] {
        let mut talk = Talk::started();
        talk.reads_beside("/w/a.rs");
        talk.reads("/w/b.rs");
        if !with_view {
            let view = talk.view("b.rs");
            assert_eq!(talk.editor.close_view(view), Ok(()));
        }
        talk.goes_to(PROMPT);
        talk.editor.set_mode(Mode::Normal);
        talk.command("buffer_picker");
        type_text(&mut talk.editor, "rs");
        answer(&mut talk.editor);
        talk.keys("tab tab C-v");
        let mut views = talk.views();
        assert_eq!(views.split_off(views.len() - 2), [CLAUDE, PROMPT]);
        assert_eq!(views.len(), if with_view { 3 } else { 2 }, "{views:?}");
    }
}

#[test]
fn a_preview_from_a_panel_leaves_the_keys_there() {
    let (mut talk, file) = Talk::beside();
    let problem = |start| Diagnostic {
        start,
        end: start + 1,
        severity: Severity::Error,
        message: "bad".to_owned(),
        source: None,
        code: None,
        docs: None,
        server: 0,
    };
    talk.editor
        .set_diagnostics(file, vec![problem(0), problem(4)])
        .unwrap_or_else(|err| panic!("{err}"));
    talk.editor.settle_panels();
    let view = talk.view("a.rs");
    assert_eq!(talk.editor.close_view(view), Ok(()));
    talk.goes_to(CLAUDE);
    talk.editor.set_mode(Mode::Normal);
    let (top, line) = (talk.editor.layout().clone(), talk.editor.focused());
    talk.keys("space d j j");
    let problems = |talk: &Talk| {
        let panel = talk.editor.panel_of(PanelKind::Problems);
        panel.is_some_and(|panel| talk.editor.focused_on() == Focus::Panel(panel.id()))
    };
    assert!(problems(&talk));
    assert_eq!(talk.views(), ["a.rs"]);
    talk.keys("esc");
    assert!(!problems(&talk));
    assert_eq!(talk.views(), [CLAUDE, PROMPT]);
    assert_eq!(talk.at_view(), CLAUDE);
    assert_eq!(talk.editor.focused(), line);
    let area = glyph_editor::Area::new(0, 0, 100, 100);
    let sizes = |layout: &glyph_editor::Layout| {
        let areas = layout.areas(area, glyph_editor::Gaps::default());
        areas.into_iter().map(|(_, area)| area).collect::<Vec<_>>()
    };
    assert_eq!(sizes(talk.editor.layout()), sizes(&top));
    talk.keys("space d j k");
    assert_eq!(talk.views(), ["a.rs"]);
    talk.keys("ret");
    assert!(!problems(&talk));
    assert_eq!(talk.at_view(), "a.rs");
}

#[test]
fn without_room_the_file_takes_the_conversations_place() {
    for from in [CLAUDE, PROMPT] {
        let mut talk = Talk::started();
        talk.keys("h i");
        talk.wide(19);
        talk.goes_to(from);
        let conversation = talk.document(CLAUDE);
        let place = talk.view(CLAUDE);
        talk.reads("/w/a.rs");
        assert_eq!(talk.views(), ["a.rs"]);
        assert_eq!(talk.editor.focused(), place);
        assert_eq!(talk.editor.mode(), Mode::Normal);
        talk.clicks(conversation);
        assert_eq!(talk.views(), [CLAUDE, PROMPT]);
        assert_eq!(talk.at_view(), PROMPT);
        assert_eq!(talk.typed(), "hi");
    }
}

#[test]
fn the_tab_of_a_conversation_goes_to_where_it_is_shown() {
    let (mut talk, _) = Talk::beside();
    let conversation = talk.document(CLAUDE);
    talk.goes_to("a.rs");
    talk.clicks(conversation);
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    assert_eq!(talk.at_view(), CLAUDE);

    talk.goes_to("a.rs");
    talk.editor.set_mode(Mode::Normal);
    talk.keys("g n");
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    assert_eq!(talk.at_view(), CLAUDE);
    talk.keys("g n");
    assert_eq!(talk.at_view(), "a.rs");

    talk.command("buffer_picker");
    type_text(&mut talk.editor, "claude");
    answer(&mut talk.editor);
    talk.keys("ret");
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    assert_eq!(talk.at_view(), CLAUDE);
}

#[test]
fn a_conversation_not_in_view_comes_with_its_prompt() {
    let hidden = || {
        let (mut talk, _) = Talk::beside();
        talk.goes_to("a.rs");
        talk.editor.set_mode(Mode::Normal);
        talk.editor.close_other_views();
        assert_eq!(talk.views(), ["a.rs"]);
        talk
    };
    let mut talk = hidden();
    let conversation = talk.document(CLAUDE);
    talk.clicks(conversation);
    assert_eq!(talk.views(), [CLAUDE, PROMPT]);
    assert_eq!(talk.at_view(), PROMPT);
    assert_eq!(talk.editor.mode(), Mode::Normal);

    let mut talk = hidden();
    talk.keys("g n");
    assert_eq!(talk.views(), [CLAUDE, PROMPT]);
    assert_eq!(talk.at_view(), CLAUDE, "for the next g n");
    assert_eq!(talk.editor.mode(), Mode::Normal);
}

#[test]
fn the_tab_of_another_conversation_takes_the_place_of_the_one_shown() {
    let mut talk = Talk::three();
    talk.reads_beside("/w/a.rs");
    let first = talk
        .editor
        .documents()
        .find(|(_, doc)| doc.name() == "Claude: one")
        .map_or_else(|| panic!("no first"), |(id, _)| id);
    talk.clicks(first);
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    assert_eq!(
        talk.editor.focused_document().name(),
        "prompt to Claude: one"
    );
}

#[test]
fn the_tab_of_a_plan_goes_to_the_agents_views() {
    let mut talk = Talk::planned();
    talk.reads_beside("/w/a.rs");
    let plan = talk.document(PLAN);
    talk.clicks(plan);
    assert_eq!(talk.views(), ["a.rs", PLAN, PROMPT]);
    let conversation = talk.document(CLAUDE);
    talk.goes_to("a.rs");
    talk.clicks(conversation);
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    talk.goes_to("a.rs");
    talk.clicks(plan);
    assert_eq!(talk.views(), ["a.rs", PLAN, PROMPT]);
    assert_eq!(talk.at_view(), PLAN);
}

#[test]
fn closing_a_file_shows_another_file_or_closes_its_view() {
    let (mut talk, _) = Talk::beside();
    talk.reads("/w/b.rs");
    talk.clicks(talk.document(CLAUDE));
    talk.goes_to("b.rs");
    talk.editor.set_mode(Mode::Normal);
    talk.command("buffer_close");
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    talk.command("buffer_close");
    assert_eq!(talk.views(), [CLAUDE, PROMPT]);
    assert!(talk.editor.dashboard().is_none());
}

#[test]
fn closing_the_last_file_brings_back_a_conversation_not_in_view() {
    let mut talk = Talk::started();
    talk.wide(19);
    talk.reads("/w/a.rs");
    assert_eq!(talk.views(), ["a.rs"]);
    talk.command("buffer_close");
    assert_eq!(talk.views(), [CLAUDE, PROMPT]);
    assert_eq!(talk.editor.mode(), Mode::Normal);
}
