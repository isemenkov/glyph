use glyph_agent::SlashCommand;
use glyph_editor::{CompletionSettings, DirEntry, EditorError, EntryKind, FileRequest, Found};

use super::several::session;
use super::views::{CLAUDE, PROMPT};
use super::*;
use crate::picker::type_text;

const EMPTY: &str = "this conversation is empty already";

fn command(name: &str, aliases: &[&str], takes: Option<&str>) -> SlashCommand {
    SlashCommand {
        name: name.to_owned(),
        description: format!("About {name}"),
        short: format!("Does {name}"),
        takes: takes.map(str::to_owned),
        aliases: aliases.iter().map(|&alias| alias.to_owned()).collect(),
        builtin: true,
    }
}

fn commands() -> Vec<SlashCommand> {
    vec![
        command("compact", &[], Some("[what to keep]")),
        command("clear", &["reset", "new"], Some("[name]")),
        command("usage", &["cost", "stats"], None),
        command("__remote", &[], None),
        SlashCommand {
            builtin: false,
            ..command("ops:go", &[], None)
        },
    ]
}

fn theirs(name: &str) -> SlashCommand {
    SlashCommand {
        builtin: false,
        ..command(name, &[], None)
    }
}

impl Talk {
    fn types(&mut self, text: &str) {
        self.now += PAUSE;
        type_text(&mut self.editor, text);
    }

    fn sends(&mut self, text: &str) {
        self.types(text);
        self.keys("ret");
    }

    /// A conversation whose first turn is over, its commands known.
    fn once_answered() -> Self {
        let mut talk = Self::started();
        talk.sends("one");
        talk.sent();
        talk.event(session("s"));
        talk.event(Event::Commands(commands()));
        talk.event(Event::End(End::Done));
        talk.sent();
        talk
    }

    fn menu_rows(&self) -> Vec<String> {
        let Some(menu) = self.editor.popups().menu() else {
            return Vec::new();
        };
        (0..menu.len())
            .filter_map(|n| menu.item(n).map(|item| item.label.clone()))
            .collect()
    }

    /// The text of the focused document.
    fn here(&self) -> String {
        self.editor.focused_document().text().to_string()
    }

    fn conversations(&self) -> usize {
        self.editor
            .documents()
            .filter(|(_, doc)| doc.name().starts_with("prompt to Claude"))
            .count()
    }
}

fn starts(requests: &[AgentRequest]) -> usize {
    requests
        .iter()
        .filter(|request| matches!(request, AgentRequest::Start { .. }))
        .count()
}

#[test]
fn each_word_closes_the_conversation_for_a_fresh_one() {
    for word in ["/clear", "/new", "/reset", "/clear  "] {
        let mut talk = Talk::once_answered();
        talk.sends(word);
        assert_eq!(talk.requests(), closed(), "{word}");
        assert_eq!(talk.conversations(), 1, "{word}");
        assert_eq!(talk.views(), [CLAUDE, PROMPT], "{word}");
        assert_eq!(talk.editor.focused_document().name(), PROMPT);
        assert_eq!(talk.here(), "");
        assert_eq!(talk.editor.mode(), Mode::Normal);
        assert_eq!(
            talk.message(),
            "a fresh conversation, agent_list goes back to the one before"
        );
        talk.keys("i");
        talk.sends("two");
        assert!(talk.all_requests().contains(&AgentRequest::Start {
            conversation: 2,
            root: PathBuf::from(ROOT),
            session: None,
            account: None,
            rules: Vec::new(),
        }));
    }
}

#[test]
fn the_one_before_is_taken_up_again_from_the_list() {
    let mut talk = Talk::once_answered();
    talk.sends("/clear");
    let found = Found {
        session: "s".to_owned(),
        first: "one".to_owned(),
        used: 0,
        edited: None,
        kept: Some("folder".to_owned()),
        resumable: true,
        account: None,
    };
    talk.command("agent_list");
    let ask = talk.all_requests().into_iter().find_map(|request| {
        let AgentRequest::List { ask, .. } = request else {
            return None;
        };
        Some(ask)
    });
    let found = Ok(vec![found]);
    talk.editor
        .agent_conversations(ask.unwrap_or_default(), found);
    assert!(
        talk.listed()
            .contains(&("closed".to_owned(), "one".to_owned())),
        "{:?}",
        talk.listed()
    );
}

impl Talk {
    fn go_to(&mut self, name: &str) {
        let document = self
            .editor
            .documents()
            .find(|(_, doc)| doc.name() == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .0;
        self.keys("esc");
        self.editor
            .show_document(document)
            .unwrap_or_else(|err| panic!("{err}"));
        self.keys("i");
    }
}

#[test]
fn with_more_text_nothing_is_sent() {
    let mut talk = Talk::once_answered();
    for (typed, more, text) in [
        ("/clear", " all of it", "/clear all of it"),
        ("/new", "\nthing", "/new\nthing"),
    ] {
        talk.types(typed);
        talk.editor
            .insert_text(more, talk.now)
            .unwrap_or_else(|err| panic!("{err}"));
        talk.keys("ret");
        assert_eq!(talk.all_requests(), []);
        assert!(
            talk.message()
                .ends_with("takes no text after it, nothing was sent")
        );
        assert_eq!(talk.here(), text);
        assert_eq!(talk.conversations(), 1);
        talk.keys("esc % d i");
    }
}

#[test]
fn an_empty_conversation_stays() {
    let mut talk = Talk::started();
    talk.sends("/clear");
    assert_eq!(talk.message(), EMPTY);
    assert_eq!((talk.here().as_str(), talk.conversations()), ("", 1));
    talk.command("agent_clear");
    assert_eq!(talk.message(), EMPTY);
}

type Open = fn() -> Talk;

fn sent_one() -> Talk {
    let mut talk = Talk::started();
    talk.sends("one");
    talk.sent();
    talk
}

#[test]
fn what_would_be_lost_is_asked_about_first() {
    let cases: [(&str, Open); 6] = [
        ("Claude still works here, stop it and close?", sent_one),
        (
            "Claude waits for your answer here, stop it and close?",
            || {
                let mut talk = sent_one();
                talk.asks("q", "make");
                talk.keys("esc");
                talk
            },
        ),
        (
            "a plan by Claude waits for you here, drop it and close?",
            || {
                let mut talk = sent_one();
                talk.event(super::plans::plan("p", super::plans::FIRST));
                talk.goes_to(PROMPT);
                talk.editor.set_mode(Mode::Insert);
                talk
            },
        ),
        (
            "Claude still runs 2 in the background here, stop that and close?",
            || {
                let mut talk = Talk::with_tasks();
                talk.event(session("s"));
                talk.sends("one");
                talk.sent();
                talk.event(Event::End(End::Done));
                talk.sent();
                talk
            },
        ),
        (
            "Claude Code has not kept this conversation, close it for good?",
            || {
                let mut talk = sent_one();
                talk.event(Event::End(End::Done));
                talk.sent();
                talk
            },
        ),
        ("Claude still works here, stop it and close?", || {
            let mut talk = Talk::once_answered();
            talk.sends("two");
            talk.sent();
            talk
        }),
    ];
    for (question, open) in cases {
        for no in ["n", "esc"] {
            let mut talk = open();
            talk.sends("/clear");
            let asked = talk.editor.prompt().map(|prompt| prompt.label().to_owned());
            assert_eq!(asked, Some(format!("{question} y yes, n no ")));
            talk.keys("x");
            assert!(talk.editor.prompt().is_some(), "{question}");
            talk.keys(no);
            assert!(talk.editor.prompt().is_none(), "{question}");
            assert_eq!(talk.requests(), [], "{question}");
            assert_eq!(talk.conversations(), 1, "{question}");
            assert_eq!(talk.here(), "/clear", "{question}");
            assert_eq!(talk.editor.mode(), Mode::Insert, "{question}");
        }
        let mut talk = open();
        talk.sends("/clear");
        talk.keys("y");
        assert_eq!(talk.requests(), closed(), "{question}");
        assert_eq!(talk.conversations(), 1, "{question}");
        assert_eq!(talk.here(), "", "{question}");
        assert_eq!(talk.editor.agent_waiting(), None, "{question}");
        assert_eq!(talk.views(), [CLAUDE, PROMPT], "{question}");
    }
}

#[test]
fn without_room_for_the_fresh_one_nothing_closes() {
    let mut talk = Talk::once_answered();
    talk.reads_beside("/w/a.rs");
    talk.command("wonly");
    let view = talk.editor.focused();
    assert_eq!(talk.editor.set_view_size(view, 3, 80), Ok(()));
    let cleared = talk
        .editor
        .run("agent_clear", glyph_editor::Invocation::new(talk.now));
    assert_eq!(cleared, Err(EditorError::NoRoom));
    assert_eq!(talk.requests(), []);
    assert_eq!(talk.conversations(), 1);
}

#[test]
fn no_view_of_the_one_before_is_left() {
    let mut talk = Talk::once_answered();
    talk.reads_beside("/w/a.rs");
    talk.goes_to(CLAUDE);
    talk.editor.set_mode(Mode::Normal);
    talk.keys("C-w v");
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT, CLAUDE]);
    talk.goes_to("a.rs");
    talk.editor.new_window();
    talk.goes_to(PROMPT);
    talk.command("agent_clear");
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    assert_eq!(talk.conversations(), 1);

    let mut talk = Talk::once_answered();
    talk.reads_beside("/w/a.rs");
    talk.goes_to(PROMPT);
    let other = talk.editor.new_window();
    talk.command("agent_clear");
    assert_eq!(talk.views(), ["a.rs", CLAUDE, PROMPT]);
    assert_eq!(talk.editor.show_window(other), Ok(()));
    assert_eq!(talk.views(), ["a.rs"]);
}

#[test]
fn the_mode_goes_along() {
    for (presses, mode) in [
        ("", "manual"),
        ("S-tab", "edits unasked"),
        ("S-tab S-tab", "auto"),
        ("S-tab S-tab S-tab", "plan"),
    ] {
        let mut talk = Talk::once_answered();
        if !presses.is_empty() {
            talk.keys(presses);
        }
        talk.sends("/clear");
        let status = talk
            .editor
            .agent_status(talk.editor.focused_view().document())
            .unwrap_or_else(|| panic!("no status"));
        assert_eq!(status.text, format!("Claude · {mode} · ready"));
    }
}

#[test]
fn a_draft_goes_along_with_the_command() {
    let mut talk = Talk::once_answered();
    talk.types("a draft");
    talk.command("agent_clear");
    assert_eq!(talk.conversations(), 1);
    assert_eq!(talk.here(), "a draft");
}

#[test]
fn an_empty_conversation_already_open_is_gone_to() {
    let mut talk = Talk::once_answered();
    talk.command("agent_new");
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), true);
    talk.go_to("prompt to Claude: one");
    talk.sends("/clear");
    assert_eq!(talk.editor.focused_document().name(), PROMPT);
    assert_eq!(talk.conversations(), 1);

    let mut talk = Talk::once_answered();
    talk.command("agent_new");
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), true);
    talk.keys("i");
    talk.types("a draft");
    talk.go_to("prompt to Claude: one");
    talk.sends("/clear");
    assert_eq!(talk.here(), "");
    assert_eq!(talk.conversations(), 2);
}

#[test]
fn a_command_of_the_project_goes_before_glyphs_own() {
    let mut talk = Talk::once_answered();
    talk.event(Event::Commands(vec![theirs("clear")]));
    talk.sends("/clear all");
    assert_eq!(talk.sent(), [glyph_agent::prompt("/clear all")]);
    talk.event(Event::Commands(vec![
        theirs("clear"),
        command("clear", &["new"], None),
    ]));
    talk.sends("/clear");
    assert!(talk.editor.prompt().is_some(), "a turn is under way");
    talk.keys("y");
    assert_eq!(talk.requests(), closed());
}

#[test]
fn a_reset_keeps_the_session_and_the_next_prompt_goes_on_with_it() {
    let mut talk = Talk::once_answered();
    talk.sends("two");
    talk.sent();
    talk.now += PAUSE;
    let events = vec![Event::Reset, session("other"), whole(9, "Who are you?")];
    talk.editor.agent_events(1, events, talk.now);
    let requests = talk.all_requests();
    assert!(requests.contains(&AgentRequest::End { conversation: 1 }));
    assert!(talk.said().ends_with(
        "**Claude left this conversation for a new one. Your next prompt goes on with this \
         conversation.**"
    ));
    assert_eq!(talk.state(), "Claude · manual · ready");
    talk.sends("three");
    assert!(
        talk.all_requests()
            .iter()
            .any(|request| matches!(request, AgentRequest::Start {
                session: Some(session), ..
            } if session == "s"))
    );
}

#[test]
fn a_slash_starts_the_agent_once_and_asks_for_the_commands() {
    let mut talk = Talk::started();
    talk.types("/");
    let requests = talk.all_requests();
    assert_eq!(starts(&requests), 1);
    assert_eq!(
        requests[1],
        AgentRequest::Ask {
            conversation: 1,
            message: glyph_agent::commands("1"),
        }
    );
    assert_eq!(talk.menu_rows(), ["clear", "new", "reset"]);
    talk.types("c");
    assert_eq!(talk.all_requests(), []);
    assert_eq!(talk.menu_rows(), ["clear"]);
    talk.event(Event::Commands(commands()));
    assert_eq!(talk.menu_rows(), ["compact", "clear", "usage"]);
    assert_eq!(talk.state(), "Claude · manual · ready");
    talk.keys("esc % d i");
    talk.types("x /");
    assert_eq!(talk.menu_rows(), Vec::<String>::new());
}

#[test]
fn nothing_starts_in_a_folder_not_trusted() {
    let mut talk = Talk::new();
    talk.open();
    talk.requests();
    talk.editor.agent_trust(Path::new(ROOT), false);
    talk.types("/");
    talk.command("agent_commands");
    assert_eq!(starts(&talk.all_requests()), 0);
}

#[test]
fn the_menu_has_the_agents_commands_but_for_hidden_ones() {
    let mut talk = Talk::once_answered();
    talk.types("/");
    assert_eq!(talk.menu_rows(), ["compact", "clear", "usage", "ops:go"]);
    let detail = |talk: &Talk, n: usize| {
        let menu = talk.editor.popups().menu();
        menu.and_then(|menu| menu.item(n)?.detail.clone())
    };
    assert_eq!(detail(&talk, 0).as_deref(), Some("Does compact"));
    assert_eq!(
        detail(&talk, 1).as_deref(),
        Some("Go to a fresh conversation; this one closes, the list goes back to it.")
    );
    talk.types("s");
    assert_eq!(talk.menu_rows(), ["usage", "ops:go", "clear"]);
    talk.keys("backspace");
    talk.types("cost");
    assert_eq!(talk.menu_rows(), ["usage"]);
    talk.keys("tab");
    assert_eq!(talk.here(), "/usage");
    assert_eq!(talk.menu_rows(), Vec::<String>::new());
    talk.keys("esc % d i");
    talk.types("/ops:g");
    assert_eq!(talk.menu_rows(), ["ops:go"]);
    talk.keys("backspace backspace");
    assert_eq!(talk.menu_rows(), ["ops:go"]);
}

#[test]
fn ret_inserts_a_row_chosen_and_sends_without_one() {
    let mut talk = Talk::once_answered();
    talk.types("/comp");
    talk.keys("down ret");
    assert_eq!(talk.here(), "/compact ");
    talk.types("the names");
    talk.keys("ret");
    assert_eq!(talk.sent(), [glyph_agent::prompt("/compact the names")]);
    talk.event(Event::End(End::Done));
    talk.sent();
    talk.types("/usage");
    assert_eq!(talk.menu_rows(), ["usage"]);
    talk.keys("ret");
    assert_eq!(talk.sent(), [glyph_agent::prompt("/usage")]);
}

#[test]
fn a_row_chosen_stays_when_the_list_comes() {
    let mut talk = Talk::started();
    talk.types("/");
    talk.keys("down");
    talk.event(Event::Commands(vec![
        command("a", &[], None),
        theirs("new"),
    ]));
    let menu = talk.editor.popups().menu();
    assert_eq!(menu.map(glyph_editor::Menu::selected), Some(2));
    talk.keys("ret");
    assert_eq!(talk.here(), "/new");
}

#[test]
fn a_word_that_matched_nothing_gets_a_menu_when_the_list_comes() {
    let mut talk = Talk::started();
    talk.types("/us");
    assert_eq!(talk.menu_rows(), Vec::<String>::new());
    talk.event(Event::Commands(commands()));
    assert_eq!(talk.menu_rows(), ["usage"]);
}

#[test]
fn an_unknown_command_is_sent_by_the_second_ret() {
    let mut talk = Talk::once_answered();
    talk.sends("/nosuch thing");
    assert_eq!(
        talk.message(),
        "no command /nosuch, ret again sends it as text"
    );
    assert_eq!(talk.all_requests(), []);
    talk.types("s");
    talk.keys("ret");
    assert_eq!(talk.all_requests(), []);
    talk.keys("ret");
    assert_eq!(talk.sent(), [glyph_agent::prompt("/nosuch things")]);
    talk.event(Event::End(End::Done));
    talk.sent();
    for text in ["/home/me", "/cost", "/help", "/compact a b"] {
        talk.sends(text);
        assert_eq!(talk.sent(), [glyph_agent::prompt(text)], "{text}");
        talk.event(Event::End(End::Done));
        talk.sent();
    }
}

#[test]
fn before_the_list_and_without_one_every_command_is_sent() {
    let mut talk = Talk::started();
    talk.sends("/nosuch");
    assert_eq!(talk.sent(), [glyph_agent::prompt("/nosuch")]);
    talk.event(Event::Commands(Vec::new()));
    talk.sends("/nosuch");
    assert_eq!(talk.sent(), [glyph_agent::prompt("/nosuch")]);
}

#[test]
fn glyphs_way_is_named_for_what_does_not_work_here() {
    for (name, way) in [
        ("plan", Some("S-tab in the prompt")),
        ("resume", Some("agent_list")),
        ("exit", Some("close it")),
        ("quit", Some("close it")),
        ("login", Some("\n\n    claude")),
        ("logout", Some("\n\n    claude")),
        ("permissions", Some("\n\n    claude")),
        ("memory", Some("\n\n    claude")),
        ("hooks", Some("\n\n    claude")),
        ("theme", None),
        ("help", None),
    ] {
        let mut talk = Talk::once_answered();
        talk.sends(&format!("/{name}"));
        assert_eq!(talk.sent(), [glyph_agent::prompt(&format!("/{name}"))]);
        let answer = format!("/{name} isn't available in this environment.");
        talk.event(whole(5, &answer));
        let said = talk.said();
        let after = said.split_once(&answer).map(|(_, after)| after);
        match way {
            Some(way) => assert!(after.is_some_and(|after| after.contains(way)), "{said}"),
            None => assert_eq!(after, Some(""), "{name}"),
        }
    }
}

#[test]
fn the_command_for_commands_goes_to_the_prompt() {
    let mut talk = Talk::once_answered();
    talk.keys("esc C-w k");
    talk.command("agent_commands");
    assert_eq!(talk.here(), "/");
    assert_eq!(talk.editor.mode(), Mode::Insert);
    assert_eq!(talk.menu_rows().len(), 4);
    talk.keys("esc % d i");
    talk.types("a text");
    talk.command("agent_commands");
    assert_eq!(talk.here(), "a text");
    assert_eq!(
        talk.message(),
        "the prompt has a text already, a command starts an empty one"
    );
}

#[test]
fn a_command_begun_goes_on_where_it_was() {
    for begun in ["/", "/cle"] {
        let mut talk = Talk::once_answered();
        talk.types(begun);
        talk.keys("esc");
        talk.reads("/w/a.rs");
        talk.command("agent_commands");
        assert_eq!(talk.editor.mode(), Mode::Insert, "{begun}");
        assert!(talk.menu_rows().contains(&"clear".to_owned()), "{begun}");
        talk.types("x");
        assert_eq!(talk.here(), format!("{begun}x"));
    }
}

#[test]
fn a_path_in_the_prompt_completes_once_it_has_a_second_slash() {
    let mut talk = Talk::once_answered();
    talk.editor.set_completion_settings(CompletionSettings {
        paths: true,
        ..CompletionSettings::default()
    });
    let mut dirs = |text: &str| {
        talk.keys("esc % d i");
        talk.types(text);
        let requests = talk.editor.take_requests();
        let mut dirs = requests.into_iter().filter_map(|request| match request {
            Request::File(FileRequest::ListPathDir { seq, dir }) => Some((seq, dir)),
            _ => None,
        });
        dirs.next_back()
    };
    assert_eq!(dirs("/ho"), None);
    let (_, dir) = dirs("see /ho").unwrap_or_else(|| panic!("not asked"));
    assert_eq!(dir, Path::new("/"));
    let (seq, dir) = dirs("/home/").unwrap_or_else(|| panic!("not asked"));
    assert_eq!(dir, Path::new("/home"));
    let entry = DirEntry {
        name: "me".to_owned(),
        kind: EntryKind::Dir,
        link: None,
    };
    assert!(talk.editor.path_dir_result(seq, vec![entry], talk.now));
    assert_eq!(talk.menu_rows(), ["me/"]);
}
