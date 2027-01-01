//! The row at the end of a conversation that says what the agent does.

use glyph_agent::{Step, TaskEnd};
use glyph_editor::{BlockSource, ROW_UNITS, Top, VirtualRow};

use super::plans::{FIRST, choice, colors, plan};
use super::progress::{asked, bash, call, result};
use super::views::{CLAUDE, PROMPT};
use super::*;

fn lines(n: usize) -> String {
    "line\n".repeat(n)
}

impl Talk {
    /// The rows after the text in the view, once the round of input is
    /// over.
    fn after_text(&mut self, view: ViewId) -> Vec<VirtualRow> {
        self.editor.take_requests();
        let lines = self.said_in(view).split('\n').count();
        let view = self.editor.view(view);
        let blocks = view.map_or(&[][..], |view| view.rows().blocks());
        let after = blocks.iter().filter(|block| block.line >= lines);
        after.flat_map(|block| block.rows.to_vec()).collect()
    }

    fn said_in(&self, view: ViewId) -> String {
        self.editor
            .view(view)
            .and_then(|view| self.editor.document(view.document()))
            .map_or_default(|doc| doc.text().to_string())
    }

    /// The row in the view, without its bar.
    fn step_in(&mut self, view: ViewId) -> Option<String> {
        let rows = self.after_text(view);
        let [empty, step] = rows.as_slice() else {
            assert_eq!(rows, []);
            return None;
        };
        assert_eq!(*empty, VirtualRow::default());
        let text = step.sketch();
        Some(text.strip_prefix("│ ").unwrap_or(&text).to_owned())
    }

    fn step(&mut self) -> Option<String> {
        self.step_in(self.view(CLAUDE))
    }

    fn top_of(&self, view: ViewId) -> Top {
        self.editor
            .view(view)
            .map_or_default(glyph_editor::View::anchor)
    }

    fn last_row_is_shown(&mut self, view: ViewId) -> bool {
        self.editor.take_requests();
        let height = self.editor.view(view).map_or(0, glyph_editor::View::height);
        let top = self.top_of(view);
        self.editor
            .view_rows(view)
            .is_ok_and(|rows| rows.last() <= rows.forward_units(top, height * ROW_UNITS))
    }

    fn cursor_is_shown(&self, view: ViewId) -> bool {
        let (Ok(rows), Ok(v)) = (self.editor.view_rows(view), self.editor.view(view)) else {
            return false;
        };
        let cursor = rows.row_of_pos(v.selection().primary().head);
        let top = rows.clamp(v.anchor());
        top <= cursor && cursor <= rows.forward_units(top, v.height() * ROW_UNITS)
    }

    fn rows_by_wheel(&mut self, view: ViewId, rows: isize) {
        self.editor
            .scroll_view(view, rows)
            .unwrap_or_else(|err| panic!("{err}"));
    }
}

#[test]
fn rows_after_the_text_are_gone_along_with() {
    for height in [1, 2, 3, 4, 5, 10] {
        let mut talk = Talk::started();
        talk.event(piece(1, &lines(30)));
        talk.event(Event::End(End::Done));
        talk.size(height);
        let view = talk.view(CLAUDE);
        let count = talk.said().split('\n').count();
        let rows = vec![VirtualRow::default(); 4];
        let block = glyph_editor::Block {
            line: count,
            rows: rows.into(),
        };
        talk.editor
            .set_blocks(view, BlockSource::Test, vec![block])
            .unwrap_or_else(|err| panic!("{err}"));
        talk.event(Event::Notice("more".to_owned()));
        assert!(talk.cursor_is_shown(view), "{height}");
        let top = talk.top_of(view);
        talk.rows_by_wheel(view, -5);
        assert!(talk.top_of(view) < top, "{height}");
        let read = talk.top_of(view);
        talk.event(Event::Notice("more".to_owned()));
        assert_eq!(talk.top_of(view), read, "{height}");
        talk.rows_by_wheel(view, 100);
        talk.event(Event::Notice("more".to_owned()));
        assert!(talk.cursor_is_shown(view), "{height}");
    }
}

#[test]
fn the_row_says_what_the_status_line_says() {
    let mut talk = Talk::started();
    assert_eq!(talk.step(), None);
    talk.keys("h i ret");
    let saving = talk.editor.take_requests();
    assert_eq!(talk.step().as_deref(), Some("● saves the project's state"));
    for request in saving {
        if let Request::Agent(AgentRequest::Snapshot { step, .. }) = request {
            talk.editor.agent_snapshot(step, Err("not here".to_owned()));
        }
    }
    let events = [
        (Event::Step(Step::Thinks(Some(297))), 8),
        (Event::Step(Step::Writes), 3),
        (Event::Step(Step::Prepares(glyph_agent::Tool::Write)), 65),
        (call("a", bash("make", "Test it")), 0),
        (call("b", bash("true", "Another")), 2),
        (result("a", "", false), 1),
        (result("b", "", false), 1),
    ];
    for (event, seconds) in events {
        talk.after(1, event);
        let status = talk.later(seconds);
        let step = talk.step().unwrap_or_else(|| panic!("no row: {status}"));
        assert_eq!(step.trim_start_matches(['●', '○', ' ']), status);
    }
    talk.after(1, Event::End(End::Done));
    assert_eq!(talk.step(), None);
}

#[test]
fn the_dot_changes_with_each_second() {
    let mut talk = Talk::started();
    talk.after(0, Event::Started(session()));
    talk.after(0, Event::Step(Step::Thinks(None)));
    assert_eq!(talk.step().as_deref(), Some("● thinking"));
    talk.later(1);
    assert_eq!(talk.step().as_deref(), Some("○ thinking 0:01"));
    talk.later(1);
    assert_eq!(talk.step().as_deref(), Some("● thinking 0:02"));
    run(&mut talk.editor, "agent_stop", 1, talk.now);
    assert_eq!(talk.step().as_deref(), Some("● stopping"));
    talk.later(1);
    assert_eq!(talk.step().as_deref(), Some("● stopping"));
    assert_eq!(talk.editor.activity_deadline(talk.now), None);
    talk.after(0, Event::End(End::Stopped));
    assert_eq!(talk.step(), None);
}

fn session() -> Session {
    Session {
        id: "s".to_owned(),
        model: String::new(),
        folder: String::new(),
        version: String::new(),
        mode: AgentMode::Ask,
    }
}

#[test]
fn a_turn_that_fails_or_loses_its_agent_has_no_row() {
    let mut talk = Talk::started();
    talk.event(piece(1, "a"));
    assert!(talk.step().is_some());
    talk.event(failed(FailureKind::Other, "no"));
    assert_eq!(talk.step(), None);
    talk.event(piece(2, "b"));
    assert!(talk.step().is_some());
    let gone = AgentEnd::Ended {
        reason: "gone".to_owned(),
        stderr: Vec::new(),
    };
    talk.editor.agent_ended(1, gone);
    assert_eq!(talk.step(), None);
}

#[test]
fn what_runs_in_the_background_alone_has_no_row() {
    let mut talk = Talk::with_tasks();
    assert!(talk.state().ends_with("2 in background"));
    assert_eq!(talk.step(), None);
    talk.after(
        1,
        Event::TaskEnded {
            task: "a".to_owned(),
            call: Some("a".to_owned()),
            how: Some(TaskEnd::Done),
        },
    );
    assert_eq!(talk.step(), None);
}

#[test]
fn the_row_makes_place_for_what_waits_for_the_user() {
    let mut talk = Talk::started();
    talk.after(0, call("a", bash("make", "Test it")));
    assert!(talk.step().is_some());
    talk.after(0, asked("q", "a", bash("make", "Test it")));
    assert_eq!(talk.step(), None);
    talk.keys("y");
    assert_eq!(talk.step().as_deref(), Some("● Test it"));
    talk.keys("h");
    talk.event(plan("p", FIRST));
    assert!(talk.state().ends_with("offers a plan"));
    assert_eq!(talk.step(), None);

    let mut talk = Talk::started();
    talk.event(piece(1, "a"));
    talk.event(choice(&serde_json::json!([colors(false)])));
    assert_eq!(talk.step(), None);
}

#[test]
fn a_question_as_high_as_the_view_is_shown_whole() {
    let mut talk = Talk::started();
    talk.size(12);
    talk.event(piece(1, &lines(50)));
    assert!(talk.step().is_some());
    let before = talk.said().split('\n').count();
    talk.asks("q", &["true"; 7].join("\n"));
    let asked = talk.said().split('\n').count() - before;
    assert!((9..=12).contains(&asked), "{asked}");
    let view = talk.view(CLAUDE);
    assert!(talk.last_row_is_shown(view));
    let first = talk.said().split('\n').count() - asked;
    // The empty line above it may be out of sight.
    assert!(talk.top_of(view) <= Top::line(first + 1), "{asked}");
}

#[test]
fn the_view_goes_along_while_the_row_comes_and_goes() {
    for height in [5, 6, 10] {
        let mut talk = Talk::started();
        talk.size(height);
        let view = talk.view(CLAUDE);
        talk.event(piece(1, &lines(50)));
        assert!(talk.last_row_is_shown(view), "{height} comes");
        for _ in 0..5 {
            talk.event(piece(1, &lines(3)));
            assert!(talk.last_row_is_shown(view), "{height} streams");
        }
        talk.later(1);
        assert!(talk.last_row_is_shown(view), "{height} ticks");
        talk.size(height + 3);
        assert!(talk.last_row_is_shown(view), "{height} grows");
        talk.size(height);
        assert!(talk.last_row_is_shown(view), "{height} shrinks");
        talk.event(Event::End(End::Done));
        assert_eq!(talk.step(), None);
        assert!(talk.last_row_is_shown(view), "{height} goes");
        talk.event(piece(2, &lines(5)));
        assert!(talk.last_row_is_shown(view), "{height} is back");
    }
}

#[test]
fn a_low_view_shows_the_cursor_and_goes_along() {
    for height in [1, 2, 3, 4] {
        let mut talk = Talk::started();
        talk.size(height);
        let view = talk.view(CLAUDE);
        talk.event(piece(1, &lines(20)));
        talk.step();
        talk.event(piece(1, &format!("{}end", lines(20))));
        talk.step();
        assert!(talk.cursor_is_shown(view), "{height}");
        talk.keys("esc");
        talk.goes_to(CLAUDE);
        talk.keys("k k k k k k g e");
        talk.event(piece(1, &lines(20)));
        talk.step();
        assert!(talk.cursor_is_shown(view), "{height}");
        let end = talk.said().chars().count();
        let head = talk.editor.view(view).map(|v| v.selection().primary().to());
        assert!(head.is_ok_and(|head| head >= end), "{height}");
    }
}

#[test]
fn a_reader_above_the_end_is_not_moved() {
    for up in [-1, -2, -20] {
        let mut talk = Talk::started();
        talk.size(10);
        let view = talk.view(CLAUDE);
        talk.event(piece(1, &lines(50)));
        talk.event(Event::End(End::Done));
        talk.step();
        talk.rows_by_wheel(view, up);
        let read = talk.top_of(view);
        talk.event(Event::Started(session()));
        assert!(talk.step().is_some());
        assert_eq!(talk.top_of(view), read, "{up}: it came");
        talk.later(1);
        assert_eq!(talk.top_of(view), read, "{up}: it changed");
        talk.event(Event::End(End::Done));
        assert_eq!(talk.step(), None);
        assert_eq!(talk.top_of(view), read, "{up}: it went");
    }
}

#[test]
fn a_selection_is_kept() {
    let mut talk = Talk::started();
    talk.size(10);
    let view = talk.view(CLAUDE);
    talk.event(piece(1, &lines(50)));
    talk.event(Event::End(End::Done));
    talk.step();
    talk.keys("esc");
    talk.goes_to(CLAUDE);
    talk.keys("g e v k k");
    let selection = |talk: &Talk| talk.editor.view(view).map(|v| v.selection().clone());
    let (before, top) = (selection(&talk), talk.top_of(view));
    talk.event(Event::Started(session()));
    assert!(talk.step().is_some());
    talk.event(Event::End(End::Done));
    talk.step();
    assert_eq!(selection(&talk), before);
    assert_eq!(talk.top_of(view), top);
}

#[test]
fn the_row_is_no_text() {
    let mut talk = Talk::started();
    talk.event(Event::Step(Step::Writes));
    talk.event(piece(1, "one\ntwo"));
    assert!(talk.step().is_some());
    assert_eq!(talk.said(), "one\ntwo");
    talk.keys("esc");
    talk.goes_to(CLAUDE);
    talk.keys("%");
    let chosen = talk.editor.focused_view().selection().primary();
    assert_eq!((chosen.from(), chosen.to()), (0, 7));
}

#[test]
fn a_long_name_is_cut_to_the_view() {
    let mut talk = Talk::started();
    let note = "漢字 and many more words about what this call is for";
    talk.after(0, call("a", bash("make", note)));
    talk.after(0, call("b", bash("make", "Another")));
    let view = talk.view(CLAUDE);
    talk.later(3);
    let whole = talk.step().unwrap_or_default();
    assert_eq!(whole, format!("○ {note} 0:03 +1"));
    for columns in [20, 24, 40] {
        talk.editor
            .set_view_size(view, 30, columns)
            .unwrap_or_else(|err| panic!("{err}"));
        let rows = talk.after_text(view);
        let text = &rows[1].text;
        assert!(text.ends_with("… 0:03 +1"), "{text}");
        let wide = text.chars().filter(|c| "漢字".contains(*c)).count();
        assert!(text.chars().count() + wide <= columns, "{text}");
    }
}

#[test]
fn the_clock_runs_with_only_the_conversation_in_view() {
    let mut talk = Talk::started();
    talk.after(0, call("a", bash("make", "Test it")));
    let split = talk.view(CLAUDE);
    talk.keys("esc");
    talk.goes_to(CLAUDE);
    talk.keys("C-w v");
    let other = talk.editor.focused();
    assert_ne!(split, other);
    talk.goes_to(PROMPT);
    talk.keys("C-w q");
    assert_eq!(talk.editor.views().count(), 1);
    assert!(talk.editor.activity_deadline(talk.now).is_some());
    talk.now += Duration::from_secs(60);
    assert!(talk.editor.tick_activities(talk.now));
    assert!(!talk.editor.tick_activities(talk.now));
    let view = talk.editor.focused();
    assert!(talk.step_in(view).is_some_and(|step| step.contains("1:")));
}

#[test]
fn every_view_of_the_conversation_has_the_row() {
    let mut talk = Talk::started();
    talk.keys("esc");
    talk.goes_to(CLAUDE);
    talk.keys("C-w v");
    let window = talk.editor.new_window();
    assert_eq!(talk.editor.show_window(window), Ok(()));
    talk.event(Event::Started(session()));
    let document = talk.document(CLAUDE);
    let views = talk.editor.views();
    let shown: Vec<ViewId> = views
        .filter(|(_, view)| view.document() == document)
        .map(|(id, _)| id)
        .collect();
    assert!(shown.len() > 2, "{shown:?}");
    for &view in &shown {
        assert!(talk.step_in(view).is_some());
    }
    talk.event(Event::End(End::Done));
    for view in shown {
        assert_eq!(talk.step_in(view), None);
    }
}

#[test]
fn a_view_that_shows_another_document_loses_the_row() {
    let mut talk = Talk::started();
    talk.event(Event::Started(session()));
    let view = talk.view(CLAUDE);
    assert!(talk.step_in(view).is_some());
    talk.reads("/w/a.rs");
    let shown = talk.editor.focused();
    assert_eq!(talk.step_in(shown), None);
}

#[test]
fn another_conversation_has_its_own_row() {
    let mut talk = Talk::three();
    talk.event_in(3, Event::End(End::Done));
    talk.event_in(1, Event::Step(Step::Writes));
    let document = talk.editor.focused_document().name();
    assert!(document.ends_with("three"), "{document}");
    let upper = talk.editor.layout().leaves()[0];
    assert_eq!(talk.step_in(upper), None);
    talk.event_in(3, Event::Started(session()));
    let step = talk.step_in(upper).unwrap_or_default();
    assert_eq!(step, "● waiting for the model");
}
