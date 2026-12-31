use glyph_config::AgentAccount;
use glyph_editor::{AgentAccounts, EditorError, FileFacts, Found, OnDisk, PickerKind, Resumed};

use super::*;

const PERSONAL: &str = "/h/.claude";
const WORK: &str = "/h/.claude-2";

fn accounts(named: &[(&str, &str)]) -> AgentAccounts {
    AgentAccounts {
        named: named
            .iter()
            .map(|(name, folder)| AgentAccount {
                name: (*name).to_owned(),
                folder: PathBuf::from(folder),
            })
            .collect(),
        own: Some(PathBuf::from(PERSONAL)),
        default: Some(PathBuf::from(PERSONAL)),
        login: None,
    }
}

pub(super) fn two() -> AgentAccounts {
    accounts(&[("personal", PERSONAL), ("work", WORK)])
}

fn trusted() -> AgentRequest {
    AgentRequest::Trusted {
        root: PathBuf::from(ROOT),
    }
}

fn asked() -> AgentRequest {
    AgentRequest::Account {
        root: PathBuf::from(ROOT),
    }
}

fn uses(folder: &str) -> AgentRequest {
    AgentRequest::UseAccount {
        root: PathBuf::from(ROOT),
        folder: PathBuf::from(folder),
    }
}

fn found(session: &str, first: &str, account: Option<&str>) -> Found {
    Found {
        session: session.to_owned(),
        first: first.to_owned(),
        used: 0,
        edited: None,
        kept: None,
        resumable: true,
        account: account.map(PathBuf::from),
    }
}

impl Talk {
    fn with(accounts: AgentAccounts) -> Self {
        let mut talk = Self::new();
        talk.editor.set_home(Some(PathBuf::from("/h")));
        talk.editor.set_agent_accounts(accounts);
        talk
    }

    /// A conversation opened with the account last chosen in the project.
    fn on(accounts: AgentAccounts, folder: &str) -> Self {
        let mut talk = Self::with(accounts);
        talk.opens_with(folder);
        talk
    }

    fn opens_with(&mut self, folder: &str) {
        self.open();
        assert_eq!(self.requests(), [asked()]);
        self.last(Some(folder));
        assert_eq!(self.requests(), [trusted()]);
        self.editor.agent_trust(Path::new(ROOT), true);
    }

    fn last(&mut self, folder: Option<&str>) {
        self.editor
            .agent_account(Path::new(ROOT), folder.map(Path::new));
    }

    fn there(&mut self, folder: &str) {
        self.editor.agent_account_found(Path::new(folder), Ok(()));
    }

    fn lists_accounts(&self) -> bool {
        self.editor
            .picker()
            .is_some_and(|picker| *picker.kind() == PickerKind::AgentAccount)
    }

    fn cells(&self) -> Vec<Vec<String>> {
        let Some(picker) = self.editor.picker() else {
            return Vec::new();
        };
        (0..picker.len())
            .filter_map(|n| {
                let cells = &picker.row(n)?.0.cells;
                Some(cells.iter().map(|cell| cell.text.to_string()).collect())
            })
            .collect()
    }

    /// The accounts the processes asked for since the last call start with.
    fn started_with(&mut self) -> Vec<(u64, Option<PathBuf>)> {
        self.all_requests()
            .into_iter()
            .filter_map(|request| match request {
                AgentRequest::Start {
                    conversation,
                    account,
                    ..
                } => Some((conversation, account)),
                _ => None,
            })
            .collect()
    }

    fn list_with(&mut self, earlier: Vec<Found>) -> Vec<Vec<String>> {
        run(&mut self.editor, "exp_agents_list", 1, self.now);
        let ask = self
            .all_requests()
            .into_iter()
            .find_map(|request| match request {
                AgentRequest::List { ask, .. } => Some(ask),
                _ => None,
            });
        self.editor
            .agent_conversations(ask.unwrap_or_default(), Ok(earlier));
        self.cells()
    }
}

#[test]
fn without_accounts_nothing_is_asked_or_shown() {
    let mut talk = Talk::with(accounts(&[]));
    run(&mut talk.editor, "exp_agents_account", 1, talk.now);
    assert!(talk.editor.picker().is_none());
    assert_eq!(
        talk.editor.message(),
        Some("no accounts are named, add them under [agent-accounts] in config.toml")
    );
    talk.open();
    assert_eq!(talk.requests(), [trusted()]);
    talk.editor.agent_trust(Path::new(ROOT), true);
    assert_eq!(talk.state(), "Claude · manual · ready");
    talk.keys("h i ret");
    assert_eq!(talk.started_with(), [(1, None)]);
    talk.event(failed(FailureKind::Login, "no login"));
    assert!(
        talk.said()
            .contains("**Claude is not signed in: sign in by running claude in a terminal.**")
    );
}

#[test]
fn a_single_account_is_taken_without_asking() {
    let mut talk = Talk::with(accounts(&[("work", WORK)]));
    talk.open();
    assert_eq!(talk.requests(), [trusted()]);
    talk.editor.agent_trust(Path::new(ROOT), true);
    assert_eq!(talk.state(), "Claude · manual · ready");
    talk.keys("h i ret");
    assert_eq!(talk.started_with(), [(1, Some(PathBuf::from(WORK)))]);
}

#[test]
fn the_first_conversation_of_a_project_asks_for_the_account() {
    let mut talk = Talk::with(two());
    talk.open();
    assert_eq!(talk.requests(), [asked()]);
    talk.last(None);
    assert!(talk.lists_accounts());
    assert_eq!(
        talk.cells(),
        [["personal", "~/.claude", ""], ["work", "~/.claude-2", ""]]
    );
    talk.keys("down ret");
    assert_eq!(talk.requests(), [uses(WORK)]);
    talk.there(WORK);
    assert_eq!(talk.requests(), [trusted()]);
    talk.editor.agent_trust(Path::new(ROOT), true);
    assert_eq!(talk.state(), "Claude work · manual · ready");
    talk.keys("h i ret");
    assert_eq!(talk.started_with(), [(1, Some(PathBuf::from(WORK)))]);
    assert!(talk.state().starts_with("Claude work · manual · "));
}

#[test]
fn an_account_no_longer_named_is_asked_for_again() {
    let mut talk = Talk::with(two());
    talk.open();
    talk.requests();
    talk.last(Some("/h/.claude-3"));
    assert!(talk.lists_accounts());
    assert_eq!(talk.requests(), []);
}

#[test]
fn leaving_the_question_for_the_account_opens_nothing() {
    let mut talk = Talk::with(two());
    talk.open();
    talk.requests();
    talk.last(None);
    talk.keys("esc");
    assert!(talk.editor.picker().is_none());
    talk.last(Some(WORK));
    talk.there(WORK);
    talk.editor.agent_trust(Path::new(ROOT), true);
    assert_eq!(talk.requests(), []);
    assert_eq!(talk.editor.documents().count(), 1);
}

#[test]
fn files_wait_for_the_account_and_go_with_an_esc() {
    let mut talk = Talk::with(two());
    talk.editor.open_file(
        PathBuf::from("/w/a.rs"),
        glyph_editor::FileText::new(glyph_core::Rope::from_str("a\n")),
        glyph_editor::Place::Focused,
    );
    talk.requests();
    for choose in [false, true] {
        run(&mut talk.editor, "exp_agents_new_with", 1, talk.now);
        assert_eq!(talk.requests(), [asked()]);
        talk.last(None);
        if choose {
            talk.keys("ret");
            assert_eq!(talk.requests(), [uses(PERSONAL)]);
            talk.there(PERSONAL);
            talk.requests();
        } else {
            talk.keys("esc");
        }
    }
    talk.editor.agent_trust(Path::new(ROOT), true);
    let looks: Vec<_> = talk
        .requests()
        .into_iter()
        .filter_map(|request| match request {
            AgentRequest::LookAt { ask, paths, .. } => Some((ask, paths)),
            _ => None,
        })
        .collect();
    let [(ask, paths)] = looks.as_slice() else {
        panic!("{looks:?}");
    };
    assert_eq!(paths, &[PathBuf::from("/w/a.rs")]);
    let facts = FileFacts {
        path: PathBuf::from("/w/a.rs"),
        on_disk: OnDisk::Text,
        ignored: false,
        real: None,
        outside: false,
    };
    talk.editor.agent_files(*ask, Ok(vec![facts]));
    assert_eq!(
        talk.editor.message(),
        Some("added a.rs to the conversation with Claude")
    );

    talk.keys("esc");
    run(&mut talk.editor, "exp_agents_account", 1, talk.now);
    talk.keys("w o r k ret");
    talk.there(WORK);
    let status = talk.editor.agent_status(talk.document("prompt to Claude"));
    let status = status.unwrap_or_else(|| panic!("no status"));
    assert!(status.text.starts_with("Claude work · "));
    assert!(status.hints.contains("up 1 file"), "{}", status.hints);
}

#[test]
fn before_the_first_prompt_the_account_changes_in_place() {
    let mut talk = Talk::on(two(), PERSONAL);
    assert_eq!(talk.state(), "Claude personal · manual · ready");
    run(&mut talk.editor, "exp_agents_account", 1, talk.now);
    assert_eq!(
        talk.cells(),
        [
            ["personal", "~/.claude", "in use"],
            ["work", "~/.claude-2", ""]
        ]
    );
    talk.keys("esc");
    assert_eq!(talk.state(), "Claude personal · manual · ready");
    run(&mut talk.editor, "exp_agents_account", 1, talk.now);
    talk.keys("down ret");
    assert_eq!(talk.requests(), [uses(WORK)]);
    talk.there(WORK);
    assert_eq!(talk.requests(), []);
    assert_eq!(talk.state(), "Claude work · manual · ready");
    assert_eq!(
        talk.editor.message(),
        Some("this conversation uses the account work")
    );
    talk.keys("h i ret");
    assert_eq!(talk.started_with(), [(1, Some(PathBuf::from(WORK)))]);
}

#[test]
fn after_the_first_prompt_another_account_starts_a_new_conversation() {
    let mut talk = Talk::on(two(), PERSONAL);
    talk.keys("o n e ret");
    assert_eq!(talk.started_with(), [(1, Some(PathBuf::from(PERSONAL)))]);
    run(&mut talk.editor, "exp_agents_account", 1, talk.now);
    talk.keys("down ret");
    talk.requests();
    talk.there(WORK);
    assert_eq!(talk.requests(), [trusted()]);
    talk.editor.agent_trust(Path::new(ROOT), true);
    talk.keys("t w o ret");
    assert_eq!(talk.started_with(), [(2, Some(PathBuf::from(WORK)))]);
    talk.editor
        .agent_ended(1, AgentEnd::NotStarted("gone".to_owned()));
    let rows = talk.list_with(Vec::new());
    let named: Vec<_> = rows.iter().map(|row| [&row[1], &row[2]]).collect();
    assert_eq!(named, [["two", "work"], ["one", "personal"]]);
    talk.keys("down ret");
    talk.keys("a g a i n ret");
    assert_eq!(talk.started_with(), [(1, Some(PathBuf::from(PERSONAL)))]);
}

#[test]
fn a_missing_folder_is_named_and_starts_nothing() {
    let gone = || Err("the folder of the account does not exist: /h/.claude-2".to_owned());
    let mut talk = Talk::with(two());
    talk.open();
    talk.requests();
    talk.last(None);
    talk.keys("down ret");
    talk.requests();
    talk.editor.agent_account_found(Path::new(WORK), gone());
    assert_eq!(
        talk.editor.message(),
        Some("the folder of the account does not exist: /h/.claude-2")
    );
    assert_eq!(talk.requests(), []);
    talk.editor.agent_trust(Path::new(ROOT), true);
    assert_eq!(talk.editor.documents().count(), 1);

    let mut talk = Talk::on(two(), PERSONAL);
    run(&mut talk.editor, "exp_agents_account", 1, talk.now);
    talk.keys("down ret");
    talk.editor.agent_account_found(Path::new(WORK), gone());
    assert_eq!(talk.state(), "Claude personal · manual · ready");
}

#[test]
fn an_earlier_conversation_goes_on_with_its_own_account() {
    let mut talk = Talk::with(two());
    let rows = talk.list_with(vec![
        found("s1", "at work", Some(WORK)),
        found("s2", "at home", Some(PERSONAL)),
        found("s3", "removed", Some("/h/.claude-3")),
        Found {
            resumable: false,
            ..found("s4", "lost", None)
        },
    ]);
    let named: Vec<_> = rows.iter().map(|row| [&row[1], &row[2]]).collect();
    assert_eq!(
        named,
        [
            ["at work", "work"],
            ["at home", "personal"],
            ["removed", "~/.claude-3"],
            ["lost", ""],
        ]
    );
    talk.keys("ret");
    assert_eq!(talk.requests(), [trusted()]);
    talk.editor.agent_trust(Path::new(ROOT), true);
    assert_eq!(
        talk.requests(),
        [AgentRequest::Resume {
            conversation: 1,
            root: PathBuf::from(ROOT),
            session: "s1".to_owned(),
            kept: None,
            account: Some(PathBuf::from(WORK)),
        }]
    );
    let resumed = Resumed {
        past: Some(Vec::new()),
        ..Resumed::default()
    };
    talk.editor.agent_resumed(1, Ok(resumed));
    assert_eq!(talk.state(), "Claude work · manual · ready");
    talk.keys("h i ret");
    let requests = talk.all_requests();
    assert!(requests.iter().any(|request| matches!(
        request,
        AgentRequest::Start { session: Some(session), account: Some(account), .. }
            if session == "s1" && account == Path::new(WORK)
    )));
    assert!(requests.iter().any(|request| matches!(
        request,
        AgentRequest::Keep { saved, .. } if saved.account.as_deref() == Some(Path::new(WORK))
    )));
}

#[test]
fn the_accounts_named_go_with_the_question_for_the_list() {
    let mut talk = Talk::with(two());
    run(&mut talk.editor, "exp_agents_list", 1, talk.now);
    let folders = talk
        .requests()
        .into_iter()
        .find_map(|request| match request {
            AgentRequest::List { accounts, .. } => Some(accounts),
            _ => None,
        });
    assert_eq!(folders, Some(vec![PERSONAL.into(), WORK.into()]));
}

#[test]
fn a_changed_config_renames_accounts_and_open_conversations_keep_theirs() {
    let mut talk = Talk::on(two(), WORK);
    talk.editor.set_agent_accounts(accounts(&[
        ("job", WORK),
        ("personal", PERSONAL),
        ("other", "/x"),
    ]));
    assert_eq!(talk.state(), "Claude job · manual · ready");
    talk.editor
        .set_agent_accounts(accounts(&[("personal", PERSONAL)]));
    assert_eq!(talk.state(), "Claude ~/.claude-2 · manual · ready");
    talk.keys("h i ret");
    assert_eq!(talk.started_with(), [(1, Some(PathBuf::from(WORK)))]);
}

#[test]
fn not_signed_in_names_the_account_and_the_command() {
    let odd = "/h/it's mine";
    for (folder, command) in [
        (PERSONAL, "    env -u CLAUDE_CONFIG_DIR claude auth login"),
        (WORK, "    CLAUDE_CONFIG_DIR=~/.claude-2 claude auth login"),
        (
            odd,
            "    CLAUDE_CONFIG_DIR='/h/it'\\''s mine' claude auth login",
        ),
    ] {
        let named = accounts(&[("one", PERSONAL), ("two", WORK), ("three", odd)]);
        let name = named
            .named
            .iter()
            .find(|account| account.folder == Path::new(folder))
            .map_or_default(|account| account.name.clone());
        let mut talk = Talk::on(named, folder);
        talk.keys("h i ret");
        talk.event(failed(FailureKind::Login, "no login"));
        let said = talk.said();
        assert!(
            said.contains(&format!("not signed in to the account {name}: ")),
            "{said}"
        );
        assert!(said.contains(command), "{said}");
        assert!(said.contains("no login"), "{said}");
    }
}

#[test]
fn a_variable_that_decides_the_login_is_named_once() {
    let login = Some("ANTHROPIC_API_KEY");
    let note = "ANTHROPIC_API_KEY is set in Glyph's environment";
    let mut talk = Talk::on(AgentAccounts { login, ..two() }, WORK);
    assert_eq!(talk.said().matches(note).count(), 1);
    talk.keys("h i ret");
    talk.editor.agent_ended(1, AgentEnd::Missing);
    talk.keys("h i ret");
    assert_eq!(talk.said().matches(note).count(), 1, "{}", talk.said());

    let one = accounts(&[("work", WORK)]);
    let mut talk = Talk::with(AgentAccounts { login, ..one });
    talk.open();
    talk.editor.agent_trust(Path::new(ROOT), true);
    talk.keys("h i ret");
    assert!(!talk.said().contains(note));
}

#[test]
fn set_does_not_take_the_accounts() {
    let mut talk = Talk::new();
    for typed in [
        "set agent-accounts /a",
        "set agent-accounts.work /a",
        "set agent-accounts",
        "set! agent-accounts.work",
    ] {
        assert_eq!(
            talk.editor.run_typed(typed, talk.now),
            Err(EditorError::OnlyInFile("agent-accounts")),
            "{typed}"
        );
    }
}

#[test]
fn another_account_ends_the_agent_started_for_its_commands() {
    let mut talk = Talk::on(two(), PERSONAL);
    let known = glyph_agent::SlashCommand {
        name: "usage".to_owned(),
        ..Default::default()
    };
    talk.keys("/");
    assert_eq!(talk.started_with(), [(1, Some(PathBuf::from(PERSONAL)))]);
    talk.event(Event::Commands(vec![known]));
    run(&mut talk.editor, "exp_agents_account", 1, talk.now);
    talk.keys("down ret");
    talk.there(WORK);
    let ends = AgentRequest::End { conversation: 1 };
    assert!(talk.all_requests().contains(&ends));
    talk.keys("c");
    assert_eq!(talk.started_with(), [(1, Some(PathBuf::from(WORK)))]);
}
