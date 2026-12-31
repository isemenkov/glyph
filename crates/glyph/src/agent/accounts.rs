//! The config folders Claude Code keeps its accounts in, and the account
//! last chosen in each project, a JSON object of folders in the state dir.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};

use glyph_config::AgentAccount;
use glyph_editor::{AgentAccounts, path_text};
use log::warn;

use super::records::Texts;
use crate::session::write_atomic;

pub(super) const VARIABLE: &str = "CLAUDE_CONFIG_DIR";
/// What Claude Code takes before the login of an account, in its order.
const LOGINS: [&str; 7] = [
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_API_KEY",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "ANTHROPIC_PROFILE",
];

/// The folders Claude Code uses when Glyph names none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ConfigFolders {
    /// The one Glyph's environment names.
    pub(super) named: Option<PathBuf>,
    /// The one without the variable.
    pub(super) default: Option<PathBuf>,
}

impl ConfigFolders {
    pub(crate) fn find(env: impl Fn(&str) -> Option<OsString>) -> Self {
        let set = |name| env(name).filter(|value| !value.is_empty());
        Self {
            named: set(VARIABLE).map(PathBuf::from),
            default: set("HOME").map(|home| PathBuf::from(home).join(".claude")),
        }
    }

    /// The one used when nothing is chosen.
    pub(super) fn own(&self) -> Option<&Path> {
        self.named.as_deref().or(self.default.as_deref())
    }

    /// The texts of the account in `folder`, or of the one used when
    /// nothing is chosen.
    pub(super) fn texts(&self, folder: Option<&Path>) -> Texts {
        Texts::in_folder(folder.or_else(|| self.own()))
    }

    /// Has `command` use the account in `folder`, or the one it takes by
    /// itself.
    pub(super) fn set(&self, command: &mut Command, folder: Option<&Path>) {
        if let Some(named) = &self.named {
            command.env(VARIABLE, named);
        }
        if let Some(folder) = folder {
            match self.variable(folder) {
                Some(value) => command.env(VARIABLE, value),
                None => command.env_remove(VARIABLE),
            };
        }
    }

    /// What the variable is to be for the account in `folder`. Claude Code
    /// keeps the state of its default folder in another file when the
    /// variable names that folder, and finds no login there.
    pub(super) fn variable<'a>(&self, folder: &'a Path) -> Option<&'a OsStr> {
        (self.default.as_deref() != Some(folder)).then_some(folder.as_os_str())
    }
}

/// The accounts `config.toml` names, as the editor takes them. Of two in
/// one folder, which only the home folder tells, the first stays.
pub(crate) fn accounts(
    named: &[AgentAccount],
    env: impl Fn(&str) -> Option<OsString>,
) -> AgentAccounts {
    let home = env("HOME").map(PathBuf::from);
    let folders = ConfigFolders::find(&env);
    let mut accounts: Vec<AgentAccount> = Vec::new();
    for account in named {
        let account = account.under(home.as_deref());
        if let Some(first) = accounts.iter().find(|a| a.folder == account.folder) {
            warn!(
                "the account {} is left out, {} has the same folder",
                account.name, first.name
            );
        } else {
            accounts.push(account);
        }
    }
    AgentAccounts {
        named: accounts,
        own: folders.own().map(Path::to_path_buf),
        default: folders.default,
        login: login(&env),
    }
}

/// The variable that decides which login is used.
fn login(env: impl Fn(&str) -> Option<OsString>) -> Option<&'static str> {
    LOGINS.into_iter().find(|name| {
        env(name).is_some_and(|value| {
            let off = name.starts_with("CLAUDE_CODE_USE_") && (value == "0" || value == "false");
            !value.is_empty() && !off
        })
    })
}

/// The account last chosen in each project.
#[derive(Debug, Clone, Default)]
pub(super) struct Chosen {
    file: Option<PathBuf>,
    /// Those chosen in this run, which count even when they cannot be
    /// written.
    latest: Arc<Mutex<BTreeMap<PathBuf, PathBuf>>>,
}

impl Chosen {
    pub(super) fn new(file: Option<PathBuf>) -> Self {
        Self {
            file,
            latest: Arc::default(),
        }
    }

    pub(super) fn last(&self, root: &Path) -> Result<Option<PathBuf>, String> {
        let latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(folder) = latest.get(root) {
            return Ok(Some(folder.clone()));
        }
        let Some(file) = &self.file else {
            return Ok(None);
        };
        read(file)?
            .get(&path_text::encode(root))
            .map(|folder| path_text::decode(folder.as_bytes()).map_err(|err| err.to_string()))
            .transpose()
    }

    pub(super) fn choose(&self, root: &Path, folder: &Path) -> Result<(), String> {
        let mut latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        latest.insert(root.to_path_buf(), folder.to_path_buf());
        let file = self
            .file
            .as_ref()
            .ok_or_else(|| "there is no state directory".to_owned())?;
        let mut chosen = read(file)?;
        let folder = path_text::encode(folder);
        let before = chosen.insert(path_text::encode(root), folder.clone());
        if before.as_ref() == Some(&folder) {
            return Ok(());
        }
        let bytes = serde_json::to_vec_pretty(&chosen).map_err(|err| err.to_string())?;
        write_atomic(file, &bytes).map_err(|err| format!("{}: {err}", file.display()))
    }
}

fn read(file: &Path) -> Result<BTreeMap<String, String>, String> {
    match fs::read(file) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|err| format!("{}: {err}", file.display()))
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(err) => Err(format!("{}: {err}", file.display())),
    }
}

/// Why the account in `folder` cannot be used, if so. Claude Code would
/// make a missing folder and ask for a login.
pub(super) fn is_there(folder: &Path) -> Result<(), String> {
    if folder.is_dir() {
        Ok(())
    } else {
        Err(format!(
            "the folder of the account does not exist: {}",
            folder.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    fn env<'a>(vars: &'a [(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        }
    }

    fn account(name: &str, folder: &str) -> AgentAccount {
        AgentAccount {
            name: name.to_owned(),
            folder: PathBuf::from(folder),
        }
    }

    #[test]
    fn the_accounts_get_full_folders_and_one_name_each() {
        let named = [
            account("personal", "~/.claude"),
            account("work", "/w/claude"),
            account("again", "/h/.claude"),
        ];
        assert_eq!(
            accounts(&named, env(&[("HOME", "/h"), (VARIABLE, "/w/claude")])),
            AgentAccounts {
                named: vec![
                    account("personal", "/h/.claude"),
                    account("work", "/w/claude")
                ],
                own: Some(PathBuf::from("/w/claude")),
                default: Some(PathBuf::from("/h/.claude")),
                login: None,
            }
        );
        let own = accounts(&[], env(&[("HOME", "/h"), (VARIABLE, "")])).own;
        assert_eq!(own, Some(PathBuf::from("/h/.claude")));
    }

    #[test]
    fn the_variable_that_decides_is_named() {
        for (vars, expected) in [
            (vec![], None),
            (vec![("ANTHROPIC_API_KEY", "")], None),
            (vec![("CLAUDE_CODE_USE_BEDROCK", "0")], None),
            (
                vec![("ANTHROPIC_API_KEY", "secret")],
                Some("ANTHROPIC_API_KEY"),
            ),
            (
                vec![
                    ("CLAUDE_CODE_OAUTH_TOKEN", "secret"),
                    ("ANTHROPIC_AUTH_TOKEN", "secret"),
                ],
                Some("ANTHROPIC_AUTH_TOKEN"),
            ),
            (
                vec![("CLAUDE_CODE_USE_VERTEX", "1")],
                Some("CLAUDE_CODE_USE_VERTEX"),
            ),
        ] {
            assert_eq!(login(env(&vars)), expected, "{vars:?}");
        }
    }

    #[test]
    fn the_choice_is_kept_for_its_project() {
        let dir = TestDir::new("accounts");
        let file = dir.path().join("state/agent-accounts.json");
        let (one, two) = (Path::new("/w/one"), Path::new("/w/t\u{e9}"));
        let chosen = Chosen::new(Some(file.clone()));
        assert_eq!(chosen.last(one), Ok(None));
        assert_eq!(chosen.choose(one, Path::new("/h/.claude")), Ok(()));
        assert_eq!(chosen.choose(two, Path::new("/h/.claude-2")), Ok(()));
        assert_eq!(chosen.choose(one, Path::new("/h/.claude-3")), Ok(()));
        for chosen in [chosen, Chosen::new(Some(file))] {
            assert_eq!(chosen.last(one), Ok(Some(PathBuf::from("/h/.claude-3"))));
            assert_eq!(chosen.last(two), Ok(Some(PathBuf::from("/h/.claude-2"))));
            assert_eq!(chosen.last(Path::new("/w")), Ok(None));
        }
    }

    #[test]
    fn a_choice_that_cannot_be_written_holds_for_the_run() {
        let dir = TestDir::new("accounts-broken");
        let file = dir.path().join("agent-accounts.json");
        fs::write(&file, "nonsense").unwrap_or_else(|err| panic!("{err}"));
        let root = Path::new("/w");
        for chosen in [Chosen::new(Some(file.clone())), Chosen::new(None)] {
            assert!(chosen.choose(root, Path::new("/a")).is_err());
            assert_eq!(chosen.last(root), Ok(Some(PathBuf::from("/a"))));
        }
        assert!(Chosen::new(Some(file.clone())).last(root).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap_or_default(), "nonsense");
    }
}
