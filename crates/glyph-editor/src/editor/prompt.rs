use std::collections::VecDeque;
use std::time::Instant;

use glyph_config::{
    Experiments, Key, KeyCode, Modifiers, Setting, SettingValues, setting, settings,
};

use super::input::command_on;
use super::{Editor, PasteInto};
use crate::command::{Context, Invocation, Registry};
use crate::edit::surround;
use crate::error::EditorError;
use crate::input::{KeyPress, Named, has_command_modifier, printable, register_named};
use crate::picker::PickerKind;
use crate::prompt::{Prompt, PromptKind, TagAction};
use crate::register::{CLIPBOARD, SelectionTarget};
use crate::request::{Request, SessionRequest, UiRequest};
use crate::typed;
use crate::window::WindowState;

/// What the argument of a `:set` line can be, listed above the prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choices {
    /// What the setting whose value is typed is for.
    pub about: Option<&'static str>,
    pub rows: Vec<Choice>,
    /// The row `tab` put in the line.
    pub selected: Option<usize>,
}

/// A setting with what it is for, or a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub name: String,
    pub about: Option<&'static str>,
}

impl Editor {
    /// The settings, or the values of the one typed, that go on from what
    /// the `:set` line holds; `None` on any other line or without any.
    #[must_use]
    pub fn choices(&self) -> Option<Choices> {
        let prompt = self.prompt()?;
        if *prompt.kind() != PromptKind::Command {
            return None;
        }
        let input = prompt.input();
        let (at, candidates) = argument_completion(input)?;
        let about = match candidates {
            Candidates::Themes => return None,
            Candidates::Settings => None,
            Candidates::Values(setting) => Some(setting.about),
        };
        let (names, selected) = if let Some((matches, shown)) = prompt.completing() {
            (matches.to_vec(), shown)
        } else {
            let typed = input.get(at..)?;
            let mut names: Vec<String> = candidates
                .names(self.settings.theme_names())
                .into_iter()
                .filter(|name| name.starts_with(typed))
                .map(str::to_owned)
                .collect();
            names.sort_unstable();
            (names, None)
        };
        if names.is_empty() && about.is_none() {
            return None;
        }
        let rows = names
            .into_iter()
            .map(|name| Choice {
                about: match candidates {
                    Candidates::Settings => setting(&name).map(|setting| setting.about),
                    Candidates::Themes | Candidates::Values(_) => None,
                },
                name,
            })
            .collect();
        Some(Choices {
            about,
            rows,
            selected,
        })
    }

    /// The status message, shown until the next key.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.window.message.as_deref()
    }

    pub fn set_message(&mut self, message: impl Into<String>) {
        self.window.message = Some(message.into());
        self.window.message_of_server = false;
    }

    pub(crate) fn clear_message(&mut self) {
        self.window.message = None;
    }

    /// The line being read in the minibuffer, if any.
    #[must_use]
    pub const fn prompt(&self) -> Option<&Prompt> {
        self.window.prompt.as_ref()
    }

    /// Replaces any open prompt or picker; clears the message and the
    /// pending keys.
    pub(crate) fn open_prompt(&mut self, prompt: Prompt) {
        self.displace_question();
        self.end_preview();
        let accounts = self
            .window
            .picker
            .take()
            .is_some_and(|picker| *picker.kind() == PickerKind::AgentAccount);
        if accounts {
            self.accounts_closed();
        }
        self.close_explorer_for_overlay();
        self.window.prompt = Some(prompt);
        self.window.message = None;
        self.window.pending.clear();
    }

    /// A pattern prompt closed this way puts the selection back.
    pub fn close_prompt(&mut self) {
        self.window.prompt = None;
        self.end_preview();
        self.open_offer();
    }

    /// Accepted `:` lines of this session, oldest first.
    pub fn history(&self) -> impl Iterator<Item = &str> {
        self.histories.commands().iter().map(String::as_str)
    }

    /// Runs a `:` line: `name[!] [argument]`, the name a typed command or
    /// alias, or a registered command given no `!` and no argument. A
    /// blank line does nothing.
    ///
    /// # Errors
    ///
    /// `UnknownCommand`, `NoArgument`, `MissingArgument`, or the command's
    /// own error.
    pub fn run_typed(&mut self, line: &str, now: Instant) -> Result<(), EditorError> {
        let Some(line) = typed::parse(line) else {
            return Ok(());
        };
        if let Some(command) = typed::find(line.name) {
            if !self.command_on(command.name) {
                let experiment = self
                    .settings
                    .experiments()
                    .of_command(command.name)
                    .unwrap_or("");
                return Err(EditorError::ExperimentOff(experiment.to_owned()));
            }
            typed::check(command, line)?;
            let result = (command.run)(&mut Context::new(self, None, Invocation::new(now)), line);
            return self.after_command(result);
        }
        if self.registry.get(line.name).is_none() || line.bang {
            let bang = if line.bang { "!" } else { "" };
            return Err(EditorError::UnknownCommand(format!("{}{bang}", line.name)));
        }
        if line.argument.is_some() {
            return Err(EditorError::NoArgument(line.name.to_owned()));
        }
        self.run(line.name, Invocation::new(now))
    }

    /// Quits at once with nothing modified; otherwise asks first.
    pub(crate) fn ask_quit(&mut self) {
        let modified = self.modified_documents();
        let Some(&first) = modified.first() else {
            self.request(Request::Ui(UiRequest::Quit { force: false }));
            return;
        };
        let unsavable = modified.iter().find_map(|&id| {
            let doc = &self.documents[&id];
            match (doc.read_only(), doc.path()) {
                (Some(why), _) => Some((doc.name(), why.reason())),
                (None, None) => Some((doc.name(), "no file")),
                (None, Some(_)) => None,
            }
        });
        let (save, question) = if let Some((name, why)) = unsavable {
            (
                false,
                format!("{name} cannot be saved ({why}). Quit without saving? n/esc"),
            )
        } else {
            let name = self.documents[&first].name();
            let names = match modified.len() {
                1 => name,
                n => format!("{name} and {} more", n - 1),
            };
            (true, format!("{names} unsaved. Save all and quit? y/n"))
        };
        self.open_prompt(Prompt::new(PromptKind::Quit { save }, question));
    }

    /// A key while a prompt of `kind` is open.
    pub(super) fn open_prompt_key(
        &mut self,
        kind: &PromptKind,
        press: &KeyPress,
        now: Instant,
    ) -> Result<(), EditorError> {
        if kind.takes_text()
            && let Some(result) = self.prompt_paste_key(press)
        {
            return result;
        }
        match kind {
            PromptKind::Command
            | PromptKind::Search(_)
            | PromptKind::Shell(_)
            | PromptKind::SurroundTag(_)
            | PromptKind::Rename
            | PromptKind::ReplaceFiles
            | PromptKind::Branch
            | PromptKind::BranchRename { .. }
            | PromptKind::Stash { .. }
            | PromptKind::SshTarget
            | PromptKind::AgentRefusal { .. }
            | PromptKind::AgentAnswer { .. } => self.line_key(press, now),
            PromptKind::Quit { save } => self.quit_key(press, *save),
            PromptKind::Recover => {
                self.recover_key(press);
                Ok(())
            }
            PromptKind::FileQuestion => {
                self.file_question_key(press);
                Ok(())
            }
            PromptKind::GitAbort => {
                self.window.prompt = None;
                self.answer_git_abort(yes_key(press));
                Ok(())
            }
            PromptKind::GitDetach { root, id } => {
                let (root, id) = (root.clone(), id.clone());
                self.window.prompt = None;
                self.answer_git_detach(yes_key(press), root, id);
                Ok(())
            }
            PromptKind::GitReword { repo, id } => {
                let (repo, id) = (repo.clone(), id.clone());
                self.window.prompt = None;
                self.answer_git_reword(yes_key(press), repo, id);
                Ok(())
            }
            PromptKind::StashDrop { root, id } => {
                let (root, id) = (root.clone(), id.clone());
                self.window.prompt = None;
                self.answer_stash_drop(yes_key(press), root, id);
                Ok(())
            }
            PromptKind::BranchDelete {
                root,
                name,
                unmerged,
            } => {
                let (root, name, unmerged) = (root.clone(), name.clone(), unmerged.clone());
                self.window.prompt = None;
                self.answer_branch_delete(yes_key(press), root, name, unmerged);
                Ok(())
            }
            PromptKind::AgentTrust => {
                self.agent_trust_key(press, now);
                Ok(())
            }
            PromptKind::AgentClear { conversation } => {
                self.agent_clear_key(press, *conversation, now)
            }
            PromptKind::AgentTaskStop { .. } | PromptKind::AgentStop { .. } => {
                self.window.prompt = None;
                self.answer_stop(kind, yes_key(press));
                Ok(())
            }
            PromptKind::AgentQuestion { id, since } => {
                self.agent_question_key(press, id, *since, now);
                Ok(())
            }
            PromptKind::AgentRules { id, since } => {
                self.agent_rules_key(press, id, *since, now);
                Ok(())
            }
            PromptKind::AgentFile { question, since } => {
                self.agent_file_key(press, *question, *since, now);
                Ok(())
            }
            PromptKind::AgentComment { dropping, .. } => self
                .comment_box_key(press, *dropping)
                .unwrap_or_else(|| self.line_key(press, now)),
            PromptKind::AgentTalk { talk } => self
                .talk_box_key(press, *talk, now)
                .unwrap_or_else(|| self.line_key(press, now)),
            PromptKind::AgentTalkTrust { talk, since } => {
                self.talk_trust_key(press, *talk, *since, now);
                Ok(())
            }
            PromptKind::Answer | PromptKind::Secret => {
                self.question_key(press);
                Ok(())
            }
        }
    }

    /// A key in the `:` line or a pattern prompt; a pattern prompt shows
    /// what its new input selects.
    fn line_key(&mut self, press: &KeyPress, now: Instant) -> Result<(), EditorError> {
        let typed = self
            .window
            .prompt
            .as_ref()
            .map(|prompt| prompt.input().to_owned());
        let result = self.line_edit(press, now);
        self.after_line_edit(typed.as_deref());
        result
    }

    pub(super) fn after_line_edit(&mut self, typed: Option<&str>) {
        let Some(prompt) = &self.window.prompt else {
            return;
        };
        if let PromptKind::Search(kind) = *prompt.kind()
            && typed != Some(prompt.input())
        {
            self.preview_search(kind);
        }
    }

    fn line_edit(&mut self, press: &KeyPress, now: Instant) -> Result<(), EditorError> {
        if let Some(result) = self.prompt_key(press.key, now) {
            return result;
        }
        if let Some(target) = self.search_label_of(press) {
            let line = self
                .window
                .prompt
                .as_ref()
                .map_or_default(|prompt| prompt.input().to_owned());
            return self.accept_search_label(&line, target, now);
        }
        if !has_command_modifier(press.key)
            && let Some(text) = printable(press.text.as_deref())
        {
            if let Some(prompt) = &mut self.window.prompt {
                prompt.insert(text);
            }
            return Ok(());
        }
        match press.fallback {
            Some(fallback) => self.prompt_key(fallback, now).unwrap_or(Ok(())),
            None => Ok(()),
        }
    }

    /// The paste keys of a text prompt: `C-v` / `C-V` paste the system
    /// clipboard, `C-r` then a name inserts that register; `None` for
    /// other keys. After `C-r` the next key is always taken: one naming
    /// no register drops the `C-r`, an error for a character.
    fn prompt_paste_key(&mut self, press: &KeyPress) -> Option<Result<(), EditorError>> {
        let prompt = self.window.prompt.as_mut()?;
        if prompt.naming_register() {
            prompt.set_naming_register(false);
            return Some(match register_named(press) {
                Named::Register(name) => self.paste_into_prompt(name),
                Named::Unknown(c) => Err(EditorError::UnknownRegister(c)),
                Named::Nothing => Ok(()),
            });
        }
        for key in std::iter::once(press.key).chain(press.fallback) {
            if key.mods != Modifiers::CTRL {
                continue;
            }
            match key.code {
                KeyCode::Char('v' | 'V') => return Some(self.paste_into_prompt(CLIPBOARD)),
                KeyCode::Char('r') => {
                    prompt.set_naming_register(true);
                    return Some(Ok(()));
                }
                _ => {}
            }
        }
        None
    }

    /// Register `name`'s values, joined with spaces, into the open
    /// prompt. A system register Glyph does not hold is asked for and
    /// waited for.
    fn paste_into_prompt(&mut self, name: char) -> Result<(), EditorError> {
        let Some(id) = self.window.prompt.as_ref().map(Prompt::id) else {
            return Ok(());
        };
        if let Some(target) = SelectionTarget::of_register(name) {
            if self.histories.registers().available() && !self.histories.registers().owns(target) {
                self.start_paste(target, PasteInto::Prompt(id));
                return Ok(());
            }
            self.tell_unavailable();
        }
        let values = self
            .histories
            .registers()
            .get(name)
            .ok_or(EditorError::EmptyRegister(name))?;
        let mut joined = String::new();
        for (idx, value) in values.iter().enumerate() {
            if idx > 0 {
                joined.push(' ');
            }
            joined.extend(value.chunks());
        }
        self.insert_into_prompt(id, &joined);
        crate::line::wipe(joined);
        Ok(())
    }

    /// `text` as one line at the cursor of prompt `id`, if it is open; a
    /// pattern prompt previews the new pattern.
    pub(super) fn insert_into_prompt(&mut self, id: u64, text: &str) {
        let Some(prompt) = self
            .window
            .prompt
            .as_mut()
            .filter(|prompt| prompt.id() == id)
        else {
            return;
        };
        let typed =
            matches!(prompt.kind(), PromptKind::Search(_)).then(|| prompt.input().to_owned());
        prompt.insert_pasted(text);
        if typed.is_some() {
            self.after_line_edit(typed.as_deref());
        }
    }

    /// `None` when `key` is not a prompt key.
    fn prompt_key(&mut self, key: Key, now: Instant) -> Option<Result<(), EditorError>> {
        let own_history = self.ssh_prompt_history();
        let Self {
            window:
                WindowState {
                    prompt: Some(prompt),
                    ..
                },
            histories,
            registry,
            settings,
            ..
        } = self
        else {
            return None;
        };
        let kind = prompt.kind().clone();
        let search = matches!(kind, PromptKind::Search(_));
        let shell = matches!(kind, PromptKind::Shell(_));
        let ssh = kind == PromptKind::SshTarget;
        let history: &VecDeque<String> = match &own_history {
            Some(own) => own,
            None if search => histories.searches(),
            None if shell => histories.shell(),
            None => histories.commands(),
        };
        let unlisted = matches!(
            kind,
            PromptKind::SurroundTag(_)
                | PromptKind::Rename
                | PromptKind::ReplaceFiles
                | PromptKind::Branch
                | PromptKind::BranchRename { .. }
                | PromptKind::Stash { .. }
                | PromptKind::AgentRefusal { .. }
                | PromptKind::AgentAnswer { .. }
                | PromptKind::AgentComment { .. }
                | PromptKind::AgentTalk { .. }
        );
        let ctrl = key.mods == Modifiers::CTRL;
        let plain = key.mods.is_empty();
        match key.code {
            KeyCode::Enter if plain => {
                let line = prompt.input().to_owned();
                self.window.prompt = None;
                return Some(self.accept_line(&kind, &line, now));
            }
            KeyCode::Esc if plain => self.window.prompt = None,
            KeyCode::Char('c') if ctrl => self.window.prompt = None,
            KeyCode::Backspace if plain && prompt.input().is_empty() => self.window.prompt = None,
            KeyCode::Backspace if plain => prompt.backspace(),
            KeyCode::Delete if plain => prompt.delete(),
            KeyCode::Left if plain => prompt.left(),
            KeyCode::Right if plain => prompt.right(),
            KeyCode::Home if plain => prompt.home(),
            KeyCode::Char('a') if ctrl => prompt.home(),
            KeyCode::End if plain => prompt.end(),
            KeyCode::Char('e') if ctrl => prompt.end(),
            KeyCode::Char('u') if ctrl => prompt.clear_to_start(),
            KeyCode::Char('w') if ctrl => prompt.delete_word_back(),
            KeyCode::Char('u')
                if key.mods == Modifiers::ALT && matches!(kind, PromptKind::Stash { .. }) =>
            {
                self.toggle_stash_untracked();
            }
            KeyCode::Tab if ssh && (plain || key.mods == Modifiers::SHIFT) => {
                self.complete_ssh_host(!plain);
            }
            KeyCode::Up | KeyCode::Down | KeyCode::Tab if unlisted => {}
            KeyCode::Up if plain => prompt.browse(history, true),
            KeyCode::Down if plain => prompt.browse(history, false),
            KeyCode::Tab if search || shell || ssh => {}
            KeyCode::Tab if plain || key.mods == Modifiers::SHIFT => {
                complete_prompt(
                    prompt,
                    registry,
                    settings.experiments(),
                    settings.theme_names(),
                    !plain,
                );
            }
            _ => return None,
        }
        if self.window.prompt.is_none() {
            self.end_preview();
            if kind == PromptKind::ReplaceFiles {
                self.forget_replacement();
            }
            if let PromptKind::BranchRename { .. } = kind {
                self.reopen_branches();
            }
        }
        Some(Ok(()))
    }

    /// `ret` on `line` in a prompt of `kind`, closed already.
    fn accept_line(
        &mut self,
        kind: &PromptKind,
        line: &str,
        now: Instant,
    ) -> Result<(), EditorError> {
        match kind {
            PromptKind::Rename => self.accept_rename(line),
            PromptKind::ReplaceFiles => self.accept_replacement(line),
            PromptKind::Branch => self.accept_branch_name(line),
            PromptKind::BranchRename { root, from } => {
                self.accept_branch_rename(root.clone(), from, line);
            }
            PromptKind::Stash { untracked } => self.accept_stash_message(line, *untracked),
            PromptKind::SshTarget => self.accept_ssh_target(line),
            PromptKind::AgentRefusal { id } => self.accept_agent_refusal(id, line, now),
            PromptKind::AgentAnswer { id } => self.accept_agent_answer(id, line, now),
            PromptKind::SurroundTag(action) => return self.accept_tag(*action, line, now),
            PromptKind::Search(kind) => {
                self.histories.remember_search(line);
                return self.accept_search(*kind, line, now);
            }
            PromptKind::Shell(action) => {
                self.histories.remember_shell(line);
                self.run_shell(*action, line);
            }
            PromptKind::Command
            | PromptKind::Quit { .. }
            | PromptKind::Recover
            | PromptKind::FileQuestion
            | PromptKind::GitAbort
            | PromptKind::GitDetach { .. }
            | PromptKind::GitReword { .. }
            | PromptKind::StashDrop { .. }
            | PromptKind::BranchDelete { .. }
            | PromptKind::AgentTrust
            | PromptKind::AgentClear { .. }
            | PromptKind::AgentTaskStop { .. }
            | PromptKind::AgentStop { .. }
            | PromptKind::AgentQuestion { .. }
            | PromptKind::AgentRules { .. }
            | PromptKind::AgentFile { .. }
            | PromptKind::AgentComment { .. }
            | PromptKind::AgentTalk { .. }
            | PromptKind::AgentTalkTrust { .. }
            | PromptKind::Answer
            | PromptKind::Secret => {
                self.histories.remember_command(line);
                return self.run_typed(line, now);
            }
        }
        Ok(())
    }

    /// The tag prompt's line: the surround edit made with it, as a
    /// command run.
    fn accept_tag(
        &mut self,
        action: TagAction,
        line: &str,
        now: Instant,
    ) -> Result<(), EditorError> {
        let result = surround::tag_entered(
            &mut Context::new(self, None, Invocation::new(now)),
            action,
            line,
        );
        self.after_command(result)
    }

    #[allow(clippy::unnecessary_wraps)]
    fn quit_key(&mut self, press: &KeyPress, save: bool) -> Result<(), EditorError> {
        let answer = |key: Key| match key.code {
            KeyCode::Char('y') if key.mods.is_empty() && save => Some(true),
            KeyCode::Char('n') if key.mods.is_empty() => Some(false),
            _ => None,
        };
        let cancel = |key: Key| {
            (key.code == KeyCode::Esc && key.mods.is_empty())
                || (key.code == KeyCode::Char('c') && key.mods == Modifiers::CTRL)
        };
        let keys = std::iter::once(press.key).chain(press.fallback);
        for key in keys {
            if cancel(key) {
                self.window.prompt = None;
                return Ok(());
            }
            if let Some(yes) = answer(key) {
                self.window.prompt = None;
                if yes {
                    let now = Instant::now();
                    for document in self.modified_documents() {
                        self.save_document(document, None, false, now)?;
                    }
                }
                self.quit_after_saves(!yes);
                return Ok(());
            }
        }
        Ok(())
    }

    /// `y` answers yes; any other key but a lone modifier no.
    fn file_question_key(&mut self, press: &KeyPress) {
        self.window.prompt = None;
        self.answer_file_question(yes_key(press));
    }

    fn recover_key(&mut self, press: &KeyPress) {
        for key in std::iter::once(press.key).chain(press.fallback) {
            let plain = key.mods.is_empty();
            match key.code {
                KeyCode::Char('y') if plain => {
                    self.window.prompt = None;
                    self.request(Request::Session(SessionRequest::Recover { restore: true }));
                }
                KeyCode::Char('n') if plain => {
                    self.window.prompt = None;
                    self.request(Request::Session(SessionRequest::Recover { restore: false }));
                }
                KeyCode::Esc if plain => self.window.prompt = None,
                KeyCode::Char('c') if key.mods == Modifiers::CTRL => self.window.prompt = None,
                _ => continue,
            }
            return;
        }
    }
}

/// `tab` on the `:` line: an argument from what completes it, else a
/// command name.
fn complete_prompt(
    prompt: &mut Prompt,
    registry: &Registry,
    experiments: &Experiments,
    theme_names: &[String],
    back: bool,
) {
    if let Some((at, candidates)) = argument_completion(prompt.input()) {
        let names = candidates.names(theme_names);
        prompt.complete_after(at, names.into_iter(), back);
        return;
    }
    let names = typed::typed_commands()
        .iter()
        .map(|command| command.name)
        .filter(|name| command_on(experiments, name))
        .chain(
            registry
                .iter()
                .map(|command| command.name)
                .filter(|name| command_on(experiments, name)),
        );
    prompt.complete(names, back);
}

/// What completes the word at the end of a `:` line.
#[derive(Debug, Clone, Copy)]
enum Candidates {
    Themes,
    Settings,
    Values(&'static Setting),
}

impl Candidates {
    fn names(self, themes: &[String]) -> Vec<&str> {
        let themes = || themes.iter().map(String::as_str).collect();
        match self {
            Self::Themes => themes(),
            Self::Settings => settings().iter().map(|s| s.key.as_str()).collect(),
            Self::Values(setting) => match setting.values {
                SettingValues::Switch => vec!["false", "true"],
                SettingValues::Words(words) => words.to_vec(),
                SettingValues::Theme => themes(),
                SettingValues::Number
                | SettingValues::Text
                | SettingValues::Color
                | SettingValues::List => Vec::new(),
            },
        }
    }
}

/// Where the completed argument of a `:` line starts and what completes
/// it, once the name of a command with completed arguments and a space
/// are typed. After a setting and a space it is the setting's value; a
/// `set!` line takes none.
fn argument_completion(input: &str) -> Option<(usize, Candidates)> {
    let start = input.len() - input.trim_start().len();
    let (word, rest) = input[start..].split_once(' ')?;
    let (name, bang) = word
        .strip_suffix('!')
        .map_or((word, false), |name| (name, true));
    let command = typed::find(name).filter(|command| command.bang || !bang)?;
    let argument = rest.trim_start_matches(' ');
    let at = input.len() - argument.len();
    let candidates = match command.completes? {
        typed::Completes::Themes => Candidates::Themes,
        typed::Completes::Settings => match argument.split_once(' ') {
            None => Candidates::Settings,
            Some(_) if bang => return None,
            Some((key, value)) => {
                let value = value.trim_start_matches(' ');
                let setting = setting(key)?;
                return Some((input.len() - value.len(), Candidates::Values(setting)));
            }
        },
    };
    Some((at, candidates))
}

/// Whether `press` is a plain `y`.
fn yes_key(press: &KeyPress) -> bool {
    std::iter::once(press.key)
        .chain(press.fallback)
        .any(|key| key.code == KeyCode::Char('y') && key.mods.is_empty())
}
