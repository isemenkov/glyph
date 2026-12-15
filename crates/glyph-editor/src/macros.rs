//! Recording the keys pressed into a register with `record_macro` and
//! feeding them back with `replay_macro`. A register holds a macro as key
//! notation, the keys separated by spaces (`w d i f o o esc`), so it can
//! be pasted, edited and yanked back.

use std::collections::HashMap;
use std::time::Instant;

use glyph_config::{Key, KeyCode, Modifiers};
use glyph_core::Rope;

use crate::command::{Command, Context, Scope};
use crate::editor::Editor;
use crate::error::EditorError;
use crate::input::{KeyPress, has_command_modifier};
use crate::register::MACRO_REGISTER;

pub(crate) const BUILTIN: [Command; 2] = [
    Command {
        name: "record_macro",
        doc: "Start recording the keys pressed into a register (@ unless one is named), or stop.",
        run: record_macro,
        scope: Scope::Text,
    },
    Command {
        name: "replay_macro",
        doc: "Replay the keys recorded in a register (@ unless one is named), count times.",
        run: replay_macro,
        scope: Scope::Text,
    },
];

/// A window's macro being recorded, the registers being replayed and
/// what its keyboard layout taught about keys.
#[derive(Debug, Default)]
pub(crate) struct Macros {
    recording: Option<Recording>,
    /// The registers being replayed, outermost first.
    replaying: Vec<char>,
    /// The US-layout key each key pressed fell back to, given to the
    /// same key when it is replayed.
    fallbacks: HashMap<Key, Key>,
}

#[derive(Debug)]
struct Recording {
    register: char,
    keys: Vec<Key>,
    /// How many of `keys` ended with nothing pending; the keys after
    /// them lead up to the key that stops the recording.
    complete: usize,
}

impl Macros {
    /// The register being recorded into.
    pub(crate) fn recording(&self) -> Option<char> {
        self.recording.as_ref().map(|recording| recording.register)
    }

    /// Whether a key pressed now is recorded once handled: recording
    /// and not replaying.
    pub(crate) fn records_input(&self) -> bool {
        self.recording.is_some() && self.replaying.is_empty()
    }

    pub(crate) fn learn(&mut self, press: &KeyPress) {
        if let Some(fallback) = press.fallback {
            self.fallbacks.insert(press.key, fallback);
        }
    }

    /// Records `key` when the recording still runs; `idle` when nothing
    /// is pending after it. A key the notation cannot spell is left out.
    pub(crate) fn record(&mut self, key: Key, idle: bool) {
        let Some(recording) = &mut self.recording else {
            return;
        };
        if Key::parse(&key.to_string()) == Ok(key) {
            recording.keys.push(key);
        }
        if idle {
            recording.complete = recording.keys.len();
        }
    }

    /// Records text an input method typed, as the keys of its characters.
    pub(crate) fn record_text(&mut self, text: &str) {
        for c in text.chars() {
            self.record(Key::new(KeyCode::Char(c), Modifiers::NONE), true);
        }
    }

    /// The press replaying `key`: the character it types, if any, and the
    /// fallback it had when pressed.
    fn press(&self, key: Key) -> KeyPress {
        let text = match key.code {
            KeyCode::Char(c) if !has_command_modifier(key) => Some(c.to_string()),
            _ => None,
        };
        KeyPress {
            key,
            fallback: self.fallbacks.get(&key).copied(),
            text,
        }
    }
}

/// The keys of a macro written as key notation, any whitespace between
/// them.
fn parse(register: char, text: &str) -> Result<Vec<Key>, EditorError> {
    text.split_whitespace()
        .map(|key| Key::parse(key).map_err(|error| EditorError::NotAMacro { register, error }))
        .collect()
}

fn notation(keys: &[Key]) -> String {
    keys.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Starts recording into the named register, `@` by default; while
/// recording, stops and stores the keys, without the ones that led up to
/// this command, in the register recorded into. Nothing while a macro
/// replays.
#[allow(clippy::unnecessary_wraps)]
fn record_macro(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    ctx.not_a_change();
    let register = ctx.register().unwrap_or(MACRO_REGISTER);
    let editor = ctx.editor_mut();
    let macros = &mut editor.window.macros;
    if !macros.replaying.is_empty() {
        return Ok(());
    }
    match macros.recording.take() {
        Some(mut recording) => {
            recording.keys.truncate(recording.complete);
            let text = notation(&recording.keys);
            editor.write_register(recording.register, vec![Rope::from(text)]);
        }
        None => {
            macros.recording = Some(Recording {
                register,
                keys: Vec::new(),
                complete: 0,
            });
        }
    }
    Ok(())
}

/// Replays the keys of the named register, `@` by default, count times.
fn replay_macro(ctx: &mut Context<'_>) -> Result<(), EditorError> {
    let register = ctx.register().unwrap_or(MACRO_REGISTER);
    let (count, now) = (ctx.count(), ctx.now());
    let result = ctx.editor_mut().replay_macro(register, count, now);
    ctx.not_a_change();
    result
}

impl Editor {
    /// The register the focused window records a macro into.
    #[must_use]
    pub fn recording_macro(&self) -> Option<char> {
        self.window.macros.recording()
    }

    /// Feeds the keys of `register`'s first value to `key`, `count`
    /// times; each time is one undo step in every open document. Stops at
    /// the first key that fails.
    ///
    /// # Errors
    ///
    /// `EmptyRegister`, `NotAMacro`; `MacroReplaysItself` when `register`
    /// is already being replayed; else the error of the key that failed.
    fn replay_macro(
        &mut self,
        register: char,
        count: usize,
        now: Instant,
    ) -> Result<(), EditorError> {
        if self.window.macros.replaying.contains(&register) {
            return Err(EditorError::MacroReplaysItself(register));
        }
        let text = self
            .registers()
            .get(register)
            .and_then(<[Rope]>::first)
            .ok_or(EditorError::EmptyRegister(register))?
            .to_string();
        let keys = parse(register, &text)?;
        self.window.macros.replaying.push(register);
        let outermost = self.window.macros.replaying.len() == 1;
        let mut result = Ok(());
        for _ in 0..count {
            if outermost {
                self.group_histories(true);
            }
            for &key in &keys {
                let press = self.window.macros.press(key);
                result = self.key(&press, now);
                if result.is_err() {
                    break;
                }
            }
            if outermost {
                self.group_histories(false);
            }
            if result.is_err() {
                break;
            }
        }
        self.window.macros.replaying.pop();
        result
    }

    /// Starts or ends an undo group in every open document.
    fn group_histories(&mut self, start: bool) {
        for doc in self.documents.values_mut() {
            if start {
                doc.history.start_group();
            } else {
                doc.history.end_group();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> Key {
        Key::parse(text).unwrap()
    }

    #[test]
    fn notation_round_trips() {
        let keys = vec![
            key("w"),
            key("d"),
            key("space"),
            key("C-w"),
            key("esc"),
            key("é"),
        ];
        let text = notation(&keys);
        assert_eq!(text, "w d space C-w esc é");
        assert_eq!(parse('@', &text), Ok(keys));
    }

    #[test]
    fn parse_takes_any_whitespace_and_names_a_bad_key() {
        assert_eq!(parse('a', " w\n d\t"), Ok(vec![key("w"), key("d")]));
        assert_eq!(parse('a', ""), Ok(Vec::new()));
        assert!(matches!(
            parse('a', "w foo"),
            Err(EditorError::NotAMacro { register: 'a', .. })
        ));
    }

    #[test]
    fn keys_leading_up_to_the_stop_are_dropped() {
        let mut macros = Macros {
            recording: Some(Recording {
                register: '@',
                keys: Vec::new(),
                complete: 0,
            }),
            ..Macros::default()
        };
        macros.record(key("w"), true);
        macros.record(key("2"), false);
        macros.record(key("\""), false);
        let recording = macros.recording.take().unwrap();
        assert_eq!(recording.keys.len(), 3);
        assert_eq!(recording.complete, 1);
    }

    #[test]
    fn keys_the_notation_cannot_spell_are_left_out() {
        let mut macros = Macros {
            recording: Some(Recording {
                register: '@',
                keys: Vec::new(),
                complete: 0,
            }),
            ..Macros::default()
        };
        macros.record_text("a\u{3000}b");
        let recording = macros.recording.take().unwrap();
        assert_eq!(recording.keys, vec![key("a"), key("b")]);
    }

    #[test]
    fn replayed_presses_type_characters_and_keep_fallbacks() {
        let mut macros = Macros::default();
        let cyrillic = Key::new(KeyCode::Char('ф'), Modifiers::NONE);
        macros.learn(&KeyPress {
            key: cyrillic,
            fallback: Some(key("a")),
            text: Some("ф".into()),
        });
        let press = macros.press(cyrillic);
        assert_eq!(press.fallback, Some(key("a")));
        assert_eq!(press.text.as_deref(), Some("ф"));
        assert_eq!(macros.press(key("C-w")).text, None);
        assert_eq!(macros.press(key("esc")).text, None);
        assert_eq!(macros.press(key("space")).text.as_deref(), Some(" "));
    }
}
