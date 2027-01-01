//! Motions to the next, previous, first and last function, type,
//! argument or comment of the syntax tree, and to the first and last
//! line of the code block around a cursor.

use std::ops;

use glyph_core::grapheme::{next_grapheme_boundary, prev_grapheme_boundary};
use glyph_core::{Range, RopeSlice};
use glyph_syntax::{Objects, Seek, TextObject};

use crate::command::{Command, Context, Scope};
use crate::commands::{fit, snap_out};
use crate::cursor;
use crate::edit::jump::jumping;
use crate::edit::motion::first_nonwhitespace;
use crate::edit::object::{bytes, tree_syntax};
use crate::error::EditorError;
use crate::mode::Mode;

pub(crate) const BUILTIN: [Command; 18] = [
    Command {
        name: "goto_next_function",
        doc: "Select the next function, or count functions on; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Function, Seek::Next),
        scope: Scope::Text,
    },
    Command {
        name: "goto_prev_function",
        doc: "Select the previous function, or count functions back; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Function, Seek::Prev),
        scope: Scope::Text,
    },
    Command {
        name: "goto_last_function",
        doc: "Select the last function; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Function, Seek::Last),
        scope: Scope::Text,
    },
    Command {
        name: "goto_first_function",
        doc: "Select the first function; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Function, Seek::First),
        scope: Scope::Text,
    },
    Command {
        name: "goto_next_type",
        doc: "Select the next type, or count types on; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Type, Seek::Next),
        scope: Scope::Text,
    },
    Command {
        name: "goto_prev_type",
        doc: "Select the previous type, or count types back; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Type, Seek::Prev),
        scope: Scope::Text,
    },
    Command {
        name: "goto_last_type",
        doc: "Select the last type; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Type, Seek::Last),
        scope: Scope::Text,
    },
    Command {
        name: "goto_first_type",
        doc: "Select the first type; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Type, Seek::First),
        scope: Scope::Text,
    },
    Command {
        name: "goto_next_argument",
        doc: "Select the next argument, or count arguments on; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Argument, Seek::Next),
        scope: Scope::Text,
    },
    Command {
        name: "goto_prev_argument",
        doc: "Select the previous argument, or count arguments back; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Argument, Seek::Prev),
        scope: Scope::Text,
    },
    Command {
        name: "goto_last_argument",
        doc: "Select the last argument; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Argument, Seek::Last),
        scope: Scope::Text,
    },
    Command {
        name: "goto_first_argument",
        doc: "Select the first argument; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Argument, Seek::First),
        scope: Scope::Text,
    },
    Command {
        name: "goto_next_comment",
        doc: "Select the next comment, or count comments on; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Comment, Seek::Next),
        scope: Scope::Text,
    },
    Command {
        name: "goto_prev_comment",
        doc: "Select the previous comment, or count comments back; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Comment, Seek::Prev),
        scope: Scope::Text,
    },
    Command {
        name: "goto_last_comment",
        doc: "Select the last comment; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Comment, Seek::Last),
        scope: Scope::Text,
    },
    Command {
        name: "goto_first_comment",
        doc: "Select the first comment; in select mode extend to it.",
        run: |ctx| goto_object(ctx, TextObject::Comment, Seek::First),
        scope: Scope::Text,
    },
    Command {
        name: "goto_block_start",
        doc: "Go to the first line of the code block around each cursor.",
        run: |ctx| goto_block_edge(ctx, false),
        scope: Scope::Text,
    },
    Command {
        name: "goto_block_end",
        doc: "Go to the last line of the code block around each cursor.",
        run: |ctx| goto_block_edge(ctx, true),
        scope: Scope::Text,
    },
];

fn goto_object(ctx: &mut Context<'_>, object: TextObject, seek: Seek) -> Result<(), EditorError> {
    match seek {
        Seek::Next | Seek::Prev => {
            ctx.repeatable();
            let count = ctx.count();
            select_object(ctx, object, seek, count)
        }
        Seek::First | Seek::Last => jumping(ctx, |ctx| select_object(ctx, object, seek, 1)),
    }
}

/// Takes each range `count` objects on, or as many as there are; ranges
/// without one stay.
fn select_object(
    ctx: &mut Context<'_>,
    object: TextObject,
    seek: Seek,
    count: usize,
) -> Result<(), EditorError> {
    let mode = ctx.mode();
    let mut found = false;
    let selection = {
        let syntax = tree_syntax(ctx)?;
        let rope = ctx.text();
        let text = rope.slice(..);
        let mut objects = Objects::new(syntax, rope, object);
        ctx.selection().transform(|mut range| {
            for _ in 0..count {
                let Some(next) = step(text, &mut objects, range, seek, mode) else {
                    break;
                };
                found = true;
                range = next;
            }
            range
        })
    };
    if !found {
        let name = object.name();
        ctx.editor_mut().set_message(match seek {
            Seek::Next => format!("no next {name}"),
            Seek::Prev => format!("no previous {name}"),
            Seek::First | Seek::Last => format!("no {name}s"),
        });
        return Ok(());
    }
    ctx.set_selection(selection)
}

/// `range` taken to the object `seek` finds from its start, or from its
/// cursor in select mode, where the range grows over what it passed. An
/// object that leaves the range as it is gives way to the one after it.
fn step(
    text: RopeSlice<'_>,
    objects: &mut Objects<'_>,
    range: Range,
    seek: Seek,
    mode: Mode,
) -> Option<Range> {
    let from = if mode == Mode::Select {
        let pos = cursor::cursor_position(text, range);
        Range::new(pos, next_grapheme_boundary(text, pos))
    } else {
        range
    };
    let ends = |range: Range| (range.from(), range.to());
    let any = matches!(seek, Seek::First | Seek::Last);
    objects
        .find(seek, &bytes(text, from), |found| {
            any || ends(landed(text, range, found, seek, mode)) != ends(range)
        })
        .map(|found| landed(text, range, &found, seek, mode))
}

/// `range` on the object of `found`: selected in normal mode with the
/// cursor on the side the motion goes to, extended to its far end from
/// the anchor in select mode, a gap at its start in insert mode.
fn landed(
    text: RopeSlice<'_>,
    range: Range,
    found: &ops::Range<usize>,
    seek: Seek,
    mode: Mode,
) -> Range {
    let from = text.byte_to_char(found.start);
    let to = text.byte_to_char(found.end);
    match mode {
        Mode::Normal => {
            let span = match seek {
                Seek::Next | Seek::Last => Range::new(from, to),
                Seek::Prev | Seek::First => Range::new(to, from),
            };
            fit(text, snap_out(text, span, mode), mode)
        }
        Mode::Select => {
            let pos = if from < range.anchor {
                from
            } else {
                prev_grapheme_boundary(text, to).max(from)
            };
            cursor::extend(text, range, cursor::clamp(text, pos, mode))
        }
        Mode::Insert => cursor::place(text, from, mode),
    }
}

/// Moves each cursor to the first non-blank of the first line, or the
/// last, of the innermost code block holding its line; a cursor outside
/// every block stays.
fn goto_block_edge(ctx: &mut Context<'_>, end: bool) -> Result<(), EditorError> {
    let mode = ctx.mode();
    let text = ctx.text().slice(..);
    let lines: Vec<usize> = ctx
        .selection()
        .iter()
        .map(|&range| cursor::line_of(text, cursor::cursor_position(text, range)))
        .collect();
    let document = ctx.editor().view(ctx.view_id())?.document();
    let blocks = ctx.editor().blocks_at(document, &lines)?;
    if blocks.iter().all(Option::is_none) {
        ctx.editor_mut().set_message("no code block here");
        return Ok(());
    }
    let mut blocks = blocks.into_iter();
    let selection = ctx.selection().transform(|range| {
        let Some(block) = blocks.next().flatten() else {
            return range;
        };
        let line = if end {
            *block.lines.end()
        } else {
            *block.lines.start()
        };
        let pos = first_nonwhitespace(text, line, mode);
        match mode {
            Mode::Select => cursor::extend(text, range, cursor::clamp(text, pos, mode)),
            Mode::Normal | Mode::Insert => cursor::place(text, pos, mode),
        }
    });
    ctx.set_selection(selection)
}
