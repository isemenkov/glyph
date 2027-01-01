//! Commands typed after a `/` at the start of the prompt: Glyph's own
//! `/clear`, which of the agent's there are, and what to say about those
//! that do not work here.

use std::path::Path;
use std::time::Instant;

use glyph_agent::SlashCommand;
use glyph_core::Selection;

use super::list::Checking;
use super::prompt::{Answer, answer_of};
use super::{AgentPart, Conversation, NAME, Process, State, conversation};
use crate::command::Context;
use crate::cursor;
use crate::document::DocumentId;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::input::KeyPress;
use crate::lsp::completion::{CompletionItem, Source};
use crate::mode::Mode;
use crate::popup::Doc;
use crate::prompt::{Prompt, PromptKind};

/// Those that begin a fresh conversation, the first one shown for all.
const CLEARS: [&str; 3] = ["clear", "new", "reset"];
const CLEAR_DOC: &str = "Go to a fresh conversation; this one closes, the list goes back to it.";
/// What the agent hides in its own menu starts with it.
const HIDDEN: &str = "__";
/// Ends the name of a command of an MCP server, and is typed too.
const MCP: &str = " (MCP)";
/// Those of Claude Code it does not name in its list, since they answer
/// only that they do not work here.
const UNLISTED: [&str; 43] = [
    "help",
    "status",
    "resume",
    "continue",
    "permissions",
    "allowed-tools",
    "plan",
    "login",
    "logout",
    "exit",
    "quit",
    "memory",
    "export",
    "rewind",
    "checkpoint",
    "undo",
    "tasks",
    "bashes",
    "hooks",
    "theme",
    "vim",
    "ide",
    "diff",
    "copy",
    "skills",
    "plugin",
    "bug",
    "feedback",
    "release-notes",
    "add-dir",
    "branch",
    "fork",
    "btw",
    "keybindings",
    "privacy-settings",
    "terminal-setup",
    "upgrade",
    "sandbox",
    "remote-control",
    "desktop",
    "mobile",
    "chrome",
    "install-github-app",
];
const UNAVAILABLE: &str = " isn't available in this environment.";

/// Why a text that starts with a command is not sent from the lines it
/// asks about.
pub(super) enum Withheld {
    /// It is one of Glyph's own, for the prompt.
    Own(String),
    Unknown(String),
}

/// What a conversation knows of commands.
#[derive(Debug, Default)]
pub(super) struct Slash {
    /// As the agent told them; `None` until it did.
    commands: Option<Vec<SlashCommand>>,
    /// The times they were asked for.
    pub(super) asked: u64,
    /// The version of the prompt that was not sent since it starts with no
    /// command.
    doubted: Option<u64>,
}

impl Slash {
    /// Whether the command `name` is one of the user, the project or a
    /// plugin.
    fn is_theirs(&self, name: &str) -> bool {
        let mut named = self
            .commands
            .iter()
            .flatten()
            .filter(|command| command.name == name)
            .peekable();
        named.peek().is_some() && named.all(|command| !command.builtin)
    }

    /// Whether `/name` runs nothing, as far as is known.
    fn is_unknown(&self, name: &str) -> bool {
        let known = |command: &SlashCommand| {
            command.name == name || command.aliases.iter().any(|alias| alias == name)
        };
        self.commands
            .as_ref()
            .is_some_and(|commands| !commands.iter().any(known))
            && !CLEARS.contains(&name)
            && !UNLISTED.contains(&name)
    }

    /// The rows of the menu, in the agent's order.
    fn items(&self) -> Vec<CompletionItem> {
        let own = |name: &str, aliases: &[&str]| SlashCommand {
            name: name.to_owned(),
            description: CLEAR_DOC.to_owned(),
            short: CLEAR_DOC.to_owned(),
            takes: None,
            aliases: aliases.iter().map(|&alias| alias.to_owned()).collect(),
            builtin: true,
        };
        let Some(commands) = &self.commands else {
            return CLEARS.iter().map(|name| item(&own(name, &[]))).collect();
        };
        let clear = own(CLEARS[0], &CLEARS[1..]);
        let mut rows: Vec<&SlashCommand> = Vec::new();
        if !commands.iter().any(|command| command.name == CLEARS[0]) {
            rows.push(&clear);
        }
        for command in commands {
            let twice = !command.builtin
                && commands
                    .iter()
                    .any(|other| other.builtin && other.name == command.name);
            if command.builtin && command.name == CLEARS[0] {
                rows.push(&clear);
            } else if !(twice || command.builtin && command.name.starts_with(HIDDEN)) {
                rows.push(command);
            }
        }
        rows.into_iter().map(item).collect()
    }
}

fn item(command: &SlashCommand) -> CompletionItem {
    let mut about = conversation::plain(&command.description);
    if let Some(takes) = &command.takes {
        about = format!("{about}\n\nTakes {}", conversation::one_line(takes));
    }
    if !command.aliases.is_empty() {
        about = format!("{about}\n\nAlso /{}", command.aliases.join(", /"));
    }
    CompletionItem {
        source: Source::Command,
        label: command.name.clone(),
        detail: Some(conversation::one_line(&command.short)),
        documentation: Some(Doc {
            markdown: false,
            text: about.trim_start().to_owned(),
        }),
        filter_text: Some(format!("{} {}", command.name, command.aliases.join(" "))),
        insert_text: command
            .takes
            .is_some()
            .then(|| format!("{} ", command.name)),
        ..CompletionItem::default()
    }
}

/// The command `text` starts with and what comes after it; `None` when it
/// starts with none, or with a path.
fn command_of(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix('/')?;
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let end = match rest[end..].strip_prefix(MCP) {
        Some(more) if more.is_empty() || more.starts_with(char::is_whitespace) => end + MCP.len(),
        _ => end,
    };
    let (name, more) = rest.split_at(end);
    (!name.is_empty() && !name.contains('/')).then(|| (name, more.trim()))
}

pub(super) fn clear(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    ctx.editor_mut().follow_agent_focus();
    ctx.editor_mut().clear_agent(now)
}

pub(super) fn commands(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    let editor = ctx.editor_mut();
    editor.follow_agent_focus();
    if !editor.agent_takes_prompts() {
        return Ok(());
    }
    let id = editor.agents.current();
    editor.go_to_agent(id);
    editor.set_mode(Mode::Insert);
    if editor.agent_prompt_is_blank() {
        editor.replace_agent_prompt("/", now)?;
    } else {
        editor.go_to_end_of_command();
    }
    if editor.command_word_here().is_some() {
        editor.offer_commands();
    } else {
        editor.set_message("the prompt has a text already, a command starts an empty one");
    }
    Ok(())
}

impl Conversation {
    /// Whether nothing was said in it yet.
    pub(super) const fn is_unused(&self) -> bool {
        self.first.is_none() && self.session.is_none()
    }

    /// The question to ask before it closes for a fresh one, when that stops
    /// work or loses its text for good.
    fn lost_by_closing(&self) -> Option<String> {
        let tasks = self.progress.running_tasks().len();
        Some(if self.plans.waits.is_some() {
            format!("a plan by {NAME} waits for you here, drop it and close?")
        } else if !self.questions.is_empty() {
            format!("{NAME} waits for your answer here, stop it and close?")
        } else if matches!(self.state, State::Working | State::Stopping) {
            format!("{NAME} still works here, stop it and close?")
        } else if tasks > 0 {
            format!("{NAME} still runs {tasks} in the background here, stop that and close?")
        } else if self.session.is_none() {
            format!("{NAME} Code has not kept this conversation, close it for good?")
        } else {
            return None;
        })
    }
}

impl Editor {
    /// Does what `text`, about to be sent from the focused prompt, asks of
    /// Glyph itself, or says why it is not sent; false when it is to be sent.
    pub(super) fn takes_slash_command(
        &mut self,
        text: &str,
        now: Instant,
    ) -> Result<bool, EditorError> {
        let Some((name, more)) = command_of(text) else {
            return Ok(false);
        };
        let Some(open) = &self.agents.open else {
            return Ok(false);
        };
        if CLEARS.contains(&name) && !open.slash.is_theirs(name) {
            if more.is_empty() {
                let unused = open.is_unused();
                self.window.popups.close_completion();
                if unused {
                    self.replace_agent_prompt("", now)?;
                }
                self.clear_agent(now)?;
            } else {
                self.set_message(format!("/{name} takes no text after it, nothing was sent"));
            }
            return Ok(true);
        }
        // To a plan it is said as what to change, and runs nothing.
        if open.plans.waits.is_some() || !open.slash.is_unknown(name) {
            return Ok(false);
        }
        let version = self.focused_document().version();
        let Some(open) = &mut self.agents.open else {
            return Ok(false);
        };
        if open.slash.doubted.replace(version) == Some(version) {
            return Ok(false);
        }
        self.set_message(format!(
            "no command /{}, ret again sends it as text",
            conversation::name_of(name, 40)
        ));
        Ok(true)
    }

    /// Whether `text`, for the conversation or a new one, starts with a
    /// command that does nothing there.
    pub(super) fn withheld_command(
        &self,
        conversation: Option<u64>,
        text: &str,
    ) -> Option<Withheld> {
        let (name, _) = command_of(text)?;
        let slash = conversation
            .and_then(|id| self.agents.all().find(|open| open.id == id))
            .map(|open| &open.slash);
        let shown = conversation::name_of(name, 40);
        if CLEARS.contains(&name) && !slash.is_some_and(|slash| slash.is_theirs(name)) {
            Some(Withheld::Own(shown))
        } else if slash.is_some_and(|slash| slash.is_unknown(name)) {
            Some(Withheld::Unknown(shown))
        } else {
            None
        }
    }

    /// Goes to a fresh conversation in place of the current one, which
    /// closes; asks first when that stops work or loses the text.
    fn clear_agent(&mut self, now: Instant) -> Result<(), EditorError> {
        let Some(open) = &self.agents.open else {
            self.set_message("no conversation is open, agent_new starts one");
            return Ok(());
        };
        if open.state == State::Untrusted {
            self.set_message("answer first whether to start the agent here");
            return Ok(());
        }
        if open.is_unused() {
            self.set_message("this conversation is empty already");
            return Ok(());
        }
        let conversation = open.id;
        let lost = open.lost_by_closing();
        self.room_for_agent()?;
        let Some(lost) = lost else {
            return self.begin_afresh(now);
        };
        let kind = PromptKind::AgentClear { conversation };
        self.open_prompt(Prompt::new(kind, format!("{lost} y yes, n no ")));
        Ok(())
    }

    /// `y` closes the conversation for a fresh one, `n` and `esc` keep it;
    /// other keys do nothing.
    pub(crate) fn agent_clear_key(
        &mut self,
        press: &KeyPress,
        conversation: u64,
        now: Instant,
    ) -> Result<(), EditorError> {
        let Some(answer) = answer_of(press) else {
            return Ok(());
        };
        self.window.prompt = None;
        if answer == Answer::Yes && self.agents.take_up(conversation) {
            self.begin_afresh(now)
        } else {
            Ok(())
        }
    }

    /// Shows a fresh conversation in place of the current one and then
    /// closes that. Its mode, the files not sent and a draft go along.
    fn begin_afresh(&mut self, now: Instant) -> Result<(), EditorError> {
        self.room_for_agent()?;
        let Some(open) = &self.agents.open else {
            return Ok(());
        };
        let (old, document, mode) = (open.id, open.document, open.modes.chosen());
        let kept = open.session.is_some();
        let draft = self
            .documents
            .get(&open.prompt)
            .map_or_default(|doc| doc.rope.to_string());
        let checking = Checking {
            root: open.root.clone(),
            resumes: None,
            account: open.account.clone(),
            asks_account: false,
            talk: None,
            window: None,
        };
        let fresh = self
            .agents
            .all()
            .find(|other| {
                other.is_unused()
                    && other.state == State::Ready
                    && other.root == checking.root
                    && other.account == checking.account
                    && other.files.is_empty()
                    && self
                        .documents
                        .get(&other.prompt)
                        .is_some_and(|doc| doc.rope.chars().all(char::is_whitespace))
            })
            .map(|other| other.id);
        if let Some(id) = fresh {
            self.go_to_agent(id);
        } else {
            self.new_agent(checking);
            self.agent_is_trusted();
        }
        self.agents.move_files(old);
        self.begin_agent_mode(mode);
        let typed = command_of(draft.trim_end());
        let is_clear = typed.is_some_and(|(name, more)| CLEARS.contains(&name) && more.is_empty());
        if !is_clear && !draft.trim().is_empty() {
            self.replace_agent_prompt(&draft, now)?;
            self.settle_view(self.window.focused);
        }
        self.close_buffer_of(document, true)?;
        self.set_message(if kept {
            "a fresh conversation, agent_list goes back to the one before"
        } else {
            "a fresh conversation, the one before is closed"
        });
        Ok(())
    }

    /// The agent forgot the conversation. Glyph does not: the agent ends,
    /// and the next one goes on with what the user sees.
    pub(super) fn agent_forgot(&mut self) {
        let Some(open) = &self.agents.open else {
            return;
        };
        let (id, runs) = (open.id, open.process != Process::None);
        let again = if open.session.is_some() {
            "goes on with this conversation"
        } else {
            "starts it again"
        };
        self.agent_over(
            State::Ready,
            format!("**{NAME} left this conversation for a new one. Your next prompt {again}.**"),
        );
        if runs {
            self.end_agent(id);
        }
    }

    /// Asks the agent that starts which commands there are.
    pub(super) fn ask_commands(&mut self) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        open.slash.asked += 1;
        let (id, message) = (
            open.id,
            glyph_agent::commands(&open.slash.asked.to_string()),
        );
        self.ask_agent(id, message);
    }

    /// The agent said which commands there are.
    pub(super) fn agent_commands(&mut self, commands: Vec<SlashCommand>) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        if commands.is_empty() {
            return;
        }
        open.slash.commands = Some(commands);
        let prompt = open.prompt;
        self.in_every_window(|editor| editor.commands_came(prompt));
    }

    /// Below the answer that a command does not work here, what does the
    /// same in Glyph.
    pub(super) fn say_other_way(&mut self, answer: &str) {
        let Some(name) = answer
            .trim()
            .strip_prefix('/')
            .and_then(|answer| answer.strip_suffix(UNAVAILABLE))
        else {
            return;
        };
        let way = match name {
            "plan" => "S-tab in the prompt goes to the mode plan.".to_owned(),
            "resume" => "agent_list goes on with an earlier conversation.".to_owned(),
            "exit" | "quit" => "To leave the conversation, close it, as with :bc.".to_owned(),
            "login" | "logout" | "permissions" | "memory" | "hooks" => {
                let account = self
                    .agents
                    .open
                    .as_ref()
                    .and_then(|open| open.account.as_deref());
                format!(
                    "For /{name}, run this in a terminal:\n\n    {}",
                    self.in_terminal(account)
                )
            }
            _ => return,
        };
        self.say(way);
    }

    /// Where the word of the command starts that the cursor of the focused
    /// prompt is in: after the `/` its text starts with. A second `/` in the
    /// word makes it a path.
    pub(crate) fn command_word_here(&self) -> Option<usize> {
        let doc = self.focused_document();
        if self.window.mode != Mode::Insert || !matches!(doc.agent, Some(AgentPart::Prompt(_))) {
            return None;
        }
        let text = doc.rope.slice(..);
        if text.get_char(0) != Some('/') {
            return None;
        }
        let pos = cursor::cursor_position(text, self.focused_view().selection().primary());
        let mut end = 1;
        for c in text.chars_at(1).take_while(|c| !c.is_whitespace()) {
            if c == '/' {
                return None;
            }
            end += 1;
        }
        (1..=end).contains(&pos).then_some(1)
    }

    /// Puts the cursor after the command when the prompt holds nothing else,
    /// where more of it is typed.
    fn go_to_end_of_command(&mut self) {
        let doc = self.focused_document();
        let text = doc.rope.to_string();
        if text.starts_with('/') && !text.contains(char::is_whitespace) {
            self.put_cursor(self.window.focused, Selection::point(text.chars().count()));
        }
    }

    /// The commands for the menu of the focused prompt.
    pub(crate) fn slash_items(&self) -> Vec<CompletionItem> {
        self.agent_of_prompt(self.focused_view().document)
            .map_or_default(|open| open.slash.items())
    }

    /// Whether the prompt starts with a whole command.
    pub(crate) fn starts_with_command(&self) -> bool {
        let text = self.focused_document().rope.to_string();
        let open = self.agent_of_prompt(self.focused_view().document);
        command_of(&text).is_some_and(|(name, _)| {
            open.is_some_and(|open| open.slash.commands.is_some() && !open.slash.is_unknown(name))
        })
    }

    fn agent_of_prompt(&self, prompt: DocumentId) -> Option<&Conversation> {
        self.agents.all().find(|open| open.prompt == prompt)
    }

    /// Starts the agent of the focused prompt when nobody knows yet which
    /// commands it has.
    pub(crate) fn start_for_commands(&mut self) {
        self.follow_agent_focus();
        let prompt = self.focused_view().document;
        let now = self.agents.clock;
        let Some(open) = self.agents.open.as_mut().filter(|open| {
            open.prompt == prompt
                && open.state == State::Ready
                && open.process == Process::None
                && open.slash.commands.is_none()
                && open.resumes.is_none()
                && !open.lost
        }) else {
            return;
        };
        open.seen = open.seen.max(now);
        self.start_agent();
    }

    /// The conversation without a prompt yet uses another account; an agent
    /// that runs for its commands ends.
    pub(super) fn change_account(&mut self, folder: &Path) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        if open.account.as_deref() == Some(folder) {
            return;
        }
        open.account = Some(folder.to_path_buf());
        open.slash.commands = None;
        if open.process != Process::None {
            let id = open.id;
            self.agent_process_gone();
            self.usage_agent_gone();
            self.end_agent(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_the_first_word_without_a_second_slash() {
        for (text, command) in [
            ("/clear", Some(("clear", ""))),
            ("/clear  \n", Some(("clear", ""))),
            ("/ops:go to it", Some(("ops:go", "to it"))),
            ("/a\nb", Some(("a", "b"))),
            ("/s:p (MCP)", Some(("s:p (MCP)", ""))),
            ("/s:p (MCP) x", Some(("s:p (MCP)", "x"))),
            ("/s:p (MCP)x", Some(("s:p", "(MCP)x"))),
            ("/", None),
            ("/ clear", None),
            (" /clear", None),
            ("/home/me", None),
            ("//", None),
            ("clear", None),
            ("", None),
        ] {
            assert_eq!(command_of(text), command, "{text:?}");
        }
    }
}
