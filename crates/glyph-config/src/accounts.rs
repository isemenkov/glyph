use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use toml::Spanned;

use crate::error::{ConfigError, Location, line_of};

/// The table of `config.toml` that names the accounts.
pub const AGENT_ACCOUNTS: &str = "agent-accounts";

/// An account of the coding agent: the name the user gave it and the folder
/// the agent keeps it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentAccount {
    pub name: String,
    /// Absolute, or under `~` as written.
    pub folder: PathBuf,
}

impl AgentAccount {
    /// With `~` replaced by `home`.
    #[must_use]
    pub fn under(&self, home: Option<&Path>) -> Self {
        let folder = match (self.folder.strip_prefix("~"), home) {
            (Ok(rest), Some(home)) => home.join(rest).components().collect(),
            _ => self.folder.clone(),
        };
        Self {
            name: self.name.clone(),
            folder,
        }
    }
}

/// The `[agent-accounts]` table: a folder for each name.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(transparent)]
pub struct UserAgentAccounts(BTreeMap<String, Spanned<String>>);

impl UserAgentAccounts {
    /// The accounts in the file's order.
    #[must_use]
    pub fn get(&self) -> Vec<AgentAccount> {
        self.in_order()
            .into_iter()
            .map(|(name, folder)| AgentAccount {
                name: name.to_owned(),
                folder: PathBuf::from(folder.get_ref()),
            })
            .collect()
    }

    fn in_order(&self) -> Vec<(&str, &Spanned<String>)> {
        let mut accounts: Vec<_> = self
            .0
            .iter()
            .map(|(name, folder)| (name.as_str(), folder))
            .collect();
        accounts.sort_by_key(|(_, folder)| folder.span().start);
        accounts
    }

    /// The first account that cannot be used, with its line.
    pub(crate) fn check(&self, source: &str, file: &Path) -> Result<(), ConfigError> {
        let accounts = self.in_order();
        for (n, (name, folder)) in accounts.iter().enumerate() {
            let path = Path::new(folder.get_ref());
            let twin = accounts[..n]
                .iter()
                .find(|(_, other)| Path::new(other.get_ref()) == path);
            let why = if name.trim().is_empty() {
                "an account needs a name".to_owned()
            } else if name.chars().any(char::is_control) {
                "the name of an account cannot have control characters".to_owned()
            } else if !path.is_absolute() && !path.starts_with("~") {
                format!(
                    "{:?} is not a full path, start it with / or ~/",
                    folder.get_ref()
                )
            } else if let Some((other, _)) = twin {
                format!("the account {other} has the same folder")
            } else {
                continue;
            };
            let at = Location {
                file: Arc::from(file),
                line: line_of(source, folder.span().start),
            };
            return Err(ConfigError::at(
                &at,
                format!("{AGENT_ACCOUNTS}.{}: {why}", name.escape_debug()),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, UserConfig};

    fn accounts(source: &str) -> Result<Vec<(String, PathBuf)>, String> {
        UserConfig::parse(source, Path::new("c"))
            .map(|(user, _)| {
                user.apply(&Config::defaults())
                    .agent_accounts
                    .into_iter()
                    .map(|account| (account.name, account.folder))
                    .collect()
            })
            .map_err(|error| error.to_string())
    }

    fn account(name: &str, folder: &str) -> (String, PathBuf) {
        (name.to_owned(), PathBuf::from(folder))
    }

    #[test]
    fn accounts_keep_the_order_of_the_file() {
        let table = "[agent-accounts]\nwork = \"~/.claude-2\"\n\"at home\" = \"/h/.claude\"\n";
        let expected = vec![
            account("work", "~/.claude-2"),
            account("at home", "/h/.claude"),
        ];
        assert_eq!(accounts(table), Ok(expected.clone()));
        let inline = "agent-accounts = { work = \"~/.claude-2\", \"at home\" = \"/h/.claude\" }\n";
        assert_eq!(accounts(inline), Ok(expected));
    }

    #[test]
    fn without_the_table_there_are_none() {
        assert_eq!(accounts(""), Ok(Vec::new()));
        assert_eq!(accounts("[agent-accounts]\n"), Ok(Vec::new()));
    }

    #[test]
    fn an_account_that_cannot_be_used_is_an_error_with_its_line() {
        for (lines, error) in [
            (
                "\"\" = \"/a\"",
                "c:2: agent-accounts.: an account needs a name",
            ),
            (
                "\" \" = \"/a\"",
                "c:2: agent-accounts. : an account needs a name",
            ),
            (
                "\"a\\nb\" = \"/a\"",
                "c:2: agent-accounts.a\\nb: the name of an account cannot have control characters",
            ),
            (
                "b = \"/b\"\na = \".claude\"",
                "c:3: agent-accounts.a: \".claude\" is not a full path, start it with / or ~/",
            ),
            (
                "a = \"~else/.claude\"",
                "c:2: agent-accounts.a: \"~else/.claude\" is not a full path, start it with / or ~/",
            ),
            (
                "a = \"\"",
                "c:2: agent-accounts.a: \"\" is not a full path, start it with / or ~/",
            ),
            (
                "b = \"~/.claude\"\na = \"~/.claude/\"",
                "c:3: agent-accounts.a: the account b has the same folder",
            ),
        ] {
            assert_eq!(
                accounts(&format!("[agent-accounts]\n{lines}\n")),
                Err(error.to_owned()),
                "{lines}"
            );
        }
        assert!(accounts("[agent-accounts]\na = 1\n").is_err());
        assert!(accounts("agent-accounts = \"/a\"\n").is_err());
    }

    #[test]
    fn the_home_folder_takes_the_place_of_the_tilde() {
        let under = |folder: &str, home: Option<&str>| {
            let account = AgentAccount {
                name: "a".to_owned(),
                folder: PathBuf::from(folder),
            };
            account.under(home.map(Path::new)).folder
        };
        assert_eq!(under("~/.claude", Some("/h")), Path::new("/h/.claude"));
        assert_eq!(under("~", Some("/h")).as_os_str(), "/h");
        assert_eq!(under("/x/~", Some("/h")), Path::new("/x/~"));
        assert_eq!(under("~/.claude", None), Path::new("~/.claude"));
    }
}
