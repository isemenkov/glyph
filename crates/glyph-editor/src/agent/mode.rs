//! What the agent may do without asking: the modes `S-tab` goes through,
//! when each is told to the agent, and what is said about them.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use glyph_agent::Mode as AgentMode;

use super::{Conversation, MODE_ID, NAME, Process, State, conversation};
use crate::command::Context;
use crate::editor::Editor;
use crate::error::EditorError;
use crate::picker::{Cell, CellStyle, Item, Items, Picker, PickerKind, Target};

/// In the order `S-tab` goes through them.
const CYCLE: [AgentMode; 4] = [
    AgentMode::Ask,
    AgentMode::Edit,
    AgentMode::Auto,
    AgentMode::Plan,
];
/// The one a conversation begins in.
const FIRST: AgentMode = AgentMode::Auto;
/// How long no `S-tab` came before a mode that acts unasked is told, so
/// that none holds on the way to another.
const PASSING: Duration = Duration::from_secs(1);

/// The mode of a conversation.
#[derive(Debug)]
pub(super) struct Modes {
    /// The one the user chose, or the agent went to by itself.
    chosen: AgentMode,
    /// The one the agent is in, as far as it said.
    holds: AgentMode,
    /// Those told without an answer yet, in order.
    told: VecDeque<AgentMode>,
    /// Those told so far, which numbers them.
    count: u64,
    /// When the one chosen is told, if it waits.
    due: Option<Instant>,
    /// Those the agent refused since it started; `S-tab` leaves them out.
    refused: Vec<AgentMode>,
    /// The one the conversation named last, or began in without a word;
    /// `None` until the agent started.
    said: Option<AgentMode>,
}

impl Default for Modes {
    fn default() -> Self {
        Self {
            chosen: FIRST,
            holds: AgentMode::Ask,
            told: VecDeque::new(),
            count: 0,
            due: None,
            refused: Vec::new(),
            said: None,
        }
    }
}

impl Modes {
    /// The one after the mode chosen; `manual` after one the user cannot
    /// choose.
    fn next(&self) -> AgentMode {
        let after = CYCLE
            .iter()
            .position(|mode| *mode == self.chosen)
            .map_or(0, |n| n + 1);
        CYCLE
            .into_iter()
            .skip(after)
            .chain(CYCLE)
            .find(|mode| !self.refused.contains(mode))
            .unwrap_or(AgentMode::Ask)
    }

    pub(super) fn chosen(&self) -> AgentMode {
        self.chosen.clone()
    }

    pub(super) fn next_name(&self) -> String {
        name(&self.next())
    }
}

impl Conversation {
    /// The mode chosen, with `…` until the agent took it.
    pub(super) fn mode_shown(&self) -> String {
        let modes = &self.modes;
        let open = modes.due.is_some() || !modes.told.is_empty();
        let mark = if open && self.process != Process::None {
            "…"
        } else {
            ""
        };
        format!("{}{mark}", name(&modes.chosen))
    }

    /// When the mode chosen is to be told.
    pub(super) fn mode_due(&self) -> Option<Instant> {
        self.modes.due.filter(|_| self.process != Process::None)
    }
}

fn name(mode: &AgentMode) -> String {
    match mode {
        AgentMode::Ask => "manual".to_owned(),
        AgentMode::Edit => "edits unasked".to_owned(),
        AgentMode::Auto => "auto".to_owned(),
        AgentMode::Plan => "plan".to_owned(),
        AgentMode::Refuse => "refuses what needs asking".to_owned(),
        AgentMode::Everything => "never asks".to_owned(),
        AgentMode::Other(name) => conversation::one_line(name),
    }
}

/// What the agent does in it. Claude Code decides what the modes let
/// through, so the words promise no limit.
fn does(mode: &AgentMode) -> &'static str {
    match mode {
        AgentMode::Ask => "asks before edits and commands",
        AgentMode::Edit => "edits files and may run some commands without asking",
        AgentMode::Auto => "decides itself what to ask you",
        AgentMode::Plan => "changes nothing and offers a plan first",
        AgentMode::Refuse => "refuses what needs asking",
        AgentMode::Everything | AgentMode::Other(_) => "may act without asking",
    }
}

/// The same for a row of the list, short enough for a narrow window.
const fn in_short(mode: &AgentMode) -> &'static str {
    match mode {
        AgentMode::Edit => "may also run commands unasked",
        AgentMode::Auto => "Claude decides what to ask you",
        _ => "",
    }
}

const fn acts_unasked(mode: &AgentMode) -> bool {
    !matches!(mode, AgentMode::Ask | AgentMode::Plan | AgentMode::Refuse)
}

#[expect(clippy::unnecessary_wraps, reason = "a command")]
pub(super) fn switch(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let now = ctx.now();
    ctx.editor_mut().switch_agent_mode(now);
    Ok(())
}

impl Editor {
    fn switch_agent_mode(&mut self, now: Instant) {
        let Some(open) = &mut self.agents.open else {
            self.set_message("no conversation is open");
            return;
        };
        if open.state == State::Untrusted {
            self.set_message("answer first whether to start the agent here");
            return;
        }
        let mode = open.modes.next();
        let message = format!("{}: {NAME} {}", name(&mode), does(&mode));
        if acts_unasked(&mode) && open.process != Process::None {
            open.modes.chosen = mode;
            open.modes.due = Some(now + PASSING);
        } else {
            self.set_agent_mode(mode);
        }
        self.set_message(message);
    }

    /// Goes to the mode and tells the agent; one that does not run yet is
    /// told at its start.
    pub(super) fn set_agent_mode(&mut self, mode: AgentMode) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        open.modes.chosen = mode;
        open.modes.due = None;
        if open.process == Process::None {
            return;
        }
        open.modes.count += 1;
        open.modes.told.push_back(open.modes.chosen.clone());
        let id = format!("{MODE_ID}{}", open.modes.count);
        let message = glyph_agent::set_mode(&id, &open.modes.chosen);
        if open.state.rests() && open.waits.is_none() {
            let id = open.id;
            self.ask_agent(id, message);
        } else {
            self.tell_agent(message);
        }
    }

    /// The mode a fresh conversation begins in, that of the one before it;
    /// `manual` for one the user cannot choose.
    pub(super) fn begin_agent_mode(&mut self, before: AgentMode) {
        let mode = if CYCLE.contains(&before) {
            before
        } else {
            AgentMode::Ask
        };
        let differs = |open: &Conversation| open.modes.chosen != mode;
        if self.agents.open.as_ref().is_some_and(differs) {
            self.set_agent_mode(mode);
        }
    }

    /// Tells the mode chosen if it still waits for that.
    pub(super) fn tell_mode_due(&mut self) {
        let due = self.agents.open.as_ref().and_then(|open| {
            open.mode_due()?;
            Some(open.modes.chosen.clone())
        });
        if let Some(mode) = due {
            self.set_agent_mode(mode);
        }
    }

    /// The agent starts, always in `manual`; the mode shown is told to it
    /// first.
    pub(super) fn start_agent_mode(&mut self) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let modes = &mut open.modes;
        modes.holds = AgentMode::Ask;
        modes.told.clear();
        modes.refused.clear();
        modes.due = None;
        if modes.said.is_none() {
            let unsaid = modes.chosen == FIRST;
            modes.said = Some(if unsaid { FIRST } else { AgentMode::Ask });
        }
        if modes.chosen != AgentMode::Ask && CYCLE.contains(&modes.chosen) {
            let mode = modes.chosen.clone();
            self.set_agent_mode(mode);
        } else {
            modes.chosen = AgentMode::Ask;
            self.say_agent_mode(false);
        }
    }

    /// The agent took a mode, or said why not. The one it was in then
    /// holds on, and is the one chosen unless another was meanwhile.
    pub(super) fn agent_mode_answered(&mut self, error: Option<&str>) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let modes = &mut open.modes;
        let Some(mode) = modes.told.pop_front() else {
            return;
        };
        let Some(error) = error else {
            modes.holds = mode;
            self.say_agent_mode(false);
            return;
        };
        if mode != AgentMode::Ask && !modes.refused.contains(&mode) {
            modes.refused.push(mode.clone());
        }
        if modes.told.is_empty() && (modes.due.is_none() || modes.chosen == mode) {
            modes.chosen = modes.holds.clone();
            modes.due = None;
        }
        modes.said = Some(modes.holds.clone());
        let text = format!(
            "**{NAME} did not take the mode {}, it is {}: {}**",
            name(&mode),
            name(&modes.holds),
            conversation::one_line(error)
        );
        self.say_failure(text);
    }

    /// The agent said which mode it is in.
    pub(super) fn agent_mode(&mut self, mode: AgentMode) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let modes = &mut open.modes;
        // The mode told last is the one that holds once it is answered.
        if !modes.told.is_empty() || modes.holds == mode {
            return;
        }
        modes.holds = mode;
        if modes.due.is_none() {
            modes.chosen = modes.holds.clone();
        }
        self.say_agent_mode(true);
    }

    /// Names the mode that holds in the conversation, when one begins or
    /// ends in which the agent acts unasked, or when it went there by
    /// itself.
    fn say_agent_mode(&mut self, by_itself: bool) {
        let Some(open) = &mut self.agents.open else {
            return;
        };
        let modes = &mut open.modes;
        let mode = modes.holds.clone();
        let before = modes.said.replace(mode.clone()).unwrap_or(AgentMode::Ask);
        let unasked = acts_unasked(&mode);
        if before == mode || !(by_itself || unasked || acts_unasked(&before)) {
            return;
        }
        let name = name(&mode);
        self.say(if unasked {
            format!("**{NAME} is in the mode {name} now and {}.**", does(&mode))
        } else {
            format!("{NAME} is in the mode {name} now.")
        });
    }

    /// Lists the modes that act unasked, to accept the plan `id` in one.
    pub(super) fn open_plan_modes(&mut self, id: String) {
        let Some(open) = &self.agents.open else {
            return;
        };
        let refused = &open.modes.refused;
        let items: Items = CYCLE
            .iter()
            .enumerate()
            .filter(|(_, mode)| acts_unasked(mode) && !refused.contains(mode))
            .map(|(n, mode)| {
                Item::new(
                    [
                        Cell::matched(name(mode)),
                        Cell::styled(in_short(mode), CellStyle::Dim),
                    ],
                    Target::AgentOption(Some(n)),
                )
            })
            .collect();
        if items.is_empty() {
            self.set_message(format!("{NAME} takes no other mode here"));
            return;
        }
        self.place_picker(|picker| {
            Picker::new(picker, PickerKind::AgentPlanMode { id }, items, false)
        });
    }

    /// `ret` in that list.
    pub(crate) fn accept_plan_mode(&mut self, targets: &[Target], now: Instant) {
        self.follow_agent_focus();
        let Some(picker) = &self.window.picker else {
            return;
        };
        let PickerKind::AgentPlanMode { id } = picker.kind() else {
            return;
        };
        let id = id.clone();
        let Some(Target::AgentOption(Some(n))) = targets.first() else {
            return;
        };
        let Some(mode) = CYCLE.into_iter().nth(*n) else {
            return;
        };
        self.close_picker();
        self.say_yes_to_plan(&id, mode, now);
    }
}
