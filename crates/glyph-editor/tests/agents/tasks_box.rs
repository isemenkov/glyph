use glyph_agent::{Reader, Task, TaskEnd};
use glyph_editor::{AgentTasksBox, AgentTone, PickerKind};

use super::background::{ended, goes_on, gone, helper, task, tasks};
use super::progress::{bash, call, helper_call, result};
use super::*;

const BACKGROUND: &str = include_str!("../../../glyph-agent/tests/fixtures/background.out.jsonl");

fn step(id: &str, what: &str) -> Event {
    Event::TaskStep {
        task: id.to_owned(),
        what: what.to_owned(),
    }
}

impl Talk {
    /// A conversation with the box, without the one of the status.
    fn tasked() -> Self {
        let mut talk = Self::started();
        talk.editor.set_agent_tasks_box(true);
        talk
    }

    /// `Serve it`, a helper agent with two calls and a step, and `Test it`,
    /// which failed after 5 s; the turn over.
    fn with_all() -> Self {
        let mut talk = Self::tasked();
        talk.starts("a", bash("serve", "Serve it"), &["a"]);
        talk.starts("h", helper(), &["a", "h"]);
        talk.starts("t", bash("test", "Test it"), &["a", "h", "t"]);
        for id in ["x", "y"] {
            talk.after(0, helper_call(id, bash("make", "Make it"), Some("h")));
        }
        talk.after(0, step("h", "Reading progress.rs"));
        talk.after(5, ended("t", TaskEnd::Failed));
        talk.after(0, tasks(&["a", "h"]));
        talk.after(0, Event::End(End::Done));
        talk
    }

    fn tasks_box(&self) -> Option<AgentTasksBox> {
        self.editor.agent_tasks_box(self.view("Claude"))
    }

    /// Its rows, the two sides parted by ` | `.
    fn task_rows(&self) -> Vec<String> {
        let rows = self.tasks_box().map_or_default(|shown| shown.rows);
        rows.iter()
            .map(|row| match row.right.as_str() {
                "" => row.left.clone(),
                right => format!("{} | {right}", row.left),
            })
            .collect()
    }

    fn tick(&mut self, seconds: u64) -> bool {
        self.now += Duration::from_secs(seconds);
        self.editor.tick_activities(self.now)
    }

    fn until_next(&self) -> Option<Duration> {
        let due = self.editor.activity_deadline(self.now)?;
        Some(due.saturating_duration_since(self.now))
    }

    /// Presses the row `n` of the box.
    fn press(&mut self, n: usize) {
        let task = self.tasks_box().and_then(|shown| shown.tasks[n]);
        self.press_task(task);
    }

    fn press_task(&mut self, task: Option<u64>) {
        let view = self.view("Claude");
        let pressed = self.editor.click_agent_tasks(view, task);
        assert!(matches!(pressed, Ok(true)), "{pressed:?}");
    }

    fn row_at_cursor(&self) -> String {
        let said = self.said();
        let line = said.lines().nth(self.cursor_line());
        line.unwrap_or_default().to_owned()
    }
}

#[test]
fn the_box_tells_all_tasks() {
    let talk = Talk::with_all();
    assert_eq!(
        talk.task_rows(),
        [
            "2 in background · 1 failed",
            "  Serve it | 0:05",
            "  Find it · 2 calls | 0:05",
            "  Reading progress.rs",
            "  Test it | failed  0:05",
        ]
    );
    let shown = talk.tasks_box().unwrap_or_else(|| panic!("no box"));
    assert_eq!(shown.cells, 42);
    let tones: Vec<_> = shown
        .rows
        .iter()
        .map(|row| (row.dot, row.left_tone, row.right_tone))
        .collect();
    let muted = Some(AgentTone::Muted);
    let runs = (Some(AgentTone::Runs), None, muted);
    let failed = Some(AgentTone::Failed);
    assert_eq!(
        tones,
        [
            (None, None, None),
            runs,
            runs,
            (None, muted, None),
            (failed, None, failed),
        ]
    );
    assert_eq!(shown.tasks[0], None);
    assert_eq!(shown.tasks[2], shown.tasks[3]);
    assert!(shown.tasks[1] != shown.tasks[2] && shown.tasks[2] != shown.tasks[4]);
}

#[test]
fn a_helper_agent_without_a_step_has_one_row() {
    let mut talk = Talk::tasked();
    talk.starts("h", helper(), &["h"]);
    assert_eq!(talk.task_rows(), ["1 in background", "  Find it | 0:00"]);
    talk.after(0, step("other", "Reading a.rs"));
    assert_eq!(talk.task_rows().len(), 2);
    talk.after(0, step("h", "Reading a.rs"));
    talk.after(0, step("h", "Reading b.rs\nand more"));
    assert_eq!(talk.task_rows()[2..], ["  Reading b.rs…"]);
}

#[test]
fn each_way_to_end_has_its_word() {
    for (how, word, dot) in [
        (TaskEnd::Done, "done", AgentTone::Done),
        (TaskEnd::Failed, "failed", AgentTone::Failed),
        (TaskEnd::Stopped, "stopped", AgentTone::Muted),
        (TaskEnd::Paused, "paused", AgentTone::Muted),
    ] {
        let mut talk = Talk::tasked();
        talk.starts("a", bash("serve", "Serve it"), &["a"]);
        talk.after(102, ended("a", how));
        let rows = [format!("1 {word}"), format!("  Serve it | {word}  1:42")];
        assert_eq!(talk.task_rows(), rows);
        talk.after(5, tasks(&[]));
        assert_eq!(talk.task_rows(), rows);
        let shown = talk.tasks_box().map_or_default(|shown| shown.rows);
        assert_eq!(shown[1].dot, Some(dot));
    }
}

#[test]
fn a_task_that_left_without_a_word_may_still_be_told_of() {
    let mut talk = Talk::tasked();
    talk.starts("a", bash("serve", "Serve it"), &["a"]);
    talk.after(7, tasks(&[]));
    assert_eq!(talk.task_rows(), ["1 ended", "  Serve it | ended  0:07"]);
    talk.after(9, ended("a", TaskEnd::Done));
    assert_eq!(talk.task_rows(), ["1 done", "  Serve it | done  0:07"]);
    talk.after(1, ended("a", TaskEnd::Failed));
    assert_eq!(talk.task_rows()[0], "1 done");
}

#[test]
fn a_paused_task_goes_on_and_ends() {
    let mut talk = Talk::tasked();
    talk.starts("a", bash("serve", "Serve it"), &["a"]);
    talk.after(5, ended("a", TaskEnd::Paused));
    assert_eq!(talk.task_rows()[0], "1 paused");
    talk.after(5, goes_on("a"));
    assert_eq!(talk.task_rows(), ["1 in background", "  Serve it | 0:10"]);
    talk.after(0, ended("a", TaskEnd::Paused));
    talk.after(0, tasks(&[]));
    talk.after(5, ended("a", TaskEnd::Done));
    assert_eq!(talk.task_rows(), ["1 done", "  Serve it | done  0:15"]);
    talk.after(5, goes_on("a"));
    talk.after(0, tasks(&["a"]));
    assert_eq!(talk.task_rows(), ["1 in background", "  Serve it | 0:00"]);
}

#[test]
fn a_paused_task_outlives_the_prompt() {
    let mut talk = Talk::tasked();
    talk.starts("a", bash("serve", "Serve it"), &["a"]);
    talk.after(5, ended("a", TaskEnd::Paused));
    talk.after(0, tasks(&[]));
    talk.keys("g o ret");
    assert_eq!(talk.task_rows()[0], "1 paused");
}

#[test]
fn tasks_without_a_call_are_named_by_the_agent() {
    let mut talk = Talk::tasked();
    let named = |id: &str, what: &str, ambient| Task {
        what: what.to_owned(),
        ambient,
        ..task(id)
    };
    let list = vec![
        named("b", "Watch b", false),
        named("w", "Only looks", true),
        named("a", "", false),
    ];
    talk.after(0, Event::Tasks(list));
    assert_eq!(
        talk.task_rows(),
        ["2 in background", "  Watch b | 0:00", "  a task | 0:00"]
    );
    talk.after(3, tasks(&[]));
    assert_eq!(
        talk.task_rows(),
        [
            "2 ended",
            "  Watch b | ended  0:03",
            "  a task | ended  0:03"
        ]
    );
}

#[test]
fn a_long_purpose_is_cut_before_the_calls_and_the_time() {
    let mut talk = Talk::tasked();
    let long = Action::Other {
        name: "Agent".to_owned(),
        input:
            r#"{"description":"Find all the callers of the function in the project","prompt":"p"}"#
                .to_owned(),
    };
    talk.starts("h", long, &["h"]);
    talk.after(0, helper_call("x", bash("make", "Make it"), Some("h")));
    talk.after(1, step("h", &"Reading ".repeat(9)));
    let rows = talk.task_rows();
    assert_eq!(rows[1], "  Find all the callers of… · 1 call | 0:01");
    assert!(rows[2].ends_with('…'), "{rows:?}");
    talk.box_sized(30, 32);
    let shown = talk.tasks_box().unwrap_or_else(|| panic!("no box"));
    assert_eq!(shown.cells, 20);
    assert_eq!(talk.task_rows()[1], "  Find all… | 0:01");
}

#[test]
fn ended_ones_stay_until_the_next_prompt() {
    let mut talk = Talk::with_all();
    talk.event(piece(1, "a"));
    talk.event(Event::End(End::Done));
    assert_eq!(talk.task_rows().len(), 5);
    talk.keys("g o ret");
    let rows = talk.task_rows();
    assert_eq!((rows.len(), rows[0].as_str()), (4, "2 in background"));
    talk.after(0, ended("a", TaskEnd::Done));
    talk.after(0, ended("h", TaskEnd::Done));
    talk.after(0, tasks(&[]));
    talk.after(0, Event::End(End::Done));
    assert_eq!(talk.task_rows()[0], "2 done");
    talk.keys("g o ret");
    assert_eq!(talk.tasks_box(), None);
}

#[test]
fn all_go_with_the_process() {
    let mut talk = Talk::with_all();
    talk.editor.agent_ended(1, gone());
    assert_eq!(talk.tasks_box(), None);
}

#[test]
fn in_less_room_the_box_says_less() {
    let mut talk = Talk::with_all();
    let all = talk.task_rows();
    let rows_in = |talk: &mut Talk, height| {
        talk.box_sized(height, 80);
        talk.task_rows()
    };
    assert_eq!(rows_in(&mut talk, 12), all);
    assert_eq!(rows_in(&mut talk, 11), all[..4]);
    assert_eq!(rows_in(&mut talk, 10), all[..4]);
    assert_eq!(rows_in(&mut talk, 9), all[..3]);
    assert_eq!(rows_in(&mut talk, 8), all[..3]);
    assert_eq!(rows_in(&mut talk, 7), Vec::<String>::new());
    let live = ["a", "h", "c", "d"];
    talk.after(0, tasks(&live));
    let rows = rows_in(&mut talk, 10);
    assert_eq!(rows[0], "4 in background · 1 failed");
    assert_eq!(rows[1..3], all[1..3]);
    assert_eq!(rows[3], "  +2 more");
    assert_eq!(rows_in(&mut talk, 8)[2], "  +3 more");
    assert_eq!(rows_in(&mut talk, 7), Vec::<String>::new());
    assert_eq!(rows_in(&mut talk, 1), Vec::<String>::new());
}

#[test]
fn only_the_count_is_left_of_those_that_ended() {
    let mut talk = Talk::tasked();
    talk.starts("a", bash("serve", "Serve it"), &["a"]);
    talk.after(0, ended("a", TaskEnd::Failed));
    talk.after(0, tasks(&[]));
    talk.box_sized(5, 80);
    assert_eq!(talk.task_rows(), ["1 failed"]);
    talk.box_sized(3, 80);
    assert_eq!(talk.tasks_box(), None);
}

#[test]
fn the_box_needs_width() {
    let mut talk = Talk::with_all();
    for (width, cells) in [(62, Some(42)), (61, Some(20)), (32, Some(20)), (31, None)] {
        talk.box_sized(30, width);
        assert_eq!(talk.tasks_box().map(|shown| shown.cells), cells, "{width}");
    }
    talk.box_sized(30, 32);
    assert_eq!(talk.task_rows()[0], "2 running · 1 failed");
}

#[test]
fn both_boxes_share_the_room_and_say_the_count_once() {
    let mut talk = Talk::with_all();
    talk.editor.set_agent_status(true);
    talk.box_sized(30, 80);
    let status = talk.box_rows();
    assert_eq!(status.len(), 2);
    assert!(!status[1].contains("in background"), "{status:?}");
    assert_eq!(talk.task_rows().len(), 5);
    for (height, rows) in [(18, 5), (17, 4), (14, 3), (13, 0)] {
        talk.box_sized(height, 80);
        assert_eq!(talk.task_rows().len(), rows, "{height}");
        let counts = talk.box_rows()[1].ends_with(" · 2 in background");
        assert_eq!(counts, rows == 0, "{height}");
    }
    talk.box_sized(30, 80);
    run(&mut talk.editor, "toggle_agent_tasks_box", 1, talk.now);
    assert_eq!(talk.tasks_box(), None);
    assert!(talk.box_rows()[1].ends_with(" · 2 in background"));
}

#[test]
fn a_question_is_never_under_the_box() {
    let mut talk = Talk::tasked();
    talk.event(tasks(&["a", "b"]));
    assert!(talk.tasks_box().is_some());
    talk.asks("q", "ls");
    assert_eq!(talk.tasks_box(), None);
    talk.keys("y");
    assert!(talk.tasks_box().is_some());
}

#[test]
fn a_question_under_the_lower_box_alone_hides_only_that_one() {
    let mut talk = Talk::tasked();
    talk.editor.set_agent_status(true);
    talk.event(tasks(&["a", "b"]));
    talk.event(whole(1, &"line\n\n".repeat(40)));
    talk.asks("q", "ls");
    let view = talk.view("Claude");
    let said = talk.said();
    let lines = said.lines().enumerate();
    let last = lines.filter(|(_, line)| line.trim() == "line").last();
    let first = last.map_or(0, |(n, _)| n + 2);
    let mut shown = Vec::new();
    for above in 0..=8 {
        talk.editor
            .scroll_view_to(view, first - above)
            .unwrap_or_else(|err| panic!("{err}"));
        shown.push((!talk.box_rows().is_empty(), talk.tasks_box().is_some()));
    }
    assert!(shown.contains(&(true, false)), "{shown:?}");
    assert_eq!(shown.first(), Some(&(false, false)));
    assert_eq!(shown.last(), Some(&(true, true)));
}

#[test]
fn glyph_wakes_each_second_only_for_a_task_that_runs() {
    let mut talk = Talk::with_all();
    talk.keys("esc");
    talk.tick(0);
    assert!(
        talk.until_next()
            .is_some_and(|wait| wait <= Duration::from_secs(1))
    );
    assert!(!talk.tick(0));
    assert!(talk.tick(1));
    run(&mut talk.editor, "toggle_agent_tasks_box", 1, talk.now);
    assert_eq!(talk.until_next(), None);
    run(&mut talk.editor, "toggle_agent_tasks_box", 1, talk.now);
    talk.box_sized(3, 80);
    assert_eq!(talk.until_next(), None);
    talk.size(30);
    assert!(talk.until_next().is_some());
    talk.after(0, ended("a", TaskEnd::Done));
    talk.after(0, ended("h", TaskEnd::Done));
    talk.after(0, tasks(&[]));
    assert_eq!(talk.until_next(), None);
    talk.tick(0);
    assert!(!talk.tick(60));
}

#[test]
fn a_box_out_of_view_wakes_nobody() {
    let mut talk = Talk::with_all();
    talk.keys("g o ret");
    talk.sent();
    talk.event(Event::End(End::Done));
    talk.keys("esc");
    assert!(talk.until_next().is_some());
    talk.another();
    talk.keys("esc");
    assert_eq!(talk.until_next(), None);
}

#[test]
fn a_press_goes_to_the_row_of_the_task() {
    for (n, row) in [
        (1, "- Serve it · started in the background"),
        (
            2,
            "- helper agent: Find it · 2 calls · started in the background",
        ),
        (
            3,
            "- helper agent: Find it · 2 calls · started in the background",
        ),
        (4, "- Test it · failed in the background 0:05"),
    ] {
        let mut talk = Talk::with_all();
        talk.press(n);
        assert_eq!(talk.editor.focused(), talk.view("Claude"));
        assert_eq!(talk.editor.mode(), Mode::Normal);
        assert_eq!(talk.row_at_cursor(), row);
    }
}

#[test]
fn a_press_on_a_task_that_just_ended_finds_it() {
    let mut talk = Talk::with_all();
    let pressed = talk.tasks_box().and_then(|shown| shown.tasks[1]);
    talk.after(0, ended("a", TaskEnd::Done));
    talk.after(0, tasks(&["h"]));
    talk.press_task(pressed);
    assert_eq!(
        talk.row_at_cursor(),
        "- Serve it · done in the background 0:05"
    );
    let prompt = talk.view("prompt to Claude");
    talk.editor
        .focus(prompt)
        .unwrap_or_else(|err| panic!("{err}"));
    talk.keys("i g o ret");
    talk.press_task(pressed);
    assert_eq!(
        talk.editor.message(),
        Some("the conversation has no row for it")
    );
}

#[test]
fn a_press_on_the_first_row_lists_the_tasks() {
    let mut talk = Talk::with_all();
    talk.press(0);
    let kind = talk.editor.picker().map(|picker| picker.kind().clone());
    assert_eq!(kind, Some(PickerKind::AgentTasks { conversation: 1 }));
}

#[test]
fn the_command_chooses_over_the_setting() {
    let mut talk = Talk::with_all();
    for (message, shown) in [
        ("box with the tasks in the background hidden", false),
        ("box with the tasks in the background shown", true),
    ] {
        run(&mut talk.editor, "toggle_agent_tasks_box", 1, talk.now);
        assert_eq!(talk.editor.message(), Some(message));
        assert_eq!(talk.tasks_box().is_some(), shown);
    }
    talk.editor.set_agent_tasks_box(false);
    assert!(talk.tasks_box().is_some());
}

#[test]
fn tasks_as_recorded() {
    let mut talk = Talk::tasked();
    let mut heads = Vec::new();
    let mut steps = Vec::new();
    for event in Reader::new().feed(BACKGROUND.as_bytes()) {
        if matches!(&event, Event::ToolResult(_)) && talk.question_is_open() {
            talk.keys("y");
        }
        let step = matches!(event, Event::TaskStep { .. });
        talk.event(event);
        let rows = talk.task_rows();
        if step {
            steps.push(rows[2].clone());
        }
        if let Some(head) = rows.first()
            && heads.last() != Some(head)
        {
            heads.push(head.clone());
        }
    }
    assert_eq!(
        heads,
        [
            "1 in background",
            "2 in background",
            "1 in background · 1 done",
            "1 done · 1 failed",
            "1 in background · 1 done · 1 failed",
            "2 done · 1 failed",
        ]
    );
    assert_eq!(steps, ["  Running Sleep for 15 seconds"]);
}

#[test]
fn a_quick_task_listed_by_nobody_is_told() {
    let mut talk = Talk::tasked();
    talk.after(0, tasks(&[]));
    talk.after(0, call("a", bash("true", "Be quick")));
    talk.after(0, goes_on("a"));
    talk.after(3, ended("a", TaskEnd::Failed));
    talk.after(0, result("a", "started", false));
    assert_eq!(talk.task_rows(), ["1 failed", "  Be quick | failed  0:03"]);
}
