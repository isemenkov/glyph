//! Reads which commands can be typed after a `/`.

use serde::Deserialize;
use serde_json::value::RawValue;

use crate::event::{Event, SlashCommand};

/// What the ids of the requests for them start with.
pub(crate) const COMMANDS_ID: &str = "glyph-commands-";

/// Commands in an answer or a message; none when they cannot be read, one
/// that cannot be read alone is left out.
pub(crate) fn read(content: Option<&RawValue>) -> Event {
    let listed = content
        .and_then(|content| serde_json::from_str::<Listed>(content.get()).ok())
        .map_or_default(|listed| listed.commands);
    let commands = listed
        .into_iter()
        .filter_map(|command| serde_json::from_str::<Command>(command.get()).ok())
        .filter(|command| is_typed(&command.name))
        .map(Into::into)
        .collect();
    Event::Commands(commands)
}

fn is_typed(name: &str) -> bool {
    !name.is_empty() && !name.contains(char::is_control)
}

#[derive(Deserialize)]
struct Listed<'a> {
    #[serde(borrow, default)]
    commands: Vec<&'a RawValue>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Command {
    name: String,
    description: Option<String>,
    menu_description: Option<String>,
    argument_hint: Option<String>,
    aliases: Option<Vec<String>>,
    builtin: Option<bool>,
}

impl From<Command> for SlashCommand {
    fn from(wire: Command) -> Self {
        let given = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
        let description = given(wire.description).unwrap_or_default();
        Self {
            name: wire.name,
            short: given(wire.menu_description).unwrap_or_else(|| description.clone()),
            description,
            takes: given(wire.argument_hint),
            aliases: wire
                .aliases
                .unwrap_or_default()
                .into_iter()
                .filter(|alias| is_typed(alias))
                .collect(),
            builtin: wire.builtin.unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests;
