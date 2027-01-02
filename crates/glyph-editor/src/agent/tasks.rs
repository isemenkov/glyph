//! The list of what the agent runs in the background, and stopping one of
//! it.

use std::time::Instant;

use glyph_core::Selection;

use super::conversation::Key;
use super::progress::{RunningTask, clock};
use super::{Conversation, NAME};
use crate::command::Context;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::mode::Mode;
use crate::picker::{ActionId, Cell, CellStyle, Item, Items, Picker, PickerKind, Target};
use crate::prompt::{Prompt, PromptKind};
use crate::view::ViewId;

/// Before the number and the task in the id of a request to stop one.
pub(super) const TASK_ID: &str = "glyph-task-";

/// The tasks of a conversation as last shown, each with what it is for and
/// its time.
pub(super) type ListedTasks = (u64, Vec<(String, String, String)>);

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn list(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.editor_mut().list_agent_tasks();
    Ok(())
}

impl Editor {
    pub(crate) fn list_agent_tasks(&mut self) {
        self.follow_agent_focus();
        let Some(open) = &self.agents.open else {
            self.set_message("no conversation is open");
            return;
        };
        if open.progress.running_tasks().is_empty() {
            self.set_message(format!("{NAME} runs nothing in the background"));
            return;
        }
        let conversation = open.id;
        let items = self.agent_task_items(conversation);
        self.place_picker(|id| {
            Picker::new(id, PickerKind::AgentTasks { conversation }, items, false)
        });
    }

    pub(super) fn conversation(&self, id: u64) -> Option<&Conversation> {
        self.agents.all().find(|open| open.id == id)
    }

    fn running_task(&self, conversation: u64, task: &str) -> Option<RunningTask> {
        let running = self.conversation(conversation)?.progress.running_tasks();
        running.into_iter().find(|running| running.id == task)
    }

    fn listed_tasks(&self, conversation: u64) -> Vec<(String, String, String)> {
        let running = self
            .conversation(conversation)
            .map_or_default(|open| open.progress.running_tasks());
        let took = |since: Instant| {
            let now = self.agents.clock.unwrap_or(since);
            clock(now.saturating_duration_since(since))
        };
        running
            .into_iter()
            .map(|task| (task.id, task.what, took(task.since)))
            .collect()
    }

    /// The oldest first.
    pub(crate) fn agent_task_items(&self, conversation: u64) -> Items {
        let listed = self.listed_tasks(conversation).into_iter();
        listed
            .map(|(id, what, took)| {
                Item::new(
                    [Cell::matched(what), Cell::styled(took, CellStyle::Dim)],
                    Target::AgentTask(id),
                )
            })
            .collect()
    }

    /// The conversations whose tasks a window lists.
    fn tasks_shown(&self) -> Vec<u64> {
        let kinds = self
            .all_windows()
            .filter_map(|window| window.picker.as_ref().map(Picker::kind));
        let mut shown: Vec<u64> = kinds
            .filter_map(|kind| match kind {
                PickerKind::AgentTasks { conversation } => Some(*conversation),
                _ => None,
            })
            .collect();
        shown.sort_unstable();
        shown.dedup();
        shown
    }

    pub(super) fn tasks_as_shown(&self) -> Vec<ListedTasks> {
        let shown = self.tasks_shown().into_iter();
        shown.map(|id| (id, self.listed_tasks(id))).collect()
    }

    /// Builds the rows of the open lists again when one of them changed.
    pub(super) fn refresh_agent_tasks(&mut self) {
        let listed = self.tasks_as_shown();
        if listed == self.agents.listed_tasks {
            return;
        }
        self.agents.listed_tasks = listed;
        self.in_every_window(|editor| {
            let lists = editor
                .window
                .picker
                .as_ref()
                .is_some_and(|picker| matches!(picker.kind(), PickerKind::AgentTasks { .. }));
            if lists {
                editor.rebuild_picker();
            }
        });
    }

    /// When a time in the open lists changes next.
    pub(super) fn tasks_second(&self, now: Instant) -> Option<Instant> {
        let shown = self.tasks_shown().into_iter();
        shown
            .filter_map(|id| self.conversation(id))
            .flat_map(|open| open.progress.running_tasks())
            .map(|task| task.next_second(now))
            .min()
    }

    /// A row of the list chosen with `action`: goes to it in the
    /// conversation, or asks whether to stop it.
    pub(crate) fn agent_task_chosen(
        &mut self,
        conversation: u64,
        targets: &[Target],
        action: ActionId,
    ) {
        let Some(Target::AgentTask(task)) = targets.first() else {
            return;
        };
        let Some(running) = self.running_task(conversation, task) else {
            return;
        };
        self.close_picker();
        if action == ActionId::StopTask {
            let question = format!("stop {}? y yes, n no ", running.what);
            let kind = PromptKind::AgentTaskStop {
                conversation,
                task: running.id,
            };
            self.open_prompt(Prompt::new(kind, question));
        } else {
            self.go_to_agent_task(conversation, running.call);
        }
    }

    fn go_to_agent_task(&mut self, conversation: u64, call: Option<String>) {
        self.go_to_agent(conversation);
        let open = self.agents.open.as_ref();
        let view = open.and_then(|open| self.view_here(open.document));
        self.show_agent_task(view, call);
    }

    /// Goes to the row of `call` of the current conversation in `view`.
    pub(super) fn show_agent_task(&mut self, view: Option<ViewId>, call: Option<String>) {
        let row = self.agents.open.as_ref().and_then(|open| {
            let place = open.transcript.place(&Key::Call(call?))?;
            Some((view?, place.start))
        });
        let Some((view, start)) = row else {
            self.set_message("the conversation has no row for it");
            return;
        };
        self.set_mode(Mode::Normal);
        self.focus(view).ok();
        self.put_cursor(view, Selection::point(start));
        self.conversation_placed(view);
    }

    /// The answer to the question `kind` whether to stop something.
    pub(crate) fn answer_stop(&mut self, kind: &PromptKind, yes: bool) {
        match kind {
            PromptKind::AgentTaskStop { conversation, task } => {
                self.answer_agent_task_stop(yes, *conversation, task);
            }
            PromptKind::AgentStop {
                editor,
                conversation,
            } => self.answer_agent_stop(yes, editor.as_deref(), *conversation),
            _ => {}
        }
    }

    /// Asks the agent to stop the task when it still runs; its row says so
    /// once the agent does.
    fn answer_agent_task_stop(&mut self, yes: bool, conversation: u64, task: &str) {
        if !yes {
            return;
        }
        if self.running_task(conversation, task).is_none() {
            self.set_message("it has ended already");
            return;
        }
        self.in_conversation(conversation, |editor| {
            if let Some(open) = &mut editor.agents.open {
                open.stops += 1;
                let id = format!("{TASK_ID}{}-{task}", open.stops);
                editor.tell_agent(glyph_agent::stop_task(&id, task));
            }
        });
    }

    /// The agent refused to stop the task `asked` names, by its id after
    /// `TASK_ID`.
    pub(super) fn agent_task_not_stopped(&mut self, asked: &str, error: &str) {
        let task = asked.split_once('-').map_or(asked, |(_, task)| task);
        let what = self
            .running_task(self.agents.current(), task)
            .map_or_else(|| "the task".to_owned(), |task| task.what);
        self.set_message(format!("{what} was not stopped: {error}"));
    }
}
