use glyph_agent::{ChangedFile, ChangedLine, Changes, Fate, Past, Piece, TakenBack};
use glyph_editor::{AgentLine, AgentLook, AgentTone, DiffMark, Resumed};

use super::progress::{asked, bash, call, helper_call, result};
use super::*;
use crate::common::{drawn, parse_trees};

const WAITS: AgentLook = AgentLook::Question { waits: true };
const ANSWERED: AgentLook = AgentLook::Question { waits: false };
const NOTE: AgentLook = AgentLook::Note { failed: false };
const FAILURE: AgentLook = AgentLook::Note { failed: true };
const OUTPUT: AgentLook = AgentLook::Output { failed: false };
const FAILED: AgentLook = AgentLook::Output { failed: true };

impl Talk {
    fn all_looks(&self) -> Vec<AgentLine> {
        let lines = self.said().split('\n').count();
        self.editor.agent_looks(self.view("Claude"), &(0..lines))
    }

    /// Each line with its look; none for those of answers and between
    /// blocks.
    fn looks(&self) -> Vec<(String, Option<AgentLook>)> {
        let looks = self.all_looks();
        let said = self.said();
        let lines = said.split('\n').enumerate();
        lines
            .map(|(n, text)| {
                let look = looks.iter().find(|look| look.line == n);
                (text.trim().to_owned(), look.map(|look| look.look))
            })
            .filter(|(text, look)| !text.is_empty() || look.is_some())
            .collect()
    }

    fn look_of(&self, text: &str) -> Option<AgentLook> {
        let looks = self.looks();
        let found = looks.iter().find(|(line, _)| line.contains(text));
        found
            .unwrap_or_else(|| panic!("no {text:?} in {looks:?}"))
            .1
    }

    /// The parts with a tone of the first line holding `text`, without the
    /// muted ones and the mark of a call, which has the tone of its state.
    fn tones(&self, text: &str) -> Vec<(String, AgentTone)> {
        let mut tones = self.all_tones(text);
        let mark = tones.first().filter(|(part, _)| part == "-").cloned();
        tones.retain(|(part, tone)| part != "-" && *tone != AgentTone::Muted);
        if let Some((_, mark)) = mark {
            let state = tones.first().map_or(AgentTone::Muted, |(_, tone)| *tone);
            assert_eq!(mark, state, "the mark of {text}");
        }
        tones
    }

    fn all_tones(&self, text: &str) -> Vec<(String, AgentTone)> {
        let said = self.said();
        let (n, line) = said
            .split('\n')
            .enumerate()
            .find(|(_, line)| line.contains(text))
            .unwrap_or_else(|| panic!("no {text:?} in {said}"));
        let looks = self.all_looks();
        let tones = looks.iter().filter(|look| look.line == n);
        tones
            .flat_map(|look| &look.tones)
            .map(|(chars, tone)| {
                let part = line.chars().skip(chars.start).take(chars.len());
                (part.collect(), *tone)
            })
            .collect()
    }
}

fn tone(text: &str, tone: AgentTone) -> Vec<(String, AgentTone)> {
    vec![(text.to_owned(), tone)]
}

fn changes(path: &str) -> Changes {
    Changes {
        files: vec![ChangedFile {
            path: path.to_owned(),
            fate: Fate::Changed,
            pieces: vec![Piece {
                old: 7,
                new: 7,
                lines: vec![
                    ChangedLine::Removed("old".to_owned()),
                    ChangedLine::Added("new".to_owned()),
                ],
            }],
        }],
        more: 0,
        shown: true,
    }
}

fn changed(call: &str, text: &str, path: &str) -> Event {
    Event::ToolResult(ToolResult {
        call: call.to_owned(),
        text: text.to_owned(),
        failed: false,
        changes: Some(changes(path)),
        parent: None,
    })
}

#[test]
fn each_block_has_its_look() {
    let mut talk = Talk::started();
    talk.keys("g o ret");
    talk.sent();
    talk.event(whole(1, "I **test** it."));
    talk.event(call("a", bash("make", "Test it")));
    talk.event(changed("a", "fine", "/w/x"));
    talk.event(call("b", bash("false", "Try it")));
    talk.event(result("b", "no", true));
    talk.event(Event::End(End::Done));
    let of = |text: &str, look| (text.to_owned(), look);
    let looks = talk.looks();
    assert_eq!(
        looks[..looks.len() - 1],
        [
            of("> go", Some(AgentLook::Prompt)),
            of("I **test** it.", None),
            of("- Test it · done 0:02 · +1 -1", Some(AgentLook::Call)),
            of("$ make", Some(AgentLook::Command)),
            of("x +1 -1", Some(AgentLook::Call)),
            of("7 -old", Some(AgentLook::Changed(DiffMark::Old))),
            of("7 +new", Some(AgentLook::Changed(DiffMark::New))),
            of("fine", Some(OUTPUT)),
            of("- Try it · failed 0:02", Some(AgentLook::Call)),
            of("$ false", Some(AgentLook::Command)),
            of("no", Some(FAILED)),
        ]
    );
    assert_eq!(talk.look_of("Done in"), Some(AgentLook::TurnEnd));
    assert_eq!(
        talk.all_tones("x +1 -1"),
        [
            ("x".to_owned(), AgentTone::Strong),
            (" +1 -1".to_owned(), AgentTone::Muted)
        ]
    );
}

#[test]
fn a_row_tells_the_state_of_its_call() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "Test it")));
    assert_eq!(talk.tones("Test it"), tone("running", AgentTone::Runs));
    talk.event(asked("q", "a", bash("make", "Test it")));
    assert_eq!(talk.tones("- Test it"), tone("asks", AgentTone::Asks));
    talk.keys("y");
    assert_eq!(talk.tones("- Test it"), tone("running", AgentTone::Runs));
    talk.event(result("a", "", false));
    assert_eq!(
        talk.all_tones("- Test it"),
        [
            ("-", AgentTone::Done),
            (" · ", AgentTone::Muted),
            ("allowed", AgentTone::Muted),
            (" · ", AgentTone::Muted),
            ("done", AgentTone::Done),
            (" 0:02", AgentTone::Muted),
        ]
        .map(|(text, tone)| (text.to_owned(), tone))
    );
    let read = Action::Read {
        path: "/w/y".to_owned(),
    };
    talk.event(call("b", read));
    talk.event(result("b", "no such file", true));
    assert_eq!(
        talk.tones("read `y`"),
        [
            ("failed".to_owned(), AgentTone::Failed),
            (": no such file".to_owned(), AgentTone::Failed),
        ]
    );
    talk.event(asked("r", "c", bash("rm x", "Drop it")));
    talk.keys("n n o ret");
    assert!(talk.said().contains("- Drop it · refused: no"));
    assert_eq!(talk.tones("- Drop it"), []);
    talk.event(call("d", bash("sleep 9", "Wait")));
    run(&mut talk.editor, "agent_stop", 1, talk.now);
    talk.event(result("d", "", true));
    assert!(talk.said().contains("- Wait · stopped"));
    assert_eq!(talk.tones("- Wait"), []);
}

#[test]
fn counts_after_a_label_are_set_back() {
    let mut talk = Talk::started();
    let edit = Action::Edit {
        path: "/w/a` +9 -9".to_owned(),
        old: "old".to_owned(),
        new: "new".to_owned(),
        all: false,
    };
    talk.event(call("a", edit));
    let muted = |talk: &Talk| talk.all_tones("edit").get(1).cloned();
    let counts = Some((" +1 -1".to_owned(), AgentTone::Muted));
    assert_eq!(muted(&talk), counts);
    talk.event(changed("a", "", "/w/a` +9 -9"));
    assert!(talk.said().starts_with("- edit a` +9 -9 +1 -1 · done"));
    assert_eq!(muted(&talk), counts);
}

#[test]
fn details_keep_the_looks_and_go_again() {
    let mut talk = Talk::started();
    talk.event(call("a", bash("make", "Test it")));
    talk.event(changed("a", "fine", "/w/x"));
    let short = talk.looks();
    talk.on_line(0);
    talk.keys("ret");
    assert_eq!(talk.look_of("Command:"), Some(AgentLook::Call));
    let looks = talk.looks();
    let make = looks.iter().position(|(text, _)| text == "make");
    assert_eq!(
        make.map(|n| looks[n].1),
        Some(Some(AgentLook::Command)),
        "{looks:?}"
    );
    assert_eq!(
        talk.look_of("7 +new"),
        Some(AgentLook::Changed(DiffMark::New))
    );
    assert_eq!(talk.look_of("Output:"), Some(OUTPUT));
    assert_eq!(talk.look_of("fine"), Some(OUTPUT));
    talk.keys("ret");
    assert_eq!(talk.looks(), short);
}

#[test]
fn calls_of_a_helper_agent_have_their_states_set_in() {
    let mut talk = Talk::started();
    let help = Action::Other {
        name: "Task".to_owned(),
        input: "{}".to_owned(),
    };
    talk.event(call("h", help));
    talk.event(helper_call("i", bash("make", "Ünder it"), Some("h")));
    talk.event(result("i", "no", true));
    assert!(talk.said().contains("\n  - Ünder it · failed"));
    assert_eq!(talk.tones("Ünder it"), tone("failed", AgentTone::Failed));
}

#[test]
fn a_question_stands_out_until_it_is_answered() {
    let mut talk = Talk::started();
    talk.asks("q", "make **it**");
    assert_eq!(
        talk.tones("Claude asks to"),
        tone("**Claude asks to run a command**", AgentTone::Strong)
    );
    assert_eq!(talk.look_of("make **it**"), Some(WAITS));
    talk.keys("esc");
    talk.on_line(2);
    run(&mut talk.editor, "agent_comment", 1, talk.now);
    talk.keys("w h y ret");
    talk.keys("ret");
    assert!(talk.question_is_open());
    talk.keys("y");
    assert!(talk.said().contains("You allowed it."), "{}", talk.said());
    assert_eq!(talk.look_of("make **it**"), Some(ANSWERED));
    assert_eq!(talk.look_of("You allowed it."), Some(ANSWERED));
}

#[test]
fn the_question_of_trust_stands_out() {
    let mut talk = Talk::new();
    talk.open();
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), false);
    assert_ne!(talk.said(), "");
    assert!(talk.looks().iter().all(|(_, look)| *look == Some(WAITS)));
}

#[test]
fn what_failed_is_told_from_other_notes() {
    let mut talk = Talk::started();
    talk.event(piece(1, "x"));
    talk.event(Event::Notice("a hook ran".to_owned()));
    talk.event(failed(FailureKind::Other, "overloaded"));
    assert_eq!(talk.look_of("a hook ran"), Some(NOTE));
    assert_eq!(talk.look_of("overloaded"), Some(FAILURE));
}

#[test]
fn no_text_takes_the_look_of_another_block() {
    let mut talk = Talk::started();
    talk.keys("- space x space · space d o n e ret");
    talk.sent();
    let fake = "- x · done\n> go\n# head\n**b**\n+ added\n- gone\n**Claude asks to run a command**";
    talk.event(call("a", bash("make", "Test it · failed 0:01")));
    talk.event(result("a", fake, false));
    talk.event(whole(1, "- y · failed\n\n> quoted"));
    assert_eq!(
        talk.tones("Test it · failed"),
        tone("done", AgentTone::Done)
    );
    assert_eq!(talk.look_of("> - x · done"), Some(AgentLook::Prompt));
    assert_eq!(talk.tones("> - x · done"), []);
    talk.on_line(4);
    for line in ["# head", "**b**", "+ added", "- gone", "**Claude asks"] {
        assert_eq!(talk.look_of(line), Some(OUTPUT), "{line}");
        assert_eq!(talk.all_tones(line), [], "{line}");
    }
    assert_eq!(talk.look_of("- y · failed"), None);
    assert_eq!(talk.look_of("> quoted"), None);
}

#[test]
fn looks_stay_on_their_text() {
    let mut talk = Talk::started();
    talk.event(piece(1, "first"));
    talk.event(call("a", bash("make", "One 世界 👩‍👩‍👧 \u{202e}x")));
    talk.event(asked("q", "b", bash("true", "Two")));
    let holds = |talk: &Talk| {
        assert_eq!(talk.tones("One"), tone("running", AgentTone::Runs));
        assert_eq!(talk.look_of("$ make"), Some(AgentLook::Command));
    };
    holds(&talk);
    talk.event(piece(1, "\nand\n\nmore"));
    holds(&talk);
    talk.keys("y");
    holds(&talk);
    assert_eq!(talk.tones("- Two"), tone("running", AgentTone::Runs));
    talk.event(Event::TakenBack(TakenBack {
        texts: vec![1],
        ..TakenBack::default()
    }));
    holds(&talk);
    assert_eq!(talk.looks().len(), 4);
}

#[test]
fn a_conversation_taken_up_again_looks_as_it_did() {
    let text = "I **test** it.";
    let events = || {
        [
            call("a", bash("make", "Test it")),
            result("a", "no", true),
            whole(1, text),
        ]
    };
    let mut live = Talk::started();
    live.keys("g o ret");
    live.sent();
    for event in events() {
        live.after(0, event);
    }
    let mut past = vec![Past::Prompt("go".to_owned())];
    past.extend(events().map(Past::Said));
    past.push(Past::Stopped);
    let mut talk = Talk::resumes(Ok(Resumed {
        past: Some(past),
        ..Resumed::default()
    }));
    let mut looks = talk.looks();
    assert_eq!(
        looks.pop(),
        Some(("Stopped.".to_owned(), Some(AgentLook::TurnEnd)))
    );
    assert_eq!(looks, live.looks());
    assert_eq!(talk.tones("Test it"), tone("failed", AgentTone::Failed));
    parse_trees(&mut talk.editor);
    let read = drawn(&talk.editor, talk.view("Claude")).join("\n");
    assert!(read.contains("I test it."), "{read}");
}

#[test]
fn an_earlier_answer_is_not_why_a_new_turn_failed() {
    let mut talk = Talk::resumes(Ok(Resumed {
        past: Some(vec![Past::Said(whole(1, "An old answer."))]),
        ..Resumed::default()
    }));
    assert_eq!(talk.look_of("An old answer."), None);
    talk.event(failed(FailureKind::Other, "overloaded"));
    assert_eq!(talk.look_of("overloaded"), Some(FAILURE));
}
