//! Text with selections written inline: `#[`…`]#` is the primary range,
//! `#(`…`)#` another one, and `|` inside marks the head, so `#[x|]#` is a
//! forward range over `x`, `#[|x]#` a backward one and `#[|]#` a gap.

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::time::Instant;

use glyph_config::{Key, KeyCode, KeySequence, keymap};
use glyph_core::{Range, Rope, Selection};
use glyph_editor::{
    AgentRequest, DocumentId, Editor, EditorError, GitRequest, Invocation, KeyPress, Keymap, Mode,
    Request, SyntaxRequest, ViewId,
};

/// The requests the editor holds without the git repository ones that
/// opening and closing files with a path make, the project `HEAD` reads
/// of the dashboard and the read of a project's comments.
pub(crate) fn taken(editor: &mut Editor) -> Vec<Request> {
    let mut requests = editor.take_requests();
    requests.retain(|request| {
        !matches!(
            request,
            Request::Git(
                GitRequest::Repo { .. }
                    | GitRequest::Forget { .. }
                    | GitRequest::ProjectHead { .. }
            ) | Request::Agent(AgentRequest::ReadComments { .. })
        )
    });
    requests
}

/// The text and selection of `marked`; panics on malformed input.
pub(crate) fn parse(marked: &str) -> (String, Selection) {
    let chars: Vec<char> = marked.chars().collect();
    let mut text = String::new();
    let mut len = 0;
    let mut ranges = Vec::new();
    let mut primary = None;
    let mut open: Option<(char, usize, Option<usize>)> = None;
    let mut idx = 0;
    while idx < chars.len() {
        let ch = chars[idx];
        let next = chars.get(idx + 1).copied();
        match (open, ch, next) {
            (None, '#', Some(bracket @ ('[' | '('))) => {
                let close = if bracket == '[' { ']' } else { ')' };
                open = Some((close, len, None));
                idx += 2;
            }
            (Some((close, start, head)), _, Some('#')) if ch == close => {
                let head = head.unwrap_or_else(|| panic!("range at {start} has no |"));
                let anchor = if head == len { start } else { len };
                assert!(
                    head == start || head == len,
                    "| inside the range at {start}, not at an edge"
                );
                if close == ']' {
                    assert!(primary.is_none(), "two primary ranges");
                    primary = Some(ranges.len());
                }
                ranges.push(Range::new(anchor, head));
                open = None;
                idx += 2;
            }
            (Some((close, start, None)), '|', _) => {
                open = Some((close, start, Some(len)));
                idx += 1;
            }
            (Some((_, start, Some(_))), '|', _) => panic!("two | in the range at {start}"),
            _ => {
                text.push(ch);
                len += 1;
                idx += 1;
            }
        }
    }
    assert!(open.is_none(), "unclosed range");
    let primary = primary.unwrap_or_else(|| panic!("no primary range"));
    let selection = Selection::new(ranges, primary).unwrap_or_else(|err| panic!("{err}"));
    (text, selection)
}

/// `text` with `selection` marked as `parse` reads it.
pub(crate) fn print(text: &str, selection: &Selection) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut pos = 0;
    for (idx, range) in selection.iter().enumerate() {
        out.extend(&chars[pos..range.from()]);
        let (open, close) = if idx == selection.primary_index() {
            ("#[", "]#")
        } else {
            ("#(", ")#")
        };
        let inner: String = chars[range.from()..range.to()].iter().collect();
        out.push_str(open);
        if range.head < range.anchor || range.is_empty() {
            out.push('|');
            out.push_str(&inner);
        } else {
            out.push_str(&inner);
            out.push('|');
        }
        out.push_str(close);
        pos = range.to();
    }
    out.extend(&chars[pos..]);
    out
}

/// An editor with the built-in commands, set up in one fixed order
/// whatever the order of the calls: the first requests taken, keymap,
/// directories, home, picker room, document, view size, selection,
/// mode. What opening the document asks for is left for the test.
#[derive(Default)]
pub(crate) struct EditorBuilder {
    keymap: Option<String>,
    dirs: Option<PathBuf>,
    home: Option<PathBuf>,
    picker_room: Option<usize>,
    path: Option<PathBuf>,
    text: Option<String>,
    in_place: bool,
    size: Option<(usize, usize)>,
    selection: Option<Selection>,
    mode: Option<Mode>,
}

impl EditorBuilder {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn default_keymap(self) -> Self {
        self.keymap("")
    }

    /// The default keymap under `user`, the text of a `keymap.toml`.
    pub(crate) fn keymap(mut self, user: &str) -> Self {
        self.keymap = Some(user.to_owned());
        self
    }

    /// `root` as the working directory and the project root.
    pub(crate) fn dirs(mut self, root: &str) -> Self {
        self.dirs = Some(PathBuf::from(root));
        self
    }

    pub(crate) fn home(mut self, path: &str) -> Self {
        self.home = Some(PathBuf::from(path));
        self
    }

    pub(crate) fn picker_room(mut self, rows: usize) -> Self {
        self.picker_room = Some(rows);
        self
    }

    /// A document holding `text`, focused in a view next to the scratch.
    pub(crate) fn text(mut self, text: &str) -> Self {
        self.text = Some(text.to_owned());
        self
    }

    /// The path of the document `text` or `marked` gives.
    pub(crate) fn path(mut self, path: &str) -> Self {
        self.path = Some(PathBuf::from(path));
        self
    }

    /// The text and selection of `marked`, in `mode`.
    pub(crate) fn marked(mut self, mode: Mode, marked: &str) -> Self {
        let (text, selection) = parse(marked);
        self.selection = Some(selection);
        self.mode = Some(mode);
        self.text(&text)
    }

    /// The document takes the scratch's view instead of one next to it.
    pub(crate) fn in_place(mut self) -> Self {
        self.in_place = true;
        self
    }

    /// The size of the focused view.
    pub(crate) fn size(mut self, rows: usize, columns: usize) -> Self {
        self.size = Some((rows, columns));
        self
    }

    pub(crate) fn cursor(mut self, at: usize) -> Self {
        self.selection = Some(Selection::point(at));
        self
    }

    pub(crate) fn build(self) -> Editor {
        assert!(
            self.text.is_some() || self.path.is_none() && !self.in_place,
            "a path or place without a text"
        );
        let mut editor = Editor::with_builtin_commands();
        editor.take_requests();
        if let Some(user) = &self.keymap {
            bind(&mut editor, user);
        }
        if let Some(root) = self.dirs {
            editor.set_directories(root.clone(), root);
        }
        if self.home.is_some() {
            editor.set_home(self.home);
        }
        if let Some(rows) = self.picker_room {
            editor.set_picker_room(rows, None);
        }
        if let Some(text) = &self.text {
            let doc = editor.open_document(Rope::from_str(text), self.path);
            let shown = if self.in_place {
                editor.show_document(doc)
            } else {
                editor.open_view(doc).map(|_| ())
            };
            shown.unwrap_or_else(|err| panic!("{err}"));
        }
        if let Some((rows, columns)) = self.size {
            let view = editor.focused();
            editor
                .set_view_size(view, rows, columns)
                .unwrap_or_else(|err| panic!("{err}"));
        }
        if let Some(selection) = self.selection {
            let view = editor.focused();
            editor
                .set_selection(view, selection)
                .unwrap_or_else(|err| panic!("{err}"));
        }
        if let Some(mode) = self.mode {
            editor.set_mode(mode);
        }
        editor
    }

    /// `build` and the document in the focused view.
    pub(crate) fn build_doc(self) -> (Editor, DocumentId) {
        let editor = self.build();
        let doc = editor.focused_view().document();
        (editor, doc)
    }
}

/// Gives `editor` the default keymap under `user`, the text of a
/// `keymap.toml`, resolved against the commands registered so far.
pub(crate) fn bind(editor: &mut Editor, user: &str) {
    let user =
        keymap::parse(user, Path::new("keymap.toml")).unwrap_or_else(|err| panic!("{err:?}"));
    let keymap = Keymap::resolve(&keymap::defaults(), &user, editor.registry())
        .unwrap_or_else(|err| panic!("{err:?}"));
    editor.set_keymap(keymap);
}

/// An editor with the built-in commands, focused on a view of `marked`,
/// in `mode`.
pub(crate) fn setup(mode: Mode, marked: &str) -> Editor {
    EditorBuilder::new().marked(mode, marked).build()
}

/// `setup` with the default keymap, the primary selection off.
pub(crate) fn setup_keys(mode: Mode, marked: &str) -> Editor {
    let mut editor = EditorBuilder::new()
        .default_keymap()
        .marked(mode, marked)
        .build();
    editor.set_primary_selection(false);
    editor
}

pub(crate) fn state(editor: &Editor) -> String {
    let text = editor.focused_document().text().to_string();
    print(&text, editor.focused_view().selection())
}

pub(crate) fn run(editor: &mut Editor, command: &str, count: usize, now: Instant) {
    let invocation = Invocation {
        count: NonZeroUsize::new(count),
        register: None,
        char: None,
        second_char: None,
        now,
    };
    editor
        .run(command, invocation)
        .unwrap_or_else(|err| panic!("{command}: {err}"));
}

/// Runs `command` with `count` on `before` and checks the result is
/// `after`; returns the editor for more checks.
pub(crate) fn case_n(mode: Mode, before: &str, command: &str, count: usize, after: &str) -> Editor {
    let mut editor = setup(mode, before);
    run(&mut editor, command, count, Instant::now());
    assert_eq!(state(&editor), after, "{command} x{count} on {before:?}");
    editor
}

pub(crate) fn case(mode: Mode, before: &str, command: &str, after: &str) -> Editor {
    case_n(mode, before, command, 1, after)
}

/// An editor with the built-in commands and keymap, focused on a view of
/// `marked` as the file at `path`, in `mode`, with every parse asked for
/// done.
pub(crate) fn file_editor(mode: Mode, marked: &str, path: &str) -> Editor {
    let mut editor = EditorBuilder::new()
        .default_keymap()
        .path(path)
        .marked(mode, marked)
        .build();
    editor.set_primary_selection(false);
    parse_trees(&mut editor);
    editor
}

/// Runs the parses the editor asks for and gives it the trees.
pub(crate) fn parse_trees(editor: &mut Editor) {
    for request in editor.take_requests() {
        if let Request::Syntax(SyntaxRequest::Parse {
            document,
            version,
            grammar,
            text,
            old,
        }) = request
        {
            let tree = glyph_syntax::parse(grammar, &text, old.as_ref())
                .unwrap_or_else(|| panic!("no tree"));
            let changed = old
                .as_ref()
                .map(|old| glyph_syntax::Changed::between(old, &tree, &text));
            assert!(
                editor
                    .parse_result(document, version, tree, changed)
                    .is_ok()
            );
        }
    }
}

fn press(key: Key) -> KeyPress {
    let text = match key.code {
        KeyCode::Char(c) if key.mods.is_empty() => Some(c.to_string()),
        _ => None,
    };
    KeyPress {
        key,
        fallback: None,
        text,
    }
}

pub(crate) fn try_keys(editor: &mut Editor, keys: &str) -> Result<(), EditorError> {
    let sequence = KeySequence::parse(keys).unwrap_or_else(|err| panic!("{err}"));
    let now = Instant::now();
    for key in sequence.keys() {
        editor.key(&press(*key), now)?;
    }
    Ok(())
}

pub(crate) fn keys(editor: &mut Editor, typed: &str) {
    try_keys(editor, typed).unwrap_or_else(|err| panic!("{typed}: {err}"));
}

/// Each line of the view's document as the view draws it, without the
/// breaks where it wraps.
pub(crate) fn drawn(editor: &Editor, view: ViewId) -> Vec<String> {
    let layout = editor.view_rows(view).unwrap_or_else(|err| panic!("{err}"));
    let text = layout.text();
    (0..text.len_lines())
        .map(|line| {
            let source: Vec<char> = text.line(line).chars().collect();
            let mut out = String::new();
            let mut at = 0;
            for stand_in in layout.stand_ins(line).iter() {
                assert!(at <= stand_in.chars.start && !stand_in.chars.is_empty());
                out.extend(&source[at..stand_in.chars.start]);
                out.push_str(&stand_in.text);
                at = stand_in.chars.end;
            }
            out.extend(&source[at..]);
            out.trim_end_matches(['\n', '\r']).to_owned()
        })
        .collect()
}
