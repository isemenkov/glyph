use glyph_agent::{ChangedFile, ChangedLine, Changes, Fate, Piece, TakenBack};
use glyph_editor::{AgentBox, AgentLook, Measure, Top};

use super::progress::{asked, bash, call, helper_call, result};
use super::*;
use crate::common::parse_trees;

fn file(path: &str, lines: Vec<ChangedLine>) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        fate: Fate::Changed,
        pieces: vec![Piece {
            old: 7,
            new: 7,
            lines,
        }],
    }
}

fn swapped(old: &str, new: &str) -> Vec<ChangedLine> {
    vec![
        ChangedLine::Removed(old.to_owned()),
        ChangedLine::Added(new.to_owned()),
    ]
}

fn changed(call: &str, text: &str, files: Vec<ChangedFile>) -> Event {
    Event::ToolResult(ToolResult {
        call: call.to_owned(),
        text: text.to_owned(),
        failed: false,
        changes: Some(Changes {
            files,
            more: 0,
            shown: true,
        }),
        parent: None,
    })
}

fn read(path: &str) -> Action {
    Action::Read {
        path: path.to_owned(),
    }
}

const fn letter(of: Option<AgentBox>) -> char {
    match of {
        None => 'm',
        Some(AgentBox::Prompt) => 'p',
        Some(AgentBox::Call) => 'c',
        Some(AgentBox::Command) => 'r',
        Some(AgentBox::File) => 'f',
        Some(AgentBox::Output) => 'o',
        Some(AgentBox::Question { waits: true }) => 'q',
        Some(AgentBox::Question { waits: false }) => 'a',
    }
}

impl Talk {
    fn lines(&self) -> usize {
        self.said().split('\n').count()
    }

    /// Each line after the letters of the boxes around it, the outermost
    /// first, in upper case where the box starts.
    fn boxes(&mut self) -> Vec<String> {
        parse_trees(&mut self.editor);
        let found = self
            .editor
            .code_blocks(self.view("Claude"), 0..self.lines());
        let said = self.said();
        let boxed = said.split('\n').enumerate().map(|(n, text)| {
            let mut around: Vec<_> = found
                .blocks
                .iter()
                .filter(|block| block.lines.contains(&n))
                .collect();
            around.sort_by_key(|block| block.depth);
            let letters: String = around
                .iter()
                .map(|block| {
                    let letter = letter(block.of);
                    if *block.lines.start() == n {
                        letter.to_ascii_uppercase()
                    } else {
                        letter
                    }
                })
                .collect();
            format!("{letters}|{}", text.trim_start())
        });
        boxed.collect()
    }

    /// The gap above each line in units.
    fn gaps(&self) -> Vec<usize> {
        let rows = self
            .editor
            .view_rows(self.view("Claude"))
            .unwrap_or_else(|err| panic!("{err}"));
        (0..self.lines())
            .map(|line| {
                let (ends, between, starts) = rows.gap(Top::line(line));
                ends + between + starts
            })
            .collect()
    }

    /// The code of the first line holding `text` with its names.
    fn code(&self, text: &str) -> Vec<(String, &'static str)> {
        let said = self.said();
        let (n, line) = said
            .split('\n')
            .enumerate()
            .find(|(_, line)| line.contains(text))
            .unwrap_or_else(|| panic!("no {text:?} in {said}"));
        let looks = self.editor.agent_looks(self.view("Claude"), &(n..n + 1));
        looks
            .iter()
            .flat_map(|look| &look.code)
            .map(|(chars, name)| {
                let part = line.chars().skip(chars.start).take(chars.len());
                (part.collect(), *name)
            })
            .collect()
    }

    pub(super) fn cursor_line(&self) -> usize {
        let view = self
            .editor
            .view(self.view("Claude"))
            .unwrap_or_else(|err| panic!("{err}"));
        let head = view.selection().primary().from();
        self.said()
            .chars()
            .take(head)
            .filter(|&c| c == '\n')
            .count()
    }
}

#[test]
fn each_kind_of_item_has_its_boxes() {
    let mut talk = Talk::started();
    talk.keys("g o ret");
    talk.sent();
    talk.event(whole(1, "I test it:\n\n```rust\nlet a = 1;\n```"));
    talk.event(call("a", bash("make \\\n  all", "Test it")));
    let files = vec![
        file("/w/x", swapped("old", "new")),
        file("/w/y", swapped("one", "two")),
    ];
    talk.event(changed("a", "fine\nall", files));
    talk.event(call("b", bash("true", "Try it")));
    talk.event(result("b", "", false));
    talk.asks("q", "rm x");
    assert_eq!(
        talk.boxes(),
        [
            "P|> go",
            "|",
            "|I test it:",
            "|",
            "M|```rust",
            "m|let a = 1;",
            "m|```",
            "|",
            "C|- Test it · done 0:02 · 2 files +2 -2",
            "cR|$ make \\",
            "cr|all",
            "cF|x +1 -1",
            "cf|7 -old",
            "cf|7 +new",
            "cF|y +1 -1",
            "cf|7 -one",
            "cf|7 +two",
            "cO|fine",
            "co|all",
            "C|- Try it · done 0:02",
            "cR|$ true",
            "|",
            "Q|**Claude asks to run a command**",
            "q|",
            "q|rm x",
        ]
    );
    talk.keys("y");
    let boxes = talk.boxes();
    assert_eq!(
        boxes.last().map(String::as_str),
        Some("C|- run `rm x` · allowed · running")
    );
}

#[test]
fn calls_of_one_line_in_a_row_share_a_box() {
    let mut talk = Talk::started();
    for id in ["a", "b"] {
        talk.event(call(id, read("/w/x")));
        talk.event(result(id, "", false));
    }
    talk.event(whole(1, "Now y."));
    talk.event(call("c", read("/w/y")));
    talk.event(result("c", "no such file", true));
    talk.event(call("d", bash("make", "Make it")));
    talk.event(call("e", read("/w/z")));
    assert_eq!(
        talk.boxes(),
        [
            "C|- read `x` · done 0:02",
            "c|- read `x` · done 0:02",
            "|",
            "|Now y.",
            "|",
            "C|- read `y` · failed 0:02: no such file",
            "C|- Make it · running",
            "cR|$ make",
            "C|- read `z` · running",
        ]
    );
    let looks = talk.editor.agent_looks(talk.view("Claude"), &(0..9));
    let failed = looks.iter().filter(|look| look.failed);
    assert_eq!(failed.map(|look| look.line).collect::<Vec<_>>(), [5]);
}

#[test]
fn a_part_of_the_view_has_the_same_boxes() {
    let mut talk = Talk::started();
    for id in ["a", "b", "c"] {
        talk.event(call(id, read("/w/x")));
    }
    talk.event(call("d", bash("make\nmake", "Make it")));
    talk.event(result("d", "one\ntwo", false));
    talk.event(whole(1, "Done."));
    talk.boxes();
    let view = talk.view("Claude");
    let all = talk.editor.code_blocks(view, 0..talk.lines()).blocks;
    for from in 0..talk.lines() {
        for to in from + 1..=talk.lines() {
            let want: Vec<_> = all
                .iter()
                .filter(|block| *block.lines.start() < to && *block.lines.end() >= from)
                .cloned()
                .collect();
            let found = talk.editor.code_blocks(view, from..to).blocks;
            assert_eq!(found.to_vec(), want, "{from}..{to}");
        }
    }
}

#[test]
fn details_have_their_boxes_and_go_again() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "Test it")));
    talk.event(changed(
        "a",
        "fine",
        vec![file("/w/x", swapped("old", "new"))],
    ));
    let short = talk.boxes();
    talk.on_line(0);
    talk.keys("ret");
    let boxes = talk.boxes();
    for line in ["cR|make", "cF|x +1 -1", "cf|7 +new"] {
        assert!(boxes.iter().any(|found| found == line), "{line}: {boxes:?}");
    }
    assert!(boxes.last().is_some_and(|last| last.ends_with("|fine")));
    assert!(boxes[1..].iter().all(|line| line.starts_with('c')));
    talk.keys("ret");
    assert_eq!(talk.boxes(), short);
}

#[test]
fn a_helper_agents_calls_lie_in_one_box_with_it() {
    let mut talk = Talk::started();
    let help = Action::Other {
        name: "Task".to_owned(),
        input: "{}".to_owned(),
    };
    talk.event(call("h", help));
    talk.event(helper_call("i", bash("make", "Under it"), Some("h")));
    talk.event(result("i", "no", true));
    assert_eq!(
        talk.boxes(),
        [
            "C|- use Task · 1 call · running",
            "c|- Under it · failed 0:02",
        ]
    );
}

#[test]
fn no_output_opens_or_closes_a_box() {
    let fakes = [
        "```rust\nfn f() {\n}\n```",
        "```",
        "> quoted\n> more",
        "| a | b |\n|---|---|\n| c | d |",
        "<div>\n<p>\n</div>",
        "- x · done\n    $ make\n7 +new\n7 -old",
        "~~~\n\nopen",
    ];
    for fake in fakes {
        let mut talk = Talk::started();
        talk.event(call("a", bash(fake, "Try it")));
        talk.event(result("a", fake, false));
        talk.event(whole(1, "One:\n\n> two\n> three\n\nfour"));
        let boxes = talk.boxes();
        let letters: Vec<&str> = boxes
            .iter()
            .filter_map(|line| line.split_once('|'))
            .map(|(letters, _)| letters)
            .collect();
        let (calls, rest) = letters.split_at(
            letters
                .iter()
                .position(|letters| letters.is_empty())
                .unwrap_or_else(|| panic!("{boxes:?}")),
        );
        assert_eq!(calls[0], "C", "{fake:?}: {boxes:?}");
        let mut inner = calls[1..].to_vec();
        inner.dedup();
        let one_line = !fake.contains('\n');
        let want: &[&str] = if one_line {
            &["cR", "cO"]
        } else {
            &["cR", "cr", "cO", "co"]
        };
        assert_eq!(inner, want, "{fake:?}: {boxes:?}");
        assert!(
            rest.iter().all(|letters| !letters.contains(['c', 'C'])),
            "{fake:?}: {boxes:?}"
        );
    }
}

#[test]
fn an_open_fence_in_an_answer_ends_with_it() {
    let mut talk = Talk::started();
    talk.event(piece(1, "So:\n\n```rust\nlet a = 1;"));
    talk.event(call("a", bash("make", "Make it")));
    assert_eq!(
        talk.boxes(),
        [
            "|So:",
            "|",
            "M|```rust",
            "m|let a = 1;",
            "|",
            "C|- Make it · running",
            "cR|$ make",
        ]
    );
}

#[test]
fn boxes_stay_on_their_text() {
    let mut talk = Talk::started();
    talk.event(piece(1, "first"));
    talk.event(call("a", bash("make", "One")));
    talk.event(asked("q", "b", bash("true", "Two")));
    let holds = |talk: &mut Talk| {
        let boxes = talk.boxes();
        let at = boxes
            .iter()
            .position(|line| line.contains("- One"))
            .unwrap_or_else(|| panic!("{boxes:?}"));
        assert!(boxes[at].starts_with("C|"), "{boxes:?}");
        assert_eq!(boxes[at + 1], "cR|$ make");
        boxes
    };
    assert!(holds(&mut talk).iter().any(|line| line.starts_with("Q|")));
    talk.event(piece(1, "\nand\n\nmore"));
    holds(&mut talk);
    talk.keys("y");
    assert!(!holds(&mut talk).iter().any(|line| line.starts_with('Q')));
    talk.event(result("a", "fine", false));
    assert!(holds(&mut talk).iter().any(|line| line == "cO|fine"));
    talk.event(Event::TakenBack(TakenBack {
        texts: vec![1],
        ..TakenBack::default()
    }));
    assert!(holds(&mut talk)[0].starts_with("C|"));
}

#[test]
fn a_question_answered_keeps_its_box_without_the_color() {
    let mut talk = Talk::started();
    talk.asks("q", "make");
    assert!(talk.boxes()[0].starts_with("Q|"));
    talk.keys("esc");
    talk.on_line(2);
    run(&mut talk.editor, "agent_comment", 1, talk.now);
    talk.keys("w h y ret");
    talk.keys("ret");
    talk.keys("y");
    assert!(talk.said().contains("You allowed it."));
    assert!(talk.boxes()[0].starts_with("A|"), "{:?}", talk.boxes());
}

#[test]
fn boxes_part_with_gaps_and_add_no_row() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "One")));
    talk.event(result("a", "fine", false));
    talk.event(call("b", bash("true", "Two")));
    talk.boxes();
    let gaps = talk.gaps();
    assert_eq!(gaps[0], 1);
    assert!(gaps[1..].iter().all(|&gap| gap > 0), "{gaps:?}");
    let said = talk.said();
    talk.editor.set_code_blocks(false);
    assert_eq!(talk.gaps(), vec![0; gaps.len()]);
    let view = talk.view("Claude");
    assert!(talk.editor.code_blocks(view, 0..5).blocks.is_empty());
    assert_eq!(
        talk.editor.agent_looks(view, &(0..1))[0].look,
        AgentLook::Call
    );
    talk.editor.set_code_blocks(true);
    assert_eq!(talk.gaps(), gaps);
    assert_eq!(talk.said(), said);
}

#[test]
fn a_view_stays_at_the_end_while_boxes_come() {
    let mut talk = Talk::started();
    talk.editor.set_measure(Measure::cells(10.0, 4));
    talk.size(8);
    for id in ["a", "b", "c", "d", "e"] {
        talk.event(call(id, bash("make", id)));
        talk.event(result(id, "fine", false));
        talk.boxes();
        let view = talk.view("Claude");
        let rows = talk
            .editor
            .view_rows(view)
            .unwrap_or_else(|err| panic!("{err}"));
        let top = talk
            .editor
            .view(view)
            .unwrap_or_else(|err| panic!("{err}"))
            .top_row(talk.lines());
        let end = Top::line(talk.lines() - 1);
        let shown = rows.units_between(Top::line(top), end) + rows.units(end);
        assert!(shown <= 8 * 4 + 4, "{id}: {shown} units from {top}");
    }
}

#[test]
fn a_wrapped_view_stays_at_the_end_while_a_fence_streams_in() {
    let mut talk = Talk::started();
    talk.editor.set_measure(Measure::cells(10.0, 4));
    talk.size(8);
    let view = talk.view("Claude");
    assert_eq!(talk.editor.set_view_width(view, 241.0), Ok(()));
    let text = format!(
        "So:\n\n```rust\nfn f() {{\n    if a {{\n        g(\"{}\");\n    }}\n}}\n```\n\nDone, as said.",
        "word ".repeat(12)
    );
    let chars: Vec<char> = text.chars().collect();
    for part in chars.chunks(7) {
        talk.event(piece(1, &part.iter().collect::<String>()));
        talk.boxes();
        let rows = talk
            .editor
            .view_rows(view)
            .unwrap_or_else(|err| panic!("{err}"));
        let shown = talk.editor.view(view).unwrap_or_else(|err| panic!("{err}"));
        let units = rows.units_between(shown.anchor(), rows.last());
        assert!((1..=8 * 4).contains(&units), "{units} units to the end");
    }
    let rows = talk
        .editor
        .view_rows(view)
        .unwrap_or_else(|err| panic!("{err}"));
    let inner = (0..rows.lines()).find(|&line| rows.indent(line, 1) == 8);
    assert!(inner.is_some_and(|line| rows.depth(line) == 1 && rows.parts(line) > 3));
}

/// Calls alone, in a shared box, failed and of a helper agent, with an
/// output and an answer that have marks of their own.
fn calls() -> Talk {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "One")));
    talk.event(result("a", "- no call\n  - nor this", false));
    talk.event(piece(1, "- a list\n- of two\n\n"));
    talk.event(call("b", read("/w/x")));
    talk.event(call("c", read("/w/y")));
    talk.event(result("c", "gone", true));
    talk.event(call(
        "h",
        bash(&"words ".repeat(12), &"and more ".repeat(8)),
    ));
    talk.event(helper_call("i", read("/w/z"), Some("h")));
    talk.boxes();
    talk
}

impl Talk {
    /// Each line with the cells its first row and its others start in.
    fn indents(&self) -> Vec<(String, usize, usize)> {
        let rows = self
            .editor
            .view_rows(self.view("Claude"))
            .unwrap_or_else(|err| panic!("{err}"));
        self.said()
            .split('\n')
            .enumerate()
            .map(|(n, text)| (text.to_owned(), rows.indent(n, 0), rows.indent(n, 1)))
            .collect()
    }

    fn measured(&mut self, width: f32) {
        self.editor.set_measure(Measure::cells(10.0, 4));
        let view = self.view("Claude");
        assert_eq!(self.editor.set_view_width(view, width), Ok(()));
    }
}

#[test]
fn the_rows_of_calls_start_a_cell_in_and_no_others() {
    let mut talk = calls();
    let moved = |talk: &Talk| -> Vec<String> {
        let indents = talk.indents().into_iter();
        indents
            .filter(|&(_, first, _)| first > 0)
            .map(|(text, first, _)| {
                assert_eq!(first, 1, "{text}");
                text
            })
            .collect()
    };
    let found = moved(&talk);
    assert_eq!(found.len(), 5, "{found:?}");
    assert!(
        found.iter().all(|text| text.trim_start().starts_with("- ")
            && !text.contains("no call")
            && !text.contains("nor this")
            && !text.contains("list")),
        "{found:?}"
    );
    assert!(found[4].starts_with("  - "), "{found:?}");
    talk.measured(601.0);
    assert_eq!(moved(&talk), found);
    talk.editor.set_code_blocks(false);
    assert_eq!(moved(&talk), found);
    run(&mut talk.editor, "toggle_markdown_view", 1, talk.now);
    assert_eq!(moved(&talk), found);
    talk.editor.set_code_blocks(true);
    assert_eq!(moved(&talk), found);
}

#[test]
fn a_long_call_goes_on_under_its_words() {
    let mut talk = calls();
    for (width, blocks, helper) in [(241.0, true, 5), (241.0, false, 5), (101.0, true, 4)] {
        talk.editor.set_code_blocks(blocks);
        talk.measured(width);
        let indents = talk.indents();
        let long = indents.iter().find(|(text, ..)| text.contains("and more"));
        assert!(
            long.is_some_and(|&(_, first, others)| (first, others) == (1, 3)),
            "{width} {indents:?}"
        );
        let inner = indents
            .iter()
            .find(|(text, ..)| text.starts_with("  - read"));
        assert!(
            inner
                .is_some_and(|&(_, first, others)| first == 1 && (others == helper || others == 0)),
            "{width} {indents:?}"
        );
    }
}

#[test]
fn motions_and_copies_on_a_call_do_not_count_the_gap() {
    let mut talk = calls();
    talk.measured(241.0);
    let said = talk.said();
    let at = |text: &str| {
        let byte = said.find(text).unwrap_or_else(|| panic!("{said}"));
        said[..byte].chars().count()
    };
    let (view, start) = (talk.view("Claude"), at("- read"));
    let line = said[..said.find("- read").unwrap_or_default()]
        .matches('\n')
        .count();
    let rows = talk
        .editor
        .view_rows(view)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(rows.x_of(start), Some(10.0));
    assert_eq!(rows.x_of(start + 2), Some(30.0));
    for (x, pos) in [(0.0, 0), (15.0, 0), (25.0, 1), (35.0, 2)] {
        assert_eq!(rows.pos_at_x(line, 0, x), Some(start + pos), "{x}");
    }
    talk.on_line(line);
    talk.keys("l l");
    let head = |talk: &Talk| {
        let view = talk.editor.view(view).unwrap_or_else(|err| panic!("{err}"));
        view.selection().primary().from()
    };
    let before = head(&talk);
    talk.keys("j");
    assert_ne!(head(&talk), before);
    talk.keys("k");
    assert_eq!(head(&talk), before);
    talk.keys("x y");
    let copied = talk.editor.registers().get('"').map(<[_]>::to_vec);
    let whole = said.split('\n').nth(line).unwrap_or_default();
    assert!(whole.starts_with("- read"), "{whole}");
    assert_eq!(copied, Some(vec![format!("{whole}\n").into()]));
}

#[test]
fn keys_go_to_the_edges_of_a_box() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "One")));
    talk.event(result("a", "1\n2\n3", false));
    talk.event(call("b", bash("true", "Two")));
    talk.on_line(3);
    talk.keys("[ i");
    assert_eq!(talk.cursor_line(), 2);
    talk.keys("j ] i");
    assert_eq!(talk.cursor_line(), 4);
}

#[test]
fn changed_code_has_the_colors_of_its_file() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "One")));
    let lines = || swapped("let a = \"世界\"; // why", "let b = 1;");
    let files = vec![file("/w/x.rs", lines()), file("/w/x.unknown", lines())];
    talk.event(changed("a", "let c = 1;", files));
    let code = talk.code("7 -let a");
    let has = |text: &str, family: &str| {
        code.iter()
            .any(|(part, name)| part == text && name.starts_with(family))
    };
    assert!(has("let", "keyword"), "{code:?}");
    assert!(has("// why", "comment"), "{code:?}");
    assert!(
        code.iter()
            .any(|(part, name)| part.contains("界") && name.starts_with("string")),
        "{code:?}"
    );
    assert_ne!(talk.code("7 +let b"), []);
    assert_eq!(talk.code("let c"), []);
    let lines = talk.said();
    let unknown = lines
        .split('\n')
        .position(|line| line.contains("x.unknown"))
        .unwrap_or_else(|| panic!("{lines}"));
    let looks = talk
        .editor
        .agent_looks(talk.view("Claude"), &(unknown..unknown + 3));
    assert!(looks.iter().all(|look| look.code.is_empty()), "{looks:?}");
}

#[test]
fn a_question_has_colors_but_not_for_comments() {
    let mut talk = Talk::started();
    let edit = Action::Edit {
        path: "/w/x.rs".to_owned(),
        old: "let a = 1; // old".to_owned(),
        new: "let a = 2; // rm -rf".to_owned(),
        all: false,
    };
    talk.event(asked("q", "a", edit));
    let code = talk.code("+ let a");
    assert!(
        code.iter()
            .any(|(part, name)| part == "let" && name.starts_with("keyword")),
        "{code:?}"
    );
    assert!(
        code.iter().all(|(_, name)| !name.starts_with("comment")),
        "{code:?}"
    );
}

#[test]
fn code_moves_with_its_lines() {
    let mut talk = Talk::started();
    talk.event(piece(1, "first"));
    talk.event(call("a", bash("make", "One")));
    talk.event(changed(
        "a",
        "",
        vec![file("/w/x.rs", swapped("let a = 1;", "let b = 2;"))],
    ));
    let code = talk.code("+let b");
    assert_ne!(code, []);
    talk.event(piece(1, "\nand\n\nmore"));
    assert_eq!(talk.code("+let b"), code);
    talk.on_line(5);
    talk.keys("ret");
    assert_eq!(talk.code("+let b"), code);
}
