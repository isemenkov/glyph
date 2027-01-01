//! The conversation and its prompt as one item, and the conversation going
//! along with what is written.

use glyph_editor::{
    Area, Axis, ClickKind, Direction, EditorError, Gaps, LayoutRoom, UiRequest, Unit, WindowId,
};

use super::plans::FIRST;
use super::views::{CLAUDE, PAGE, PLAN, PROMPT};
use super::*;
use crate::common::taken;
use crate::picker::{answer, type_text};

const AREA: Area = Area::new(0, 0, 1000, 1000);

fn lines(n: usize) -> String {
    "line\n".repeat(n)
}

impl Talk {
    fn heights(&self) -> Vec<u32> {
        let areas = self.editor.layout().areas(AREA, Gaps::default());
        areas.iter().map(|(_, area)| area.height).collect()
    }

    /// Lets sizes be set by hand, in rows of 10 units.
    fn with_room(&mut self) {
        self.editor.set_layout_room(LayoutRoom {
            area: AREA,
            cell: (10.0, 10.0),
            ..LayoutRoom::default()
        });
    }

    fn normal(&mut self) {
        self.editor.set_mode(Mode::Normal);
    }

    /// The line at the top of the conversation's view.
    fn top(&self) -> usize {
        let lines = self.said().split('\n').count();
        self.editor
            .view(self.view(CLAUDE))
            .map_or(0, |view| view.top_row(lines))
    }

    fn end_is_shown(&self) -> bool {
        let rows = self.editor.view(self.view(CLAUDE));
        let rows = rows.map_or(0, glyph_editor::View::height);
        self.top() + rows >= self.said().split('\n').count()
    }

    fn wheel(&mut self, rows: isize) {
        let view = self.view(CLAUDE);
        self.editor
            .scroll_view(view, rows)
            .unwrap_or_else(|err| panic!("{err}"));
    }

    fn click_line(&mut self, line: usize) {
        let view = self.view(CLAUDE);
        let pos = self
            .editor
            .document(self.document(CLAUDE))
            .map_or(0, |doc| doc.text().line_to_char(line));
        self.editor
            .click(view, pos, Unit::Grapheme, ClickKind::Replace)
            .unwrap_or_else(|err| panic!("{err}"));
        self.editor.release();
    }

    /// Fifty lines in a view of ten, the keys in the prompt.
    fn long() -> Self {
        let mut talk = Self::started();
        talk.size(10);
        talk.event(piece(1, &lines(50)));
        assert!(talk.end_is_shown());
        talk
    }

    fn closes_everything(&mut self) {
        let ends = self.requests();
        assert_eq!(ends, closed());
        let mut left = self.editor.documents();
        assert!(!left.any(|(_, doc)| doc.name().contains(CLAUDE)));
    }
}

type Way = fn(&mut Talk);

#[test]
fn closing_either_part_closes_both_views_and_keeps_the_agent() {
    let ways: [(&str, Way); 3] = [
        ("C-w q", |talk| talk.keys("C-w q")),
        (":q", |talk| talk.keys(": q ret")),
        ("wonly", |talk| {
            talk.goes_to("a.rs");
            talk.keys("C-w o");
        }),
    ];
    for (name, way) in ways {
        for from in [CLAUDE, PROMPT] {
            let (mut talk, _) = Talk::beside();
            talk.keys("h i");
            talk.goes_to(from);
            talk.normal();
            way(&mut talk);
            assert_eq!(talk.views(), ["a.rs"], "{name} {from}");
            assert_eq!(talk.at_view(), "a.rs", "{name} {from}");
            assert_eq!(talk.requests(), [], "{name} {from}");
            let tab = talk.document(CLAUDE);
            talk.clicks(tab);
            assert_eq!(talk.views(), [CLAUDE, PROMPT], "{name} {from}");
            assert_eq!(talk.typed(), "hi", "{name} {from}");
        }
    }
}

#[test]
fn closing_from_the_prompt_while_typing_goes_to_normal_mode() {
    let (mut talk, _) = Talk::beside();
    talk.command("wclose");
    assert_eq!(talk.views(), ["a.rs"]);
    assert_eq!(talk.editor.mode(), Mode::Normal);
}

#[test]
fn writing_and_quitting_has_nothing_to_write_and_closes_nothing() {
    for from in [CLAUDE, PROMPT] {
        let (mut talk, _) = Talk::beside();
        talk.goes_to(from);
        talk.normal();
        assert!(talk.editor.run_typed("wq", talk.now).is_err(), "{from}");
        assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT], "{from}");
    }
}

#[test]
fn closing_the_other_views_keeps_both_parts() {
    for from in [CLAUDE, PROMPT] {
        let (mut talk, _) = Talk::beside();
        talk.goes_to(from);
        talk.normal();
        talk.keys("C-w o");
        assert_eq!(talk.views(), [CLAUDE, PROMPT], "{from}");
        assert_eq!(talk.at_view(), from);
    }
}

#[test]
fn alone_in_the_window_the_pair_is_the_last_view() {
    for from in [CLAUDE, PROMPT] {
        let mut talk = Talk::started();
        talk.goes_to(from);
        talk.normal();
        let focused = talk.editor.focused();
        assert_eq!(
            talk.editor.close_view(focused),
            Err(EditorError::LastView),
            "{from}"
        );
        talk.keys(": q ret");
        assert_eq!(talk.views(), [CLAUDE, PROMPT], "{from}");
        let asked = taken(&mut talk.editor);
        assert!(
            talk.editor.prompt().is_some()
                || asked
                    .iter()
                    .any(|request| matches!(request, Request::Ui(UiRequest::Quit { .. }))),
            "{from}"
        );

        let mut two = Talk::started();
        two.goes_to(from);
        two.normal();
        let first = two.editor.active_window();
        two.editor.new_window();
        two.keys(": q ret");
        assert!(!two.editor.windows().contains(&first), "{from}");
        assert_eq!(two.editor.windows().len(), 1, "{from}");
        assert_eq!(two.views(), [CLAUDE, PROMPT], "{from}");
    }
}

#[test]
fn closing_the_buffer_closes_its_place_beside_a_file() {
    let ways: [(&str, Way); 4] = [
        (":bc", |talk| talk.keys(": b c ret")),
        ("prompt", |talk| {
            talk.goes_to(PROMPT);
            talk.keys(": b c ret");
        }),
        ("tab", |talk| {
            talk.goes_to(PROMPT);
            talk.editor.set_mode(Mode::Insert);
            let tab = talk.document(CLAUDE);
            assert_eq!(talk.editor.close_tab(tab), Ok(true));
            assert_eq!(talk.editor.mode(), Mode::Normal);
        }),
        ("picker", |talk| {
            talk.command("buffer_picker");
            type_text(&mut talk.editor, "claude");
            answer(&mut talk.editor);
            talk.keys("A-d");
        }),
    ];
    for (name, way) in ways {
        let (mut talk, _) = Talk::beside();
        talk.keys("h i ret");
        talk.sent();
        talk.goes_to(CLAUDE);
        talk.normal();
        way(&mut talk);
        assert_eq!(talk.views(), ["a.rs"], "{name}");
        talk.closes_everything();
    }
}

#[test]
fn alone_the_place_shows_the_last_other_file_or_the_dashboard() {
    for from in [CLAUDE, PROMPT] {
        let (mut talk, _) = Talk::beside();
        talk.goes_to(from);
        talk.normal();
        talk.keys("C-w o : b c ret");
        assert_eq!(talk.views(), ["a.rs"], "{from}");
        assert!(talk.editor.dashboard().is_none());

        let mut last = Talk::started();
        last.goes_to(from);
        last.normal();
        last.keys(": b c ret");
        assert_eq!(last.editor.layout().leaves().len(), 1, "{from}");
        assert!(last.editor.dashboard().is_some(), "{from}");
    }
}

#[test]
fn of_several_conversations_another_comes_with_its_prompt() {
    let mut talk = Talk::three();
    talk.normal();
    talk.keys(": b c ret");
    assert_eq!(talk.views(), [CLAUDE, PROMPT]);
    assert!(
        !talk
            .editor
            .documents()
            .any(|(_, doc)| doc.name() == "Claude: three")
    );
}

#[test]
fn closing_the_buffer_ends_the_agent_once_in_two_windows() {
    let (mut talk, _) = Talk::beside();
    talk.keys("h i ret");
    talk.sent();
    talk.normal();
    talk.editor.new_window();
    talk.keys(": b c ret");
    assert_eq!(talk.views(), ["a.rs"]);
    let other = talk.editor.windows()[1];
    assert_eq!(talk.editor.show_window(other), Ok(()));
    assert_eq!(talk.views(), ["a.rs"]);
    talk.closes_everything();
}

#[test]
fn closing_a_plan_or_the_usage_page_brings_the_conversation_back() {
    for from_file in [false, true] {
        for page in [PLAN, PAGE] {
            let mut talk = Talk::planned();
            if from_file {
                talk.reads_beside("/w/a.rs");
            }
            talk.goes_to(PLAN);
            if page == PAGE {
                talk.goes_to(PROMPT);
                talk.command("agent_usage");
            }
            assert_eq!(talk.at_view(), page);
            talk.keys(": b c ret");
            let mut views = talk.views();
            assert_eq!(views.split_off(views.len() - 2), [CLAUDE, PROMPT], "{page}");
            assert_eq!(views.len(), usize::from(from_file), "{page}");
            assert!(talk.end_is_shown(), "{page}");
        }
    }
}

#[test]
fn a_split_of_a_plan_closes_beside_the_file_shown_next() {
    let mut talk = Talk::planned();
    talk.reads_beside("/w/a.rs");
    talk.goes_to(PLAN);
    talk.keys("C-w v");
    assert_eq!(talk.views(), ["a.rs", PLAN, PROMPT, PLAN]);
    talk.keys(": b c ret");
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
}

#[test]
fn closing_the_document_of_a_plan_brings_the_conversation_back() {
    let mut talk = Talk::planned();
    let plan = talk.document(PLAN);
    assert_eq!(talk.editor.close_document(plan), Ok(()));
    assert_eq!(talk.views(), [CLAUDE, PROMPT]);

    talk.command("agent_plan");
    assert_eq!(talk.views(), [PLAN, PROMPT]);
    assert_eq!(talk.text_of(PLAN), FIRST);
    let conversation = talk.document(CLAUDE);
    assert_eq!(
        talk.editor.close_document(conversation),
        Err(EditorError::LastView)
    );
    talk.reads("/w/a.rs");
    assert_eq!(talk.editor.close_document(conversation), Ok(()));
    assert_eq!(talk.views(), ["a.rs"]);
}

#[test]
fn closing_from_the_prompt_closes_what_stands_above_it() {
    for page in [PLAN, PAGE] {
        let mut talk = Talk::planned();
        talk.reads_beside("/w/a.rs");
        talk.goes_to(PROMPT);
        if page == PAGE {
            talk.command("agent_usage");
        }
        assert_eq!(talk.views(), ["a.rs", page, PROMPT]);
        talk.goes_to(PROMPT);
        talk.normal();
        talk.keys(": b c ret");
        assert_eq!(talk.views(), ["a.rs"], "{page}");
    }
}

#[test]
fn a_split_is_outside_the_page_and_closes_alone() {
    for from in [CLAUDE, PROMPT] {
        for axis in ["v", "s"] {
            let (mut talk, _) = Talk::beside();
            talk.goes_to(from);
            if from == PROMPT {
                talk.editor.set_mode(Mode::Insert);
                talk.command(if axis == "v" { "vsplit" } else { "hsplit" });
            } else {
                talk.normal();
                talk.keys(&format!("C-w {axis}"));
            }
            assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT, CLAUDE]);
            assert_eq!(talk.at_view(), CLAUDE);
            assert_eq!(talk.editor.mode(), Mode::Normal);
            talk.keys("C-w q");
            assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);

            talk.goes_to(CLAUDE);
            talk.keys(&format!("C-w {axis}"));
            talk.keys(": b c ret");
            assert_eq!(talk.views(), ["a.rs"], "{from} {axis}");
        }
    }
}

#[test]
fn a_split_left_alone_gets_its_prompt_back_by_the_tab() {
    let (mut talk, _) = Talk::beside();
    talk.goes_to(CLAUDE);
    talk.normal();
    talk.keys("C-w v");
    talk.goes_to(PROMPT);
    talk.keys("C-w q");
    assert_eq!(talk.views(), ["a.rs", CLAUDE]);
    let tab = talk.document(CLAUDE);
    talk.clicks(tab);
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    assert_eq!(talk.at_view(), PROMPT);
}

#[test]
fn a_page_too_low_to_halve_is_not_split() {
    let mut talk = Talk::started();
    let prompt = talk.view(PROMPT);
    assert_eq!(talk.editor.set_view_size(prompt, 3, 80), Ok(()));
    talk.goes_to(CLAUDE);
    assert_eq!(
        talk.editor.split_view(Axis::Horizontal),
        Err(EditorError::NoRoom)
    );
}

#[test]
fn moving_and_equalizing_keep_the_share_of_the_prompt() {
    let (mut talk, _) = Talk::beside();
    talk.normal();
    talk.with_room();
    talk.keys("C-w A-k");
    assert_eq!(talk.heights(), [1000, 510, 490]);
    talk.editor.resize_view(Axis::Horizontal, 39, false);
    assert_eq!(talk.heights(), [1000, 900, 100]);
    talk.keys("C-w =");
    assert_eq!(talk.heights(), [1000, 900, 100]);
    talk.keys("C-w H");
    assert_eq!(talk.views(), [CLAUDE, PROMPT, "a.rs"]);
    assert_eq!(talk.heights(), [900, 100, 1000]);
    talk.goes_to(CLAUDE);
    talk.keys("C-w J");
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    assert_eq!(talk.heights(), [500, 450, 50]);
    talk.keys("C-w j");
    assert_eq!(talk.at_view(), PROMPT);
    talk.editor.focus_direction(Direction::Up);
    assert_eq!(talk.at_view(), CLAUDE);
}

#[test]
fn a_new_window_shows_both_parts() {
    for from in [CLAUDE, PROMPT] {
        let mut talk = Talk::started();
        talk.goes_to(from);
        talk.normal();
        talk.with_room();
        talk.goes_to(PROMPT);
        talk.editor.resize_view(Axis::Horizontal, 40, false);
        talk.goes_to(from);
        let window: WindowId = talk.editor.new_window();
        assert_eq!(talk.editor.show_window(window), Ok(()));
        assert_eq!(talk.views(), [CLAUDE, PROMPT], "{from}");
        assert_eq!(talk.heights(), [900, 100], "{from}");
        assert_eq!(talk.at_view(), from);
    }
}

#[test]
fn a_plan_asked_for_from_a_file_comes_with_the_prompt() {
    let mut talk = Talk::planned();
    talk.reads("/w/a.rs");
    talk.keys("C-w o");
    let plan = talk.document(PLAN);
    talk.clicks(plan);
    assert_eq!(talk.views(), [PLAN, PROMPT]);
    assert_eq!(talk.at_view(), PLAN);
    assert_eq!(talk.editor.mode(), Mode::Normal);
}

#[test]
fn from_the_prompt_the_view_goes_along_while_its_end_is_in_sight() {
    let mut talk = Talk::long();
    talk.wheel(-20);
    let read = talk.top();
    talk.event(piece(1, &lines(5)));
    assert_eq!(talk.top(), read, "scrolled up it stays");
    talk.wheel(100);
    talk.event(piece(1, &lines(5)));
    assert!(talk.end_is_shown(), "scrolled back down");

    let line = talk.top() + 4;
    talk.click_line(line);
    talk.goes_to(PROMPT);
    talk.event(piece(1, &lines(5)));
    assert!(talk.end_is_shown(), "after a click in the text");

    let line = talk.top() + 4;
    talk.click_line(line);
    talk.goes_to(PROMPT);
    talk.size(6);
    assert!(talk.end_is_shown(), "after a resize");
    talk.size(12);
    talk.event(piece(1, &lines(5)));
    assert!(talk.end_is_shown(), "after another");
}

#[test]
fn the_scrollbar_brings_the_view_back_to_the_end() {
    let mut talk = Talk::long();
    talk.wheel(-20);
    let view = talk.view(CLAUDE);
    assert_eq!(talk.editor.scroll_view_to(view, 1000), Ok(true));
    talk.goes_to(CLAUDE);
    talk.event(piece(1, &lines(5)));
    assert!(talk.end_is_shown());
}

#[test]
fn a_last_line_longer_than_the_view_is_gone_along_with() {
    let mut talk = Talk::started();
    talk.size(3);
    talk.event(piece(1, &lines(10)));
    for _ in 0..4 {
        talk.event(piece(1, &"word ".repeat(200)));
        assert!(talk.end_is_shown());
    }
}

#[test]
fn with_the_keys_in_the_conversation_its_cursor_decides() {
    let mut talk = Talk::long();
    talk.goes_to(CLAUDE);
    talk.normal();
    talk.event(piece(1, &lines(5)));
    assert!(talk.end_is_shown());
    talk.keys("k k");
    let read = talk.top();
    talk.event(piece(1, &lines(5)));
    assert_eq!(talk.top(), read, "k gets away");
    talk.keys("g e");
    talk.event(piece(1, &lines(5)));
    assert!(talk.end_is_shown(), "the end starts it again");
    talk.keys("k k k");
    talk.wheel(-20);
    talk.wheel(100);
    talk.event(piece(1, &lines(5)));
    assert!(talk.end_is_shown(), "so does the wheel");
}

#[test]
fn a_click_in_the_text_goes_on_following() {
    let mut talk = Talk::long();
    let line = talk.top() + 4;
    talk.click_line(line);
    talk.event(piece(1, &lines(5)));
    assert!(talk.end_is_shown());
}

#[test]
fn a_click_follows_on_after_a_resize_and_in_a_split() {
    let mut talk = Talk::long();
    talk.click_line(talk.top() + 4);
    talk.size(6);
    assert!(talk.end_is_shown(), "after a resize");
    talk.click_line(talk.top() + 2);
    talk.normal();
    talk.keys("C-w v");
    talk.event(piece(1, &lines(5)));
    assert!(talk.end_is_shown(), "after a split");
    let split = talk.editor.focused();
    let rows = talk.said().split('\n').count();
    let view = talk.editor.view(split);
    assert!(view.is_ok_and(|view| view.top_row(rows) + view.height() >= rows));
}

#[test]
fn nothing_moves_while_the_pointer_is_pressed() {
    let mut talk = Talk::long();
    let (view, line) = (talk.view(CLAUDE), talk.top() + 4);
    let pos = talk
        .editor
        .document(talk.document(CLAUDE))
        .map_or(0, |doc| doc.text().line_to_char(line));
    let pressed = talk
        .editor
        .click(view, pos, Unit::Grapheme, ClickKind::Replace);
    assert_eq!(pressed, Ok(true));
    let read = talk.top();
    talk.event(piece(1, &lines(5)));
    assert_eq!(talk.top(), read);
    talk.editor.release();
    talk.event(piece(1, &lines(5)));
    assert!(talk.end_is_shown());
}

#[test]
fn a_word_selected_by_the_pointer_stays_until_a_click() {
    let mut talk = Talk::long();
    let (view, line) = (talk.view(CLAUDE), talk.top() + 4);
    assert_eq!(
        talk.editor.click_line(view, line, ClickKind::Replace),
        Ok(true)
    );
    talk.editor.release();
    let read = talk.top();
    talk.goes_to(PROMPT);
    talk.event(piece(1, "a"));
    assert_eq!(talk.top(), read);
    talk.click_line(line);
    talk.event(piece(1, &lines(5)));
    assert!(talk.end_is_shown());
}

#[test]
fn up_stays_in_either_view_until_the_end_is_gone_to() {
    let ways: [(&str, Way); 5] = [
        ("end", |talk| talk.keys("g e")),
        ("down", |talk| talk.keys("j j j")),
        ("wheel", |talk| talk.wheel(3)),
        ("prompt", |talk| {
            talk.goes_to(PROMPT);
            talk.editor.set_mode(Mode::Insert);
            talk.keys("h i ret");
            talk.sent();
        }),
        ("shown again", |talk| {
            talk.reads("/w/a.rs");
            talk.clicks(talk.document(CLAUDE));
        }),
    ];
    for (name, way) in ways {
        let mut talk = Talk::long();
        talk.goes_to(CLAUDE);
        talk.normal();
        talk.keys("k k");
        talk.goes_to(PROMPT);
        let read = talk.top();
        talk.event(piece(1, "a"));
        assert_eq!(talk.top(), read, "{name}");
        talk.goes_to(CLAUDE);
        way(&mut talk);
        talk.event(piece(1, &lines(5)));
        assert!(talk.end_is_shown(), "{name}");
    }
}

#[test]
fn half_a_page_up_by_a_key_stays() {
    let mut talk = Talk::long();
    talk.goes_to(CLAUDE);
    talk.normal();
    talk.keys("C-u C-u");
    let read = talk.top();
    talk.event(piece(1, &lines(5)));
    assert_eq!(talk.top(), read);
}

#[test]
fn a_selection_stays() {
    let mut talk = Talk::long();
    talk.goes_to(CLAUDE);
    talk.normal();
    talk.keys("g e v k k");
    let selection = |talk: &Talk| {
        talk.editor
            .view(talk.view(CLAUDE))
            .map(|v| v.selection().clone())
    };
    let before = selection(&talk);
    let read = talk.top();
    talk.event(piece(1, &lines(5)));
    assert_eq!(selection(&talk), before);
    talk.goes_to(PROMPT);
    talk.event(piece(1, &lines(5)));
    assert_eq!(selection(&talk), before);
    assert_eq!(talk.top(), read);
}

#[test]
fn shown_again_it_is_at_the_end() {
    let mut talk = Talk::long();
    talk.wheel(-30);
    talk.reads("/w/a.rs");
    talk.keys("C-w o");
    talk.event(piece(1, &lines(30)));
    let tab = talk.document(CLAUDE);
    talk.clicks(tab);
    assert!(talk.end_is_shown());
}

#[test]
fn a_question_that_waits_stays_in_sight() {
    let mut talk = Talk::long();
    talk.asks("q", "make");
    assert!(talk.question_is_open());
    let shown = |talk: &Talk| {
        let said = talk.said();
        let at = said.lines().position(|line| line.contains("make"));
        at.is_some_and(|line| line >= talk.top())
    };
    assert!(shown(&talk));
    for block in 2..30 {
        talk.event(whole(block, &lines(3)));
        assert!(shown(&talk), "{block}");
    }
    assert!(!talk.end_is_shown());
    talk.keys("y");
    assert!(talk.end_is_shown(), "answered, it goes along again");
    talk.event(piece(40, &lines(30)));
    assert!(talk.end_is_shown());
}
