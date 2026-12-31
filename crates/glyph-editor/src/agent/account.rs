//! The accounts of the agent the user named: which one a conversation
//! uses, choosing it, and what is said about them.

use std::path::{Path, PathBuf};

use glyph_config::AgentAccount;

use super::{EXPERIMENT, NAME, conversation};
use crate::command::Context;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::picker::{Cell, CellStyle, Item, Items, Picker, PickerKind, Target};
use crate::request::{AgentRequest, Request};

/// Chars of an account's name that are shown.
const NAME_CHARS: usize = 24;
const NO_PROJECT: &str = "open a project first, the agent works in its folder";

/// The accounts the agent can be used with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentAccounts {
    /// Those the user named, in their order.
    pub named: Vec<AgentAccount>,
    /// The folder of the account the agent takes when it is told none.
    pub own: Option<PathBuf>,
    /// The folder the agent uses without being told so.
    pub default: Option<PathBuf>,
    /// The variable in the environment that goes before the login of any
    /// account.
    pub login: Option<&'static str>,
}

impl AgentAccounts {
    fn of(&self, folder: &Path) -> Option<&AgentAccount> {
        self.named.iter().find(|account| account.folder == folder)
    }

    pub(super) const fn several(&self) -> bool {
        self.named.len() > 1
    }

    /// The one to take without asking: the only one named.
    pub(super) fn only(&self) -> Option<PathBuf> {
        match self.named.as_slice() {
            [account] => Some(account.folder.clone()),
            _ => None,
        }
    }

    pub(super) fn folders(&self) -> Vec<PathBuf> {
        self.named
            .iter()
            .map(|account| account.folder.clone())
            .collect()
    }
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn choose(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().list_accounts();
    Ok(())
}

/// The folder as a shell reads it, `~` kept when nothing in it needs
/// quotes.
fn in_shell(label: &str, folder: &Path) -> String {
    let plain = |text: &str| {
        text.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
    };
    if plain(label.strip_prefix('~').unwrap_or(label)) {
        return label.to_owned();
    }
    let full = folder.to_string_lossy().replace('\'', "'\\''");
    format!("'{full}'")
}

impl Editor {
    /// The accounts new conversations can use; open ones keep theirs.
    pub fn set_agent_accounts(&mut self, accounts: AgentAccounts) {
        self.agents.accounts = accounts;
    }

    /// The name of the account in `folder`, or of the one the agent takes
    /// when it is told none; the folder for one without a name.
    pub(super) fn account_name(&self, folder: Option<&Path>) -> Option<String> {
        let accounts = &self.agents.accounts;
        let folder = folder.or(accounts.own.as_deref())?;
        let name = accounts.of(folder).map_or_else(
            || self.root_label(folder),
            |account| account.name.trim().to_owned(),
        );
        Some(conversation::name_of(&name, NAME_CHARS))
    }

    /// The same where it tells conversations apart: with several accounts,
    /// or for one that is not the account named.
    pub(super) fn account_shown(&self, folder: Option<&Path>) -> Option<String> {
        let accounts = &self.agents.accounts;
        let usual = folder.is_none_or(|folder| {
            accounts.of(folder).is_some()
                || accounts.named.is_empty() && accounts.own.as_deref() == Some(folder)
        });
        if !accounts.several() && usual {
            return None;
        }
        self.account_name(folder)
    }

    /// What to do when the agent of the current conversation is not signed
    /// in.
    pub(super) fn sign_in_text(&self) -> String {
        let account = self
            .agents
            .open
            .as_ref()
            .and_then(|open| open.account.as_deref());
        let Some(folder) = account else {
            return format!(
                "**{NAME} is not signed in: sign in by running claude in a terminal.**"
            );
        };
        let name = self.account_name(Some(folder)).unwrap_or_default();
        format!(
            "**{NAME} is not signed in to the account {name}: sign in by running this in a \
             terminal.**\n\n    {}",
            self.sign_in_command(Some(folder))
        )
    }

    /// What signs in to the account in `folder` in a terminal.
    pub(super) fn sign_in_command(&self, folder: Option<&Path>) -> String {
        format!("{} auth login", self.in_terminal(folder))
    }

    /// What runs the agent with the account in `folder` in a terminal.
    pub(super) fn in_terminal(&self, folder: Option<&Path>) -> String {
        let accounts = &self.agents.accounts;
        let Some(folder) = folder.filter(|folder| {
            accounts.of(folder).is_some() || accounts.own.as_deref() != Some(folder)
        }) else {
            return "claude".to_owned();
        };
        let variable = if self.agents.accounts.default.as_deref() == Some(folder) {
            "env -u CLAUDE_CONFIG_DIR".to_owned()
        } else {
            let folder = in_shell(&self.root_label(folder), folder);
            format!("CLAUDE_CONFIG_DIR={folder}")
        };
        format!("{variable} claude")
    }

    /// Says once in the conversation that a variable decides which login is
    /// used, when that could be another than the account shown.
    pub(super) fn say_login_variable(&mut self) {
        let accounts = &self.agents.accounts;
        let Some(variable) = accounts.login.filter(|_| accounts.several()) else {
            return;
        };
        let Some(open) = &mut self.agents.open else {
            return;
        };
        if std::mem::replace(&mut open.told_login, true) {
            return;
        }
        self.say(format!(
            "**{variable} is set in Glyph's environment: {NAME} uses it, not the login of the \
             account shown.**"
        ));
    }

    /// The account for the conversation about to open, when it is not
    /// known: the one last chosen in the project, else the user is asked.
    pub fn agent_account(&mut self, root: &Path, last: Option<&Path>) {
        let accounts = &self.agents.accounts;
        let account = if accounts.several() {
            last.filter(|folder| accounts.of(folder).is_some())
                .map(Path::to_path_buf)
        } else {
            accounts.only()
        };
        let asks = accounts.several() && account.is_none();
        let Some(checking) = self
            .agents
            .checking
            .as_mut()
            .filter(|checking| checking.asks_account && checking.root == root)
        else {
            return;
        };
        if asks {
            let open = self.all_windows().any(|window| {
                let picker = window.picker.as_ref();
                picker.is_some_and(|picker| *picker.kind() == PickerKind::AgentAccount)
            });
            if !open {
                self.open_accounts();
            }
            return;
        }
        checking.account = account;
        checking.asks_account = false;
        self.ask_trusted(root.to_path_buf());
    }

    fn list_accounts(&mut self) {
        if self.agents.accounts.named.is_empty() {
            self.set_message(format!(
                "no accounts are named, add them under [{}] in config.toml",
                glyph_config::AGENT_ACCOUNTS
            ));
        } else if self.project_root().as_os_str().is_empty() {
            self.set_message(NO_PROJECT);
        } else {
            self.open_accounts();
        }
    }

    fn open_accounts(&mut self) {
        let used = self.agents.open.as_ref().and_then(|open| {
            let own = self.agents.accounts.own.as_ref();
            open.account.as_ref().or(own)
        });
        let items: Items = self
            .agents
            .accounts
            .named
            .iter()
            .map(|account| {
                let folder = conversation::one_line(&self.root_label(&account.folder));
                let mark = if used == Some(&account.folder) {
                    "in use"
                } else {
                    ""
                };
                Item::new(
                    [
                        Cell::matched(account.name.trim()),
                        Cell::styled(folder, CellStyle::Dim),
                        Cell::styled(mark, CellStyle::Dim),
                    ],
                    Target::AgentAccount(account.folder.clone()),
                )
            })
            .collect();
        self.place_picker(|id| Picker::new(id, PickerKind::AgentAccount, items, false));
    }

    /// `ret` in that list: the account is used once its folder is found.
    pub(crate) fn choose_account(&mut self, folder: PathBuf) {
        let root = self.project_root().to_path_buf();
        self.agents.choosing = Some(folder.clone());
        self.close_picker();
        self.requests
            .push(Request::Agent(AgentRequest::UseAccount { root, folder }));
    }

    /// The list closed: without a choice the conversation about to open
    /// does not.
    pub(crate) fn accounts_closed(&mut self) {
        if self.agents.choosing.is_none() {
            self.drop_agent_check(|checking| checking.asks_account);
        }
    }

    /// The answer to `AgentRequest::UseAccount`: why the account in
    /// `folder` cannot be used, if so.
    pub fn agent_account_found(&mut self, folder: &Path, found: Result<(), String>) {
        if self
            .agents
            .choosing
            .take_if(|choosing| choosing == folder)
            .is_none()
            || !self.experiment(EXPERIMENT)
        {
            return;
        }
        if let Err(message) = found {
            self.drop_agent_check(|checking| checking.asks_account);
            self.set_message(message);
            return;
        }
        let account = Some(folder.to_path_buf());
        if let Some(checking) = self
            .agents
            .checking
            .as_mut()
            .filter(|checking| checking.asks_account)
        {
            checking.account = account;
            checking.asks_account = false;
            let root = checking.root.clone();
            self.ask_trusted(root);
        } else if let Some(id) = self.agents.unused() {
            self.go_to_agent(id);
            self.change_account(folder);
            let name = self.account_name(Some(folder)).unwrap_or_default();
            self.set_message(format!("this conversation uses the account {name}"));
        } else if let Err(err) = self.check_agent(None, account) {
            self.set_message(err.to_string());
        }
    }

    /// Gives up the conversation about to open if it is one `of` picks, and
    /// the files that wait for it.
    fn drop_agent_check(&mut self, of: impl Fn(&super::Checking) -> bool) {
        if self
            .agents
            .checking
            .take_if(|checking| of(checking))
            .is_some()
        {
            self.agents.forget_unplaced_files();
        }
    }
}

impl super::Agents {
    /// The conversation without a prompt yet.
    pub(super) fn unused(&self) -> Option<u64> {
        self.all().find(|open| open.is_unused()).map(|open| open.id)
    }
}
