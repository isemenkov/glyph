//! What is kept of a conversation in the folder of its states, the texts
//! Claude Code keeps, which are only read, and the list made of both.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use glyph_agent::{History, Past};
use glyph_editor::{Found, Resumed, SavedConversation};
use log::warn;
use serde::{Deserialize, Serialize};

use crate::git::snapshot::{self, Store};

const VERSION: u32 = 1;
/// Items of an earlier conversation shown at most, the last ones.
const SHOWN: usize = 2000;
/// Conversations begun in a terminal listed at most, the newest ones.
const LISTED: usize = 200;
/// Bytes read of a text to find its first prompt.
const HEAD: u64 = 4 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Kept {
    version: u32,
    #[serde(with = "glyph_editor::path_text::serde")]
    root: PathBuf,
    conversation: SavedConversation,
}

#[derive(Deserialize)]
struct Version {
    version: u32,
}

fn parse(record: &[u8]) -> Result<Kept, String> {
    let of = serde_json::from_slice::<Version>(record).map_err(|err| err.to_string())?;
    if of.version != VERSION {
        return Err(format!("it is of version {}", of.version));
    }
    serde_json::from_slice(record).map_err(|err| err.to_string())
}

/// The folder of one conversation, and what is to be written there.
#[derive(Debug, Clone)]
pub(super) struct Records {
    pub(super) store: Store,
    latest: Arc<Mutex<Option<Kept>>>,
}

impl Records {
    pub(super) fn new(store: Store) -> Self {
        Self {
            store,
            latest: Arc::default(),
        }
    }

    /// Notes what `write` is to write.
    pub(super) fn note(&self, root: PathBuf, conversation: SavedConversation) {
        let mut latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        *latest = Some(Kept {
            version: VERSION,
            root,
            conversation,
        });
    }

    /// Writes what was noted last, if it is not yet.
    pub(super) fn write(&self) -> Result<(), String> {
        let mut latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(kept) = &*latest else {
            return Ok(());
        };
        let record = serde_json::to_vec(kept).map_err(|err| err.to_string())?;
        self.store.keep(&record)?;
        *latest = None;
        Ok(())
    }

    /// What there is of the conversation; its folder, if it has one, is
    /// held from now on.
    pub(super) fn resume(
        &self,
        texts: &Texts,
        root: &Path,
        session: &str,
        kept: Option<&str>,
    ) -> Result<Resumed, String> {
        let review = match kept {
            Some(name) => {
                let kept = parse(&self.store.reopen(name)?)?;
                Some(kept.conversation.review)
            }
            None => None,
        };
        let Some(file) = texts.file(root, session) else {
            return Ok(Resumed {
                review,
                ..Resumed::default()
            });
        };
        let (past, cut) = match read_past(&file) {
            Ok(past) => past,
            Err(err) => {
                warn!("cannot read {}: {err}", file.display());
                (Vec::new(), false)
            }
        };
        Ok(Resumed {
            review,
            past: Some(past),
            cut,
        })
    }
}

fn read_past(file: &Path) -> std::io::Result<(Vec<Past>, bool)> {
    let mut history = History::new();
    let mut past = Vec::new();
    for line in BufReader::new(File::open(file)?).split(b'\n') {
        past.extend(history.line(&line?));
    }
    let cut = past.len().saturating_sub(SHOWN);
    past.drain(..cut);
    Ok((past, cut > 0))
}

/// The folder in which Claude Code keeps the texts of its conversations, a
/// folder for each project and a file for each conversation. None of it is
/// documented.
#[derive(Debug, Clone, Default)]
pub(crate) struct Texts(Option<PathBuf>);

impl Texts {
    pub(super) fn find() -> Self {
        let config = std::env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".claude")));
        Self(config.map(|config| config.join("projects")))
    }

    #[cfg(test)]
    pub(super) const fn at(folder: PathBuf) -> Self {
        Self(Some(folder))
    }

    /// The folders that may hold those of the project at `root`.
    fn folders(&self, root: &Path) -> BTreeSet<PathBuf> {
        let real = fs::canonicalize(root).ok();
        let roots = real.as_deref().into_iter().chain([root]);
        self.0
            .iter()
            .flat_map(|texts| {
                roots
                    .clone()
                    .map(|root| texts.join(folder_name(&root.to_string_lossy())))
            })
            .collect()
    }

    /// The file of `session`, in the folder of the project or, as when that
    /// is named otherwise, in any.
    fn file(&self, root: &Path, session: &str) -> Option<PathBuf> {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
        if session.starts_with('-') || !session.chars().all(plain) {
            return None;
        }
        let name = format!("{session}.jsonl");
        let own = self.folders(root).into_iter().map(|dir| dir.join(&name));
        own.into_iter().find(|file| file.is_file()).or_else(|| {
            fs::read_dir(self.0.as_ref()?)
                .ok()?
                .flatten()
                .map(|dir| dir.path().join(&name))
                .find(|file| file.is_file())
        })
    }

    /// The conversations begun in the terminal at `root`, but for `known`.
    fn begun_in_terminal(&self, root: &Path, known: &BTreeSet<String>) -> Vec<Found> {
        let mut files: Vec<(i64, String, PathBuf)> = self
            .folders(root)
            .iter()
            .filter_map(|dir| fs::read_dir(dir).ok())
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let session = path.file_stem()?.to_str()?.to_owned();
                let used = seconds(entry.metadata().ok()?.modified().ok()?);
                let text = path.extension().is_some_and(|kind| kind == "jsonl");
                (text && !known.contains(&session)).then_some((used, session, path))
            })
            .collect();
        files.sort_unstable_by(|a, b| b.cmp(a));
        files
            .into_iter()
            .filter_map(|(used, session, path)| {
                Some(Found {
                    session,
                    first: first_prompt(&path, root)?,
                    used,
                    edited: None,
                    kept: None,
                    resumable: true,
                })
            })
            .take(LISTED)
            .collect()
    }
}

/// How Claude Code names the folder of a project.
fn folder_name(root: &str) -> String {
    root.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// The first prompt of a conversation begun in the terminal at `root`.
fn first_prompt(file: &Path, root: &Path) -> Option<String> {
    let mut history = History::new();
    let head = std::io::Read::take(File::open(file).ok()?, HEAD);
    for line in BufReader::new(head).split(b'\n') {
        let past = history.line(&line.ok()?);
        if let Some(folder) = history.folder()
            && !(history.in_terminal() && is_same(Path::new(folder), root))
        {
            return None;
        }
        let prompt = past.into_iter().find_map(|past| match past {
            Past::Prompt(text) => Some(text),
            _ => None,
        });
        if prompt.is_some() {
            return prompt;
        }
    }
    None
}

fn is_same(folder: &Path, root: &Path) -> bool {
    folder == root || fs::canonicalize(root).is_ok_and(|root| root == folder)
}

fn seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_secs()).ok())
        .unwrap_or_default()
}

/// The earlier conversations in `root`, those Glyph kept something of and
/// those begun in a terminal, newest first.
pub(super) fn list(kept: Option<&Path>, texts: &Texts, root: &Path) -> Vec<Found> {
    let mut found: Vec<Found> = kept
        .map_or_default(snapshot::kept)
        .into_iter()
        .filter_map(|(name, record)| {
            let kept = parse(&record)
                .map_err(|err| warn!("the conversation kept in {name} is left alone: {err}"))
                .ok()?;
            let conversation = kept.conversation;
            (kept.root == root).then(|| Found {
                edited: Some(conversation.review.edited()),
                resumable: texts.file(root, &conversation.session).is_some(),
                session: conversation.session,
                first: conversation.first,
                used: conversation.used,
                kept: Some(name),
            })
        })
        .collect();
    found.sort_by_key(|found| Reverse(found.used));
    let mut known = BTreeSet::new();
    found.retain(|found| known.insert(found.session.clone()));
    found.extend(texts.begun_in_terminal(root, &known));
    found.sort_by_key(|found| Reverse(found.used));
    found
}
