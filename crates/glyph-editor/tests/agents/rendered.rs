use glyph_agent::{Action, Event, Plan, ToolCall, ToolResult};
use glyph_core::Selection;
use glyph_editor::Measure;

use super::{Talk, piece, plans, question, run, whole};
use crate::common::{drawn, parse_trees};

const COMMAND: &str = "echo **a** `b` [c](d) <!-- e --> \\* | f";

impl Talk {
    /// A conversation with a prompt sent, its text measured.
    fn reading() -> Self {
        let mut talk = Self::started();
        talk.editor.set_measure(Measure::cells(10.0, 4));
        talk.keys("g o ret");
        talk.sent();
        talk
    }

    fn drawn(&mut self, name: &str) -> String {
        parse_trees(&mut self.editor);
        drawn(&self.editor, self.view(name)).join("\n")
    }

    /// The conversation as drawn.
    fn read(&mut self) -> String {
        self.drawn("Claude")
    }

    fn toggle(&mut self) -> String {
        run(&mut self.editor, "toggle_markdown_view", 1, self.now);
        self.editor.message().unwrap_or_default().to_owned()
    }
}

#[test]
fn an_answer_shows_rendered_from_the_start() {
    let mut talk = Talk::reading();
    talk.event(whole(
        1,
        "## Why\n\nThe **limit**, see [the docs](https://a.b).\n\n- [x] read\n- retry",
    ));
    let read = talk.read();
    assert!(
        read.ends_with("Why\n\nThe limit, see the docs.\n\n✓ read\n• retry"),
        "{read}"
    );
    assert!(talk.said().contains("**limit**"));
}

#[test]
fn an_answer_in_pieces_ends_up_as_one_that_came_whole() {
    let text = "The **limit** is *here*:\n\n```rust\nlet **a** = 1;\n```\n\n| a | b |\n|---|---|\n| `c` | [d](e) |\n\n> done";
    let mut one = Talk::reading();
    one.event(whole(1, text));
    let want = one.read();
    let chars: Vec<char> = text.chars().collect();
    for size in [1, 3, 7] {
        let mut talk = Talk::reading();
        for part in chars.chunks(size) {
            talk.event(piece(1, &part.iter().collect::<String>()));
            talk.read();
        }
        assert_eq!(talk.read(), want, "pieces of {size}");
    }
}

#[test]
fn a_question_shows_its_command_char_by_char() {
    for before in [
        "Look:",
        "```sh\nls",
        "**Look",
        "| a | b |\n|---|---|\n| c | d |",
    ] {
        let mut talk = Talk::reading();
        talk.event(whole(1, before));
        talk.event(question("q", COMMAND));
        let read = talk.read();
        assert!(read.contains(COMMAND), "after {before:?}: {read}");
        let said = talk.said();
        let asked = said.find("echo").unwrap_or_else(|| panic!("no command"));
        let start = said[..asked].rfind("\n\n").unwrap_or_default();
        assert!(read.contains(&said[start..]), "after {before:?}: {read}");
    }
}

#[test]
fn a_call_and_its_output_show_char_by_char() {
    let mut talk = Talk::reading();
    talk.event(whole(1, "```sh\nls"));
    talk.event(Event::ToolCall(ToolCall {
        id: "a".to_owned(),
        action: Action::Command {
            command: COMMAND.to_owned(),
            note: None,
            background: false,
            unsandboxed: false,
            more: Vec::new(),
        },
        parent: None,
    }));
    talk.event(Event::ToolResult(ToolResult {
        call: "a".to_owned(),
        text: "- **out** [a](b)\n# c".to_owned(),
        failed: true,
        changes: None,
        parent: None,
    }));
    talk.event(whole(2, "**d**"));
    let read = talk.read();
    let said = talk.said();
    let at = said.find("\n\n**d**").unwrap_or_else(|| panic!("{said}"));
    let call = said[..at].rfind("ls\n").unwrap_or_default() + 3;
    assert!(said[call..at].contains(COMMAND), "{said}");
    assert!(said[call..at].contains("**out** [a](b)"), "{said}");
    let shown = said[call..at].replacen("- run", "● run", 1);
    assert!(read.contains(&shown), "{read}");
}

#[test]
fn a_plan_shows_its_link_targets_and_what_comes_with_it_as_written() {
    let mut talk = Talk::reading();
    talk.event(Event::Plan(Plan {
        id: "p".to_owned(),
        call: "call-p".to_owned(),
        text:
            "# Do **it**\n\nRead [the docs](https://a.b \"T\") and [x][one], [one].\n\n[one]: https://c.d"
                .to_owned(),
        more: vec![("allowed".to_owned(), COMMAND.to_owned())],
    }));
    talk.keys("ret");
    let name = "plan by Claude";
    let read = talk.drawn(name);
    assert!(
        read.starts_with(
            "Do it\n\nRead the docs (https://a.b \"T\") and x [one], [one].\n\n[one]: https://c.d\n\n\
             It comes with allowed:"
        ),
        "{read}"
    );
    assert!(read.contains(COMMAND), "{read}");
    assert_eq!(talk.toggle(), "Markdown as written");
    let read = talk.drawn(name);
    assert_eq!(read, talk.text_of(name));
}

#[test]
fn the_prompt_switches_the_conversation_above() {
    let mut talk = Talk::reading();
    talk.event(whole(1, "**a**"));
    assert!(talk.read().ends_with("\na"));
    let prompt = talk.editor.focused();
    assert_eq!(talk.toggle(), "Markdown as written");
    assert_eq!(talk.read(), talk.said());
    assert!(!talk.editor.markdown_rendered(prompt));
    assert_eq!(talk.toggle(), "Markdown rendered");
    assert!(talk.read().ends_with("\na"));
}

#[test]
fn the_prompt_switches_the_plan_in_the_conversations_place() {
    let mut talk = Talk::planned();
    talk.event(plans::plan("p", "**a**\n"));
    talk.keys("ret");
    let name = "plan by Claude";
    assert!(talk.drawn(name).starts_with('a'));
    let prompt = talk.view("prompt to Claude");
    assert_eq!(talk.editor.focus(prompt), Ok(()));
    assert_eq!(talk.toggle(), "Markdown as written");
    assert!(talk.drawn(name).starts_with("**a**"));
}

#[test]
fn the_prompt_and_the_usage_page_are_as_written() {
    let mut talk = Talk::reading();
    talk.editor
        .insert_text("**a**", talk.now)
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(talk.drawn("prompt to Claude"), "**a**");
    run(&mut talk.editor, "agent_usage", 1, talk.now);
    parse_trees(&mut talk.editor);
    let view = talk.editor.focused();
    assert!(!talk.editor.markdown_rendered(view));
    assert_eq!(talk.toggle(), "not a Markdown document");
}

#[test]
fn a_view_at_the_end_keeps_following() {
    let mut talk = Talk::reading();
    talk.size(6);
    for n in 0..30 {
        talk.event(piece(
            1,
            &format!("{n} is **[a](https://b.c)**\n\n**d{n}**"),
        ));
        let read = talk.read();
        assert!(read.ends_with(&format!("\nd{n}")), "{read}");
        let view = talk.view("Claude");
        let rows = talk
            .editor
            .view_rows(view)
            .unwrap_or_else(|err| panic!("{err}"));
        let top = talk.editor.view(view).map(glyph_editor::View::anchor);
        let shown = top.map(|top| rows.distance(top, rows.last(), 6));
        assert!(matches!(shown, Ok(Some(..6))), "{n}: {shown:?}");
        talk.event(piece(1, "\n\n"));
    }
}

#[test]
fn a_hit_in_a_hidden_target_can_be_seen() {
    let mut talk = Talk::reading();
    talk.event(whole(1, "see [a](https://find.me) b\n\nc"));
    assert!(talk.read().contains("see a b"));
    let at = talk.said().find("find").unwrap_or_default();
    let view = talk.view("Claude");
    assert_eq!(
        talk.editor
            .set_selection(view, Selection::single(at, at + 4)),
        Ok(())
    );
    assert!(talk.read().contains("see [a](https://find.me) b"));
}

#[test]
fn comments_sit_under_the_same_line_in_both_views() {
    let mut talk = Talk::reading();
    talk.editor
        .agent_comments(super::ROOT.as_ref(), Ok(Vec::new()));
    talk.event(whole(1, "**one**\n\n[two](three)\n\nfour"));
    talk.event(Event::End(glyph_agent::End::Done));
    talk.read();
    let view = talk.view("Claude");
    assert_eq!(talk.editor.focus(view), Ok(()));
    let at = talk.said().find("[two").unwrap_or_default() + 1;
    let selection = Selection::single(at, at + 1);
    assert_eq!(talk.editor.set_selection(view, selection), Ok(()));
    talk.do_command("agent_comment");
    talk.write("why");
    talk.keys("ret");
    let rendered = talk.comment_rows();
    let last = rendered.last().map_or("", String::as_str);
    assert!(last.ends_with("why"), "{rendered:?}");
    assert_eq!(talk.toggle(), "Markdown as written");
    assert_eq!(talk.comment_rows(), rendered);
}
