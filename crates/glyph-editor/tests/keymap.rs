use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use glyph_config::keymap::{self, KeymapFile};
use glyph_config::{Key, KeyCode, KeySequence, Modifiers};
use glyph_core::Rope;
use glyph_editor::{
    ArgKind, Editor, GrepOptions, HierarchyView, Keymap, Lookup, Mode, ObjectId, PickerKind,
    RefsMode, ReviewRange, typed_commands,
};

const USER: &str = "/c/glyph/keymap.toml";

fn user(source: &str) -> KeymapFile {
    let parsed = keymap::parse(source, Path::new(USER));
    assert!(parsed.is_ok(), "{parsed:?}");
    parsed.unwrap_or_default()
}

fn resolve(source: &str) -> Result<Keymap, Vec<String>> {
    let editor = Editor::with_builtin_commands();
    Keymap::resolve(&keymap::defaults(), &user(source), editor.registry())
        .map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

fn builtin() -> Keymap {
    let resolved = resolve("");
    assert!(resolved.is_ok(), "{resolved:?}");
    resolved.unwrap_or_default()
}

fn keys(text: &str) -> Vec<Key> {
    KeySequence::parse(text).map_or_default(|seq| seq.keys().to_vec())
}

#[test]
fn builtin_keymap_resolves_against_builtin_commands() {
    let keymap = builtin();
    assert!(!keymap.is_empty());
    let editor = Editor::with_builtin_commands();
    let bound: BTreeSet<&str> = [Mode::Normal, Mode::Select, Mode::Insert]
        .into_iter()
        .flat_map(|mode| keymap.bindings(mode).map(|(_, name)| name))
        .chain(keymap.panel_bindings().map(|(_, name)| name))
        .chain(keymap.git_log_bindings().map(|(_, name)| name))
        .collect();
    let commands: BTreeSet<&str> = editor
        .registry()
        .iter()
        .map(|c| c.name)
        .filter(|&name| {
            name != "insert_register" && !name.starts_with(glyph_config::EXPERIMENTAL_PREFIX)
        })
        .collect();
    assert_eq!(bound, commands);
    assert_eq!(keymap.len(), 614);
}

#[test]
fn every_agent_command_has_its_key() {
    let keymap = builtin();
    let bound = [
        ("space i n", "agent_new"),
        ("space i N", "agent_clear"),
        ("space i l", "agent_list"),
        ("space i L", "agent_dashboard"),
        ("space i w", "agent_next_waiting"),
        ("space i x", "agent_stop"),
        ("space i b", "agent_tasks"),
        ("space i S-tab", "agent_mode"),
        ("space i /", "agent_commands"),
        ("space i a", "agent_account"),
        ("space i u", "agent_usage"),
        ("space i i", "agent_add"),
        ("space i I", "agent_new_with"),
        ("space i t", "agent_talk"),
        ("space i T", "agent_talk_open"),
        ("space i z", "agent_talk_fold"),
        ("space i r", "agent_review"),
        ("space i R", "agent_reviewed"),
        ("space i c", "agent_comment"),
        ("space i C", "agent_comment_file"),
        ("space i q", "agent_ask"),
        ("space i e", "agent_comment_edit"),
        ("space i d", "agent_comment_delete"),
        ("space i m", "agent_comments"),
        ("space i s", "agent_send"),
        ("space i p", "agent_plan"),
        ("space i P", "agent_plan_changes"),
        ("space i y", "agent_plan_accept"),
        ("space i Y", "agent_plan_accept_in"),
        ("] m", "agent_comment_next"),
        ("[ m", "agent_comment_prev"),
    ];
    for (key, command) in bound {
        for mode in [Mode::Normal, Mode::Select] {
            assert_eq!(
                keymap.lookup(mode, &keys(key)),
                Lookup::Command(command),
                "{key}"
            );
        }
    }
    let editor = Editor::with_builtin_commands();
    let commands: BTreeSet<&str> = editor
        .registry()
        .iter()
        .map(|command| command.name)
        .filter(|name| name.starts_with("agent_"))
        .collect();
    assert_eq!(
        bound
            .map(|(_, command)| command)
            .into_iter()
            .collect::<BTreeSet<_>>(),
        commands
    );
}

#[test]
fn explorer_symbols_and_git_have_default_keys() {
    let keymap = builtin();
    let n = |k| keymap.lookup(Mode::Normal, &keys(k));
    let core_keys = [
        ("space e", "file_explorer"),
        ("space E", "file_explorer_in_current_buffer_directory"),
        ("space s", "symbol_picker"),
        ("space S", "workspace_symbol_picker"),
        ("space g g", "git_status"),
        ("space g l", "git_log"),
        ("space g L", "git_log_file"),
        ("] g", "goto_next_change"),
        ("[ g", "goto_prev_change"),
        ("] G", "goto_last_change"),
        ("[ G", "goto_first_change"),
    ];
    for (k, command) in core_keys {
        assert_eq!(n(k), Lookup::Command(command), "{k}");
    }
}

#[test]
fn earlier_and_later_have_default_keys() {
    let keymap = builtin();
    for mode in [Mode::Normal, Mode::Select] {
        for (k, command) in [("A-u", "earlier"), ("A-U", "later")] {
            assert_eq!(keymap.lookup(mode, &keys(k)), Lookup::Command(command));
        }
    }
}

#[test]
fn views_are_resized_and_moved_with_default_keys() {
    let keymap = builtin();
    for (k, command) in [
        ("C-w A-h", "shrink_view_width"),
        ("C-w A-l", "grow_view_width"),
        ("C-w A-k", "shrink_view_height"),
        ("C-w A-j", "grow_view_height"),
        ("C-w =", "equalize_views"),
        ("C-w H", "move_view_far_left"),
        ("C-w J", "move_view_far_down"),
        ("C-w K", "move_view_far_up"),
        ("C-w L", "move_view_far_right"),
    ] {
        assert_eq!(
            keymap.lookup(Mode::Normal, &keys(k)),
            Lookup::Command(command)
        );
    }
}

#[test]
fn object_motions_have_default_keys() {
    let keymap = builtin();
    for mode in [Mode::Normal, Mode::Select] {
        for (k, command) in [
            ("] f", "goto_next_function"),
            ("[ f", "goto_prev_function"),
            ("] F", "goto_last_function"),
            ("[ F", "goto_first_function"),
            ("] t", "goto_next_type"),
            ("[ t", "goto_prev_type"),
            ("] T", "goto_last_type"),
            ("[ T", "goto_first_type"),
            ("] a", "goto_next_argument"),
            ("[ a", "goto_prev_argument"),
            ("] A", "goto_last_argument"),
            ("[ A", "goto_first_argument"),
            ("] c", "goto_next_comment"),
            ("[ c", "goto_prev_comment"),
            ("] C", "goto_last_comment"),
            ("[ C", "goto_first_comment"),
            ("[ i", "goto_block_start"),
            ("] i", "goto_block_end"),
        ] {
            assert_eq!(
                keymap.lookup(mode, &keys(k)),
                Lookup::Command(command),
                "{k}"
            );
        }
    }
}

#[test]
fn hex_and_ssh_have_default_keys() {
    let keymap = builtin();
    for (k, command) in [
        ("space t h", "hex_toggle"),
        ("space O", "ssh_connect"),
        ("space R", "ssh_reconnect"),
    ] {
        for mode in [Mode::Normal, Mode::Select] {
            assert_eq!(
                keymap.lookup(mode, &keys(k)),
                Lookup::Command(command),
                "{k}"
            );
        }
        assert_eq!(keymap.lookup(Mode::Insert, &keys(k)), Lookup::None, "{k}");
    }
}

#[test]
fn case_commands_have_default_keys() {
    let keymap = builtin();
    for (k, command) in [
        ("~", "switch_case"),
        ("`", "switch_to_lowercase"),
        ("A-`", "switch_to_uppercase"),
    ] {
        for mode in [Mode::Normal, Mode::Select] {
            assert_eq!(keymap.lookup(mode, &keys(k)), Lookup::Command(command));
        }
        assert_eq!(keymap.lookup(Mode::Insert, &keys(k)), Lookup::None);
    }
}

#[test]
fn shell_commands_have_default_keys() {
    let keymap = builtin();
    for (k, command) in [
        ("|", "shell_pipe"),
        ("A-|", "shell_pipe_to"),
        ("!", "shell_insert_output"),
        ("A-!", "shell_append_output"),
    ] {
        for mode in [Mode::Normal, Mode::Select] {
            assert_eq!(keymap.lookup(mode, &keys(k)), Lookup::Command(command));
        }
    }
}

#[test]
fn number_commands_have_default_keys() {
    let keymap = builtin();
    for (k, command) in [("C-a", "increment"), ("C-x", "decrement")] {
        for mode in [Mode::Normal, Mode::Select] {
            assert_eq!(keymap.lookup(mode, &keys(k)), Lookup::Command(command));
        }
    }
    assert_eq!(
        keymap.lookup(Mode::Insert, &keys("C-x")),
        Lookup::Command("completion")
    );
}

#[test]
fn builtin_bindings() {
    let keymap = builtin();
    let n = |k| keymap.lookup(Mode::Normal, &keys(k));
    let i = |k| keymap.lookup(Mode::Insert, &keys(k));
    assert_eq!(n("h"), Lookup::Command("move_char_left"));
    assert_eq!(n("g h"), Lookup::Command("goto_line_start"));
    assert_eq!(n("home"), Lookup::Command("goto_line_start"));
    assert_eq!(n("C-o"), Lookup::Command("jump_backward"));
    assert_eq!(n("C-i"), Lookup::Command("jump_forward"));
    assert_eq!(n("tab"), Lookup::Command("jump_forward"));
    assert_eq!(n("M"), Lookup::Command("set_mark"));
    assert_eq!(n("'"), Lookup::Command("goto_mark"));
    assert_eq!(n("space j"), Lookup::Command("jump_picker"));
    assert_eq!(n("space '"), Lookup::Command("marks_picker"));
    assert_eq!(
        keymap.lookup(Mode::Select, &keys("C-o")),
        Lookup::Command("jump_backward")
    );
    assert_eq!(i("C-o"), Lookup::None);
    assert_eq!(n("g l"), Lookup::Command("goto_line_end"));
    assert_eq!(n("end"), Lookup::Command("goto_line_end"));
    assert_eq!(n("U"), Lookup::Command("redo"));
    assert_eq!(n("esc"), Lookup::Command("normal_mode"));
    assert_eq!(i("esc"), Lookup::Command("normal_mode"));
    assert_eq!(i("ret"), Lookup::Command("insert_newline"));
    assert_eq!(i("tab"), Lookup::Command("insert_tab"));
    assert_eq!(n("C-s"), Lookup::Command("write"));
    assert_eq!(i("C-s"), Lookup::Command("write"));
    assert_eq!(n(":"), Lookup::Command("command_mode"));
    assert_eq!(i(":"), Lookup::None);
    assert_eq!(i("h"), Lookup::None);
    let selection_keys = [
        ("v", "select_mode"),
        (";", "collapse_selection"),
        ("A-;", "flip_selections"),
        (",", "keep_primary_selection"),
        ("A-,", "remove_primary_selection"),
        (")", "rotate_selections_forward"),
        ("(", "rotate_selections_backward"),
        ("C", "copy_selection_on_next_line"),
        ("A-C", "copy_selection_on_prev_line"),
        ("A-s", "split_selection_on_newline"),
        ("R", "replace_with_yanked"),
        ("r", "replace_char"),
        ("J", "join_selections"),
        ("A-J", "join_selections_space"),
        ("Q", "record_macro"),
        ("q", "replay_macro"),
    ];
    for (k, command) in selection_keys {
        assert_eq!(n(k), Lookup::Command(command), "{k}");
    }
    let s = |k| keymap.lookup(Mode::Select, &keys(k));
    let motion_keys = [
        ("w", "move_next_word_start"),
        ("b", "move_prev_word_start"),
        ("e", "move_next_word_end"),
        ("W", "move_next_long_word_start"),
        ("B", "move_prev_long_word_start"),
        ("E", "move_next_long_word_end"),
        ("f", "find_next_char"),
        ("t", "till_next_char"),
        ("F", "find_prev_char"),
        ("T", "till_prev_char"),
        ("] p", "goto_next_paragraph"),
        ("[ p", "goto_prev_paragraph"),
        ("g g", "goto_file_start"),
        ("G", "goto_line"),
        ("g e", "goto_last_line"),
        ("m m", "match_brackets"),
        ("m i", "select_textobject_inner"),
        ("m a", "select_textobject_around"),
        ("A-o", "expand_selection"),
        ("A-up", "expand_selection"),
        ("A-i", "shrink_selection"),
        ("A-down", "shrink_selection"),
    ];
    for (k, command) in motion_keys {
        assert_eq!(n(k), Lookup::Command(command), "{k}");
        assert_eq!(s(k), Lookup::Command(command), "{k}");
        assert_eq!(i(k), Lookup::None, "{k}");
    }
    let search_keys = [
        ("/", "search"),
        ("?", "rsearch"),
        ("n", "search_next"),
        ("N", "search_prev"),
        ("*", "search_selection_detect_word_boundaries"),
        ("A-*", "search_selection"),
        ("s", "select_regex"),
        ("S", "split_selection"),
        ("K", "keep_selections"),
        ("A-K", "remove_selections"),
        ("c", "change_selection"),
        ("A-c", "change_selection_noyank"),
    ];
    for (k, command) in search_keys {
        assert_eq!(n(k), Lookup::Command(command), "{k}");
        assert_eq!(s(k), Lookup::Command(command), "{k}");
        assert_eq!(i(k), Lookup::None, "{k}");
    }
}

#[test]
fn select_mode_inherits_normal_mode() {
    let keymap = builtin();
    let s = |k| keymap.lookup(Mode::Select, &keys(k));
    assert_eq!(s("v"), Lookup::Command("normal_mode"));
    assert_eq!(s("esc"), Lookup::Command("normal_mode"));
    assert_eq!(s("h"), Lookup::Command("move_char_left"));
    assert_eq!(s("g"), Lookup::Prefix);
    assert_eq!(s("g l"), Lookup::Command("goto_line_end"));
    assert_eq!(s("d"), Lookup::Command("delete_selection"));
    assert_eq!(s("ret"), Lookup::None);
    let normal: Vec<_> = keymap
        .bindings(Mode::Normal)
        .filter(|(keys, _)| keys.to_string() != "v")
        .collect();
    let select: Vec<_> = keymap
        .bindings(Mode::Select)
        .filter(|(keys, _)| keys.to_string() != "v")
        .collect();
    assert_eq!(normal, select);
}

#[test]
fn select_mode_takes_user_normal_bindings() {
    let keymap = resolve("[normal]\nq = \"undo\"\nu = \"redo\"\n").unwrap_or_default();
    assert_eq!(
        keymap.lookup(Mode::Select, &keys("q")),
        Lookup::Command("undo")
    );
    assert_eq!(
        keymap.lookup(Mode::Select, &keys("u")),
        Lookup::Command("redo")
    );
}

#[test]
fn select_table_overrides_and_unbinds() {
    let keymap =
        resolve("[normal]\nq = \"undo\"\n[select]\nq = \"redo\"\nu = \"\"\n\"g h\" = \"\"\n")
            .unwrap_or_default();
    let s = |k| keymap.lookup(Mode::Select, &keys(k));
    assert_eq!(s("q"), Lookup::Command("redo"));
    assert_eq!(s("u"), Lookup::None);
    assert_eq!(s("g h"), Lookup::None);
    assert_eq!(s("g l"), Lookup::Command("goto_line_end"));
    assert_eq!(s("v"), Lookup::Command("normal_mode"));
    let n = |k| keymap.lookup(Mode::Normal, &keys(k));
    assert_eq!(n("q"), Lookup::Command("undo"));
    assert_eq!(n("u"), Lookup::Command("undo"));
    assert_eq!(n("g h"), Lookup::Command("goto_line_start"));
    let keymap = resolve("[select]\nv = \"undo\"\n").unwrap_or_default();
    assert_eq!(
        keymap.lookup(Mode::Select, &keys("v")),
        Lookup::Command("undo")
    );
    let keymap = resolve("[select]\n\"v x\" = \"undo\"\n").unwrap_or_default();
    assert_eq!(keymap.lookup(Mode::Select, &keys("v")), Lookup::Prefix);
}

#[test]
fn select_overlap_with_an_inherited_binding_names_the_select_line() {
    assert_eq!(
        resolve("[select]\ng = \"undo\"\n").err(),
        Some(vec![format!(
            "{USER}:2: g and g h from built-in keymap overlap in select: a key cannot both run a command and start a longer sequence"
        )])
    );
    assert_eq!(
        resolve("[normal]\nq = \"undo\"\n[select]\n\"q w\" = \"redo\"\n").err(),
        Some(vec![format!(
            "{USER}:4: q w and q on line 2 overlap in select: a key cannot both run a command and start a longer sequence"
        )])
    );
}

#[test]
fn builtin_select_binding_gives_way_to_a_user_normal_binding() {
    let keymap = resolve("[normal]\n\"v x\" = \"undo\"\n").unwrap_or_default();
    assert_eq!(keymap.lookup(Mode::Normal, &keys("v")), Lookup::Prefix);
    assert_eq!(keymap.lookup(Mode::Select, &keys("v")), Lookup::Prefix);
    assert_eq!(
        keymap.lookup(Mode::Select, &keys("v x")),
        Lookup::Command("undo")
    );
}

#[test]
fn select_bindings_are_checked() {
    assert_eq!(
        resolve("[select]\n5 = \"undo\"\n\"\\\"\" = \"redo\"\nq = \"nope\"\n").err(),
        Some(vec![
            format!("{USER}:2: 5 is the count prefix in select mode"),
            format!("{USER}:3: \" is the register prefix in select mode"),
            format!("{USER}:4: no command named nope"),
        ])
    );
}

#[test]
fn lookup_gives_command_prefix_or_none() {
    let keymap = builtin();
    assert_eq!(keymap.lookup(Mode::Normal, &keys("g")), Lookup::Prefix);
    assert_eq!(keymap.lookup(Mode::Normal, &keys("g x")), Lookup::None);
    assert_eq!(keymap.lookup(Mode::Normal, &keys("g h h")), Lookup::None);
    assert_eq!(keymap.lookup(Mode::Normal, &keys("h h")), Lookup::None);
    assert_eq!(keymap.lookup(Mode::Normal, &keys("z")), Lookup::None);
    assert_eq!(keymap.lookup(Mode::Normal, &[]), Lookup::None);
    let ctrl_h = Key::new(KeyCode::Char('h'), Modifiers::CTRL);
    assert_eq!(keymap.lookup(Mode::Normal, &[ctrl_h]), Lookup::None);
}

#[test]
fn prefix_is_found_past_shorter_neighbours() {
    let keymap = resolve("[normal]\nf = \"undo\"\n\"g a b\" = \"redo\"\n\"g z\" = \"undo\"\n");
    let keymap = keymap.unwrap_or_default();
    assert_eq!(keymap.lookup(Mode::Normal, &keys("g")), Lookup::Prefix);
    assert_eq!(keymap.lookup(Mode::Normal, &keys("g a")), Lookup::Prefix);
    assert_eq!(
        keymap.lookup(Mode::Normal, &keys("g a b")),
        Lookup::Command("redo")
    );
    assert_eq!(keymap.lookup(Mode::Normal, &keys("g q")), Lookup::None);
    assert_eq!(keymap.lookup(Mode::Normal, &keys("g a c")), Lookup::None);
}

#[test]
fn user_bindings_override_defaults() {
    let keymap = resolve("[normal]\nu = \"redo\"\ng = \"undo\"\nU = \"\"\n").unwrap_or_default();
    assert_eq!(
        keymap.lookup(Mode::Normal, &keys("u")),
        Lookup::Command("redo")
    );
    assert_eq!(
        keymap.lookup(Mode::Normal, &keys("g")),
        Lookup::Command("undo")
    );
    assert_eq!(keymap.lookup(Mode::Normal, &keys("g h")), Lookup::None);
    assert_eq!(keymap.lookup(Mode::Normal, &keys("U")), Lookup::None);
    assert_eq!(
        keymap.lookup(Mode::Normal, &keys("home")),
        Lookup::Command("goto_line_start")
    );
}

#[test]
fn unknown_command_has_file_and_line() {
    assert_eq!(
        resolve("[normal]\nh = \"move_char_left\"\nw = \"move_wrod\"\n").err(),
        Some(vec![format!("{USER}:3: no command named move_wrod")])
    );
}

#[test]
fn unknown_mode_has_file_and_line() {
    assert_eq!(
        resolve("[normal]\nh = \"undo\"\n\n[visual]\nx = \"undo\"\n").err(),
        Some(vec![format!(
            "{USER}:4: no mode named visual, use normal, select, insert, panel or git-log"
        )])
    );
}

#[test]
fn every_problem_is_reported_and_the_keymap_rejected() {
    assert_eq!(
        resolve("[normal]\nw = \"nope\"\n[Insert]\n[insert]\nx = \"also_nope\"\n").err(),
        Some(vec![
            format!("{USER}:2: no command named nope"),
            format!("{USER}:3: no mode named Insert, use normal, select, insert, panel or git-log"),
            format!("{USER}:5: no command named also_nope"),
        ])
    );
}

#[test]
fn empty_registry_rejects_every_binding() {
    let editor = Editor::new();
    let resolved = Keymap::resolve(
        &keymap::defaults(),
        &KeymapFile::default(),
        editor.registry(),
    );
    assert_eq!(resolved.map_err(|errors| errors.len()).err(), Some(351));
}

#[test]
fn bindings_cannot_start_with_the_register_prefix() {
    assert_eq!(
        resolve("[normal]\n\"\\\"\" = \"undo\"\n[insert]\n\"C-r a\" = \"undo\"\nC-a = \"undo\"\n")
            .err(),
        Some(vec![
            format!("{USER}:2: \" is the register prefix in normal mode"),
            format!("{USER}:4: C-r is the register prefix in insert mode"),
        ])
    );
}

#[test]
fn normal_mode_bindings_cannot_start_with_a_digit() {
    assert_eq!(
        resolve("[normal]\nh = \"undo\"\n5 = \"redo\"\n\"0 x\" = \"undo\"\n").err(),
        Some(vec![
            format!("{USER}:3: 5 is the count prefix in normal mode"),
            format!("{USER}:4: 0 is the count prefix in normal mode"),
        ])
    );
    let keymap = resolve("[normal]\n\"g 5\" = \"undo\"\nC-5 = \"redo\"\n[insert]\n5 = \"undo\"\n");
    let keymap = keymap.unwrap_or_default();
    assert_eq!(
        keymap.lookup(Mode::Normal, &keys("g 5")),
        Lookup::Command("undo")
    );
    assert_eq!(
        keymap.lookup(Mode::Normal, &keys("C-5")),
        Lookup::Command("redo")
    );
    assert_eq!(
        keymap.lookup(Mode::Insert, &keys("5")),
        Lookup::Command("undo")
    );
}

#[test]
fn the_git_log_layer_is_checked() {
    assert_eq!(
        resolve("[git-log]\n5 = \"undo\"\n\"\\\"\" = \"redo\"\nq = \"nope\"\n").err(),
        Some(vec![
            format!("{USER}:2: 5 is the count prefix in the git log"),
            format!("{USER}:3: \" is the register prefix in the git log"),
            format!("{USER}:4: no command named nope"),
        ])
    );
    let keymap = resolve("[git-log]\nret = \"\"\nq = \"git_log_order\"\n").unwrap_or_default();
    let g = |k| keymap.lookup_git_log(&keys(k));
    assert_eq!(g("ret"), Lookup::None);
    assert_eq!(g("q"), Lookup::Command("git_log_order"));
    assert_eq!(g("y"), Lookup::Command("git_log_copy_hash"));
    assert_eq!(
        keymap.lookup(Mode::Normal, &keys("y")),
        Lookup::Command("yank")
    );
}

#[test]
fn redesigned_keys_run_their_commands() {
    let keymap = builtin();
    let n = |k| keymap.lookup(Mode::Normal, &keys(k));
    let i = |k| keymap.lookup(Mode::Insert, &keys(k));
    let g = |k| keymap.lookup_git_log(&keys(k));
    let normal = [
        ("space g c", "git_commit"),
        ("space g P", "git_push"),
        ("space g ret", "git_continue"),
        ("m g", "git_select_hunk"),
        ("] x", "git_conflict_next"),
        ("[ x", "git_conflict_prev"),
        ("] l", "next_location"),
        ("[ l", "prev_location"),
        ("] b", "buffer_next"),
        ("[ b", "buffer_previous"),
        ("g n", "buffer_next"),
        ("space x", "buffer_close"),
        ("space Y", "copy_location"),
        ("space =", "format"),
        ("space h", "dashboard"),
        ("space J", "save_selection"),
        ("C-w left", "jump_view_left"),
        ("C-w right", "jump_view_right"),
        ("space t w", "toggle_soft_wrap"),
        ("space t b", "toggle_code_blocks"),
        ("space t d", "toggle_inline_diagnostics"),
        ("space t c", "toggle_color_preview"),
        ("space t i", "toggle_inlay_hints"),
        ("space t m", "toggle_markdown_view"),
        ("space t s", "toggle_agent_status"),
        ("space t t", "toggle_agent_tasks_box"),
        ("space A", "code_lens"),
        ("space C", "call_hierarchy"),
        ("space T", "type_hierarchy"),
    ];
    for (k, command) in normal {
        assert_eq!(n(k), Lookup::Command(command), "{k}");
    }
    assert_eq!(n("space g"), Lookup::Prefix);
    assert_eq!(n("space t"), Lookup::Prefix);
    assert_eq!(n("space i"), Lookup::Prefix);
    assert_eq!(n("space w"), Lookup::None);
    assert_eq!(n("space G"), Lookup::None);
    assert_eq!(n("] q"), Lookup::None);
    assert_eq!(n("[ q"), Lookup::None);
    assert_eq!(i("C-space"), Lookup::Command("completion"));
    assert_eq!(i("C-x"), Lookup::Command("completion"));
    assert_eq!(i("C-k"), Lookup::Command("signature_help"));
    assert_eq!(
        keymap.lookup_panel(&keys("C-n")),
        Lookup::Command("panel_down")
    );
    assert_eq!(
        keymap.lookup_panel(&keys("C-p")),
        Lookup::Command("panel_up")
    );
    assert_eq!(g("ret"), Lookup::Command("git_log_details"));
    assert_eq!(g("p"), Lookup::Command("git_log_branches"));
    assert_eq!(g("P"), Lookup::Command("git_log_filter"));
    assert_eq!(g("j"), Lookup::None);
}

type Tables = BTreeMap<String, BTreeSet<(String, String)>>;

/// The `Keys` and `Command` cells of every table row under a heading
/// that names a keymap table as `` (`[name]`) ``, up to the next `##`
/// heading that names none.
fn documented_bindings(text: &str) -> Tables {
    let mut tables = Tables::new();
    let mut table: Option<String> = None;
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            table = heading
                .split_once("(`[")
                .and_then(|(_, rest)| rest.split_once("]`)"))
                .map(|(name, _)| name.to_owned());
            continue;
        }
        let Some(name) = &table else {
            continue;
        };
        let cells = cells(line);
        if cells.len() < 4 || !cells[0].is_empty() || cells[1].starts_with("---") {
            continue;
        }
        let commands = quoted(&cells[2]);
        let [command] = commands.as_slice() else {
            continue;
        };
        for typed in quoted(&cells[1]) {
            let parsed = KeySequence::parse(&typed);
            assert!(parsed.is_ok(), "{name}: {typed}: {parsed:?}");
            let keys = parsed.map_or_default(|keys| keys.to_string());
            let fresh = tables
                .entry(name.clone())
                .or_default()
                .insert((keys, command.clone()));
            assert!(fresh, "{name}: {typed} listed twice");
        }
    }
    tables
}

fn keymap_doc() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/keymap.md");
    let text = std::fs::read_to_string(&path);
    assert!(text.is_ok(), "{}: {text:?}", path.display());
    text.unwrap_or_default()
}

/// The Markdown code spans of a cell; a span that holds a backtick is
/// fenced by two and padded with spaces.
fn quoted(cell: &str) -> Vec<String> {
    let mut spans = Vec::new();
    let mut rest = cell;
    while let Some((_, tail)) = rest.split_once('`') {
        let (fence, tail) = tail
            .strip_prefix('`')
            .map_or(("`", tail), |tail| ("``", tail));
        let Some((span, tail)) = tail.split_once(fence) else {
            break;
        };
        let padded = span.strip_prefix(' ').and_then(|s| s.strip_suffix(' '));
        spans.push(padded.unwrap_or(span).to_owned());
        rest = tail;
    }
    spans
}

#[test]
fn quoted_reads_code_spans() {
    assert_eq!(quoted("`a`, `C-b` (x)"), ["a", "C-b"]);
    assert_eq!(quoted("`~` / `` ` `` / `` A-` ``"), ["~", "`", "A-`"]);
    assert_eq!(quoted("none"), Vec::<String>::new());
}

/// A table line cut at its `|`; `\|` is a `|` inside a cell.
fn cells(line: &str) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut parts = line.split('|').peekable();
    while let Some(part) = parts.next() {
        let escaped = part.strip_suffix('\\').filter(|_| parts.peek().is_some());
        if let Some(cell) = cells.last_mut() {
            cell.push_str(escaped.unwrap_or(part));
            if escaped.is_some() {
                cell.push('|');
            }
        }
        if escaped.is_none() && parts.peek().is_some() {
            cells.push(String::new());
        }
    }
    cells.iter().map(|cell| cell.trim().to_owned()).collect()
}

#[test]
fn cells_keep_escaped_bars() {
    assert_eq!(cells("| `a` | b |"), ["", "`a`", "b", ""]);
    assert_eq!(cells(r"| `A-\|` | b |"), ["", "`A-|`", "b", ""]);
}

/// The cells of the rows of the table headed by `header` under the
/// heading that starts with `heading`, up to the next heading.
fn table_rows(text: &str, heading: &str, header: &str) -> Vec<Vec<String>> {
    let mut inside = false;
    let mut table: Option<String> = None;
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') {
            inside = line
                .trim_start_matches('#')
                .trim_start()
                .starts_with(heading);
            continue;
        }
        let cells = cells(line);
        if cells.len() < 4 || !cells[0].is_empty() {
            table = None;
            continue;
        }
        let Some(first) = &table else {
            table = Some(cells[1].clone());
            continue;
        };
        if inside && first == header && !cells[1].starts_with("---") {
            rows.push(cells[1..cells.len() - 1].to_vec());
        }
    }
    rows
}

#[test]
fn the_keymap_doc_lists_every_default_binding() {
    let documented = documented_bindings(&keymap_doc());
    let defaults: Tables = keymap::defaults()
        .modes
        .iter()
        .map(|table| {
            let bindings = table
                .bindings
                .iter()
                .filter_map(|binding| {
                    let command = binding.command.clone()?;
                    Some((binding.keys.to_string(), command))
                })
                .collect();
            (table.mode.clone(), bindings)
        })
        .collect();
    for (name, bindings) in &defaults {
        let listed = documented.get(name).cloned().unwrap_or_default();
        let missing: Vec<_> = bindings.difference(&listed).collect();
        let extra: Vec<_> = listed.difference(bindings).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "[{name}] missing from docs/keymap.md: {missing:?}; not bound: {extra:?}"
        );
    }
    let unknown: Vec<_> = documented
        .keys()
        .filter(|name| !defaults.contains_key(*name))
        .collect();
    assert!(unknown.is_empty(), "{unknown:?}");
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Argument {
    None,
    Optional,
    Required,
}

type Typed = BTreeMap<String, (Vec<String>, Argument)>;

/// The `Command` and `Short` cells of the typed commands table: each
/// `` `name` `` of the first cell, split on ` / `, is followed by its
/// argument, `[`…`]` when optional.
fn documented_typed_commands(text: &str) -> Typed {
    let mut typed = Typed::new();
    for cells in table_rows(text, "Typed commands", "Command") {
        let aliases = quoted(&cells[1]);
        for entry in cells[0].split(" / ") {
            let entry = entry.trim();
            let parts: Vec<&str> = entry.splitn(3, '`').collect();
            let ["", name, rest] = parts.as_slice() else {
                panic!("typed commands: no `name` in {entry:?}")
            };
            let rest = rest.trim();
            let argument = if rest.is_empty() {
                Argument::None
            } else if rest.starts_with('[') {
                Argument::Optional
            } else {
                Argument::Required
            };
            let fresh = typed
                .insert((*name).to_owned(), (aliases.clone(), argument))
                .is_none();
            assert!(fresh, "typed commands: {name} listed twice");
        }
    }
    typed
}

#[test]
fn the_keymap_doc_lists_every_typed_command() {
    let documented = documented_typed_commands(&keymap_doc());
    let commands: Typed = typed_commands()
        .iter()
        .map(|command| {
            let aliases = command.aliases.iter().map(|&a| a.to_owned()).collect();
            let argument = match command.args {
                ArgKind::None => Argument::None,
                ArgKind::Optional(_) => Argument::Optional,
                ArgKind::Required(_) => Argument::Required,
            };
            (command.name.to_owned(), (aliases, argument))
        })
        .collect();
    let missing: Vec<_> = commands
        .iter()
        .filter(|(name, _)| !documented.contains_key(*name))
        .collect();
    let extra: Vec<_> = documented
        .keys()
        .filter(|name| !commands.contains_key(*name))
        .collect();
    let differing: Vec<_> = commands
        .iter()
        .filter_map(|(name, code)| {
            let listed = documented.get(name)?;
            (listed != code).then_some((name, code, listed))
        })
        .collect();
    assert!(
        missing.is_empty() && extra.is_empty() && differing.is_empty(),
        "typed commands missing from docs/keymap.md: {missing:?}; not commands: {extra:?}; \
         (name, code, docs/keymap.md) differing: {differing:?}"
    );
}

/// The row of the picker actions table in `docs/keymap.md` that lists
/// the kind's keys, by its first cell up to ` (`.
fn picker_row(kind: &PickerKind) -> &'static str {
    match kind {
        PickerKind::Files { .. } => "Files",
        PickerKind::AgentFile { .. } => "File for the prompt",
        PickerKind::Agents => "Conversations",
        PickerKind::AgentTasks { .. } => "Tasks in the background",
        PickerKind::AgentChoice { .. } => "Choice",
        PickerKind::AgentPlanMode { .. } => "Modes for a plan",
        PickerKind::AgentAccount => "Claude account",
        PickerKind::Buffers => "Tabs",
        PickerKind::Commands { .. } => "Commands",
        PickerKind::Jumps | PickerKind::Marks => "Jumps",
        PickerKind::Projects => "Projects",
        PickerKind::Locations { .. } => "Locations, references",
        PickerKind::CodeActions => "Code actions",
        PickerKind::CodeLenses => "Code lenses",
        PickerKind::Hierarchy { .. } => "Hierarchies",
        PickerKind::Symbols { .. } | PickerKind::WorkspaceSymbols { .. } => "Symbols",
        PickerKind::Grep { .. } => "Project search",
        PickerKind::GitStatus { .. } => "Git status",
        PickerKind::Replace { .. } => "Replace review",
        PickerKind::CommitFiles { .. } => "Commit files",
        PickerKind::Review { .. } => "Agent review",
        PickerKind::Refs { .. } => "Branches",
        PickerKind::Remotes { .. } => "Remotes",
        PickerKind::Stashes { .. } => "Stashes",
        PickerKind::ServerMessages => "Language servers",
        PickerKind::Line { .. } | PickerKind::Prefixes => "Line, prefixes",
    }
}

fn picker_kinds() -> Vec<PickerKind> {
    let document = Editor::new().open_document(Rope::from(""), None);
    let root = std::path::PathBuf::from("/c/glyph");
    let id = ObjectId::parse(&"0".repeat(40));
    assert!(id.is_some());
    vec![
        PickerKind::Files { root: root.clone() },
        PickerKind::AgentFile { root: root.clone() },
        PickerKind::Agents,
        PickerKind::AgentTasks { conversation: 1 },
        PickerKind::AgentChoice {
            id: String::new(),
            title: String::new(),
            several: true,
        },
        PickerKind::AgentPlanMode { id: String::new() },
        PickerKind::AgentAccount,
        PickerKind::Buffers,
        PickerKind::Review {
            range: ReviewRange::Reviewed,
        },
        PickerKind::Commands {
            count: None,
            register: None,
        },
        PickerKind::Jumps,
        PickerKind::Marks,
        PickerKind::Projects,
        PickerKind::Locations {
            title: "references",
        },
        PickerKind::CodeActions,
        PickerKind::CodeLenses,
        PickerKind::Hierarchy {
            view: HierarchyView::Incoming,
        },
        PickerKind::Refs {
            mode: RefsMode::Jump,
        },
        PickerKind::Refs {
            mode: RefsMode::Filter,
        },
        PickerKind::Refs {
            mode: RefsMode::Switch {
                root: root.clone(),
                commit: None,
            },
        },
        PickerKind::GitStatus { root: root.clone() },
        PickerKind::Remotes {
            root: root.clone(),
            branch: "main".to_owned(),
        },
        PickerKind::Stashes { root: root.clone() },
        PickerKind::Symbols { document },
        PickerKind::WorkspaceSymbols { document },
        PickerKind::Grep {
            root: root.clone(),
            options: GrepOptions::default(),
            frozen: None,
        },
        PickerKind::Replace {
            pattern: "a".to_owned(),
            with: "b".to_owned(),
        },
        PickerKind::Line { document },
        PickerKind::Prefixes,
        PickerKind::ServerMessages,
        PickerKind::CommitFiles {
            root,
            id: id.unwrap_or_else(|| unreachable!()),
            title: String::new(),
        },
    ]
}

#[test]
fn the_keymap_doc_lists_every_picker_action() {
    let mut rows: BTreeMap<String, BTreeSet<Key>> = BTreeMap::new();
    for cells in table_rows(&keymap_doc(), "Pickers", "Picker") {
        let name = cells[0].split(" (").next().unwrap_or_default();
        let keys: BTreeSet<Key> = quoted(&cells[1])
            .iter()
            .filter_map(|typed| KeySequence::parse(typed).ok())
            .filter_map(|seq| match seq.keys() {
                [key] => Some(*key),
                _ => None,
            })
            .collect();
        rows.insert(name.to_owned(), keys);
    }
    let mut used = BTreeSet::new();
    for kind in picker_kinds() {
        let row = picker_row(&kind);
        used.insert(row);
        let listed = rows.get(row).cloned().unwrap_or_default();
        let missing: Vec<String> = kind
            .actions()
            .iter()
            .chain(kind.agent_actions())
            .filter(|action| !listed.contains(&action.key))
            .map(|action| action.key.to_string())
            .collect();
        assert!(
            missing.is_empty(),
            "{kind:?}: keys missing from its row {row:?} of docs/keymap.md: {missing:?}"
        );
    }
    let unused: Vec<_> = rows
        .keys()
        .filter(|row| !used.contains(row.as_str()))
        .collect();
    assert!(unused.is_empty(), "rows of no picker kind: {unused:?}");
}

fn doc_tokens(cells: &[String]) -> BTreeSet<String> {
    quoted(cells.first().map_or("", String::as_str))
        .iter()
        .flat_map(|keys| {
            keys.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn the_keymap_doc_lists_the_explorer_keys_its_help_lists() {
    let documented: BTreeSet<String> = table_rows(&keymap_doc(), "Explorer", "Keys")
        .iter()
        .flat_map(|cells| doc_tokens(cells))
        .filter(|key| key != "?")
        .collect();
    let help: BTreeSet<String> = glyph_editor::explorer::EXPLORER_KEYS
        .iter()
        .chain(glyph_editor::explorer::EXPLORER_AGENT_KEYS)
        .flat_map(|(keys, _)| keys.split_whitespace().map(str::to_owned))
        .collect();
    let missing: Vec<_> = help.difference(&documented).collect();
    let extra: Vec<_> = documented.difference(&help).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "explorer keys missing from docs/keymap.md: {missing:?}; not in the explorer's key list: {extra:?}"
    );
}

#[test]
fn the_keymap_doc_lists_the_dashboard_row_keys() {
    let mut editor = Editor::with_builtin_commands();
    editor.show_dashboard();
    let menu: BTreeSet<String> = editor.dashboard().map_or_default(|dashboard| {
        dashboard
            .menu()
            .iter()
            .map(|row| row.key.to_string())
            .collect()
    });
    assert!(!menu.is_empty());
    let rows = table_rows(&keymap_doc(), "Dashboard", "Keys");
    let row = rows.iter().find(|cells| {
        cells
            .get(1)
            .is_some_and(|what| what.starts_with("Run that row"))
    });
    let documented: BTreeSet<String> = row
        .map_or_default(|cells| doc_tokens(cells))
        .into_iter()
        .filter(|key| key != "1" && key != "9")
        .collect();
    assert_eq!(
        documented, menu,
        "docs/keymap.md, the dashboard's \"Run that row\" keys"
    );
}

#[test]
fn a_default_select_binding_never_gives_way_to_a_default_normal_one() {
    let editor = Editor::with_builtin_commands();
    let defaults = user("[normal]\n\"v x\" = \"undo\"\n[select]\nv = \"normal_mode\"\n");
    let resolved = Keymap::resolve(&defaults, &user(""), editor.registry());
    let errors: Vec<String> = resolved
        .err()
        .unwrap_or_default()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        errors,
        [format!(
            "{USER}:4: v and v x on line 2 overlap in select: a key cannot both run a command and start a longer sequence"
        )]
    );
}

#[test]
fn a_keymap_without_bindings_is_empty() {
    assert!(Keymap::default().is_empty());
    assert!(!builtin().is_empty());
}
