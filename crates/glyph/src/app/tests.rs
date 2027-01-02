use super::*;
use glyph_core::Rope;

mod agents;
mod files;
mod git;
mod harness;
mod input;
mod jobs;
mod pointer;
mod remote;
mod search;
mod session;
mod switch;
mod windows;

#[test]
fn the_input_method_takes_text_prompts_only() {
    use glyph_editor::{SearchKind, ShellAction, TagAction};

    for kind in [
        PromptKind::Command,
        PromptKind::Search(SearchKind::Forward),
        PromptKind::Shell(ShellAction::Pipe),
        PromptKind::SurroundTag(TagAction::Add),
        PromptKind::Rename,
        PromptKind::Branch,
        PromptKind::Answer,
    ] {
        assert!(ime_prompt(&kind), "{kind:?}");
    }
    for kind in [
        PromptKind::Quit { save: true },
        PromptKind::Recover,
        PromptKind::FileQuestion,
        PromptKind::GitAbort,
        PromptKind::Secret,
    ] {
        assert!(!ime_prompt(&kind), "{kind:?}");
    }
}

#[test]
fn line_height_is_the_font_size_times_the_factor() {
    for (size, factor, height) in [
        (11.5, 1.2, 14.0),
        (14.0, 1.2, 17.0),
        (6.0, 1.2, 7.0),
        (72.0, 1.2, 86.0),
        (11.5, 1.4, 16.0),
        (11.5, 2.0, 23.0),
        (6.0, 1.0, 6.0),
    ] {
        assert!(
            (line_height(size, factor) - height).abs() < f32::EPSILON,
            "{size} × {factor}"
        );
    }
}

#[test]
fn config_maps_to_text_settings() {
    let config = Config {
        font_family: "Iosevka".to_owned(),
        font_size: 16.0,
        tab_width: 2,
        ligatures: false,
        ..Config::defaults()
    };
    assert_eq!(
        text_settings(&config),
        TextSettings {
            family: "Iosevka".to_owned(),
            font_size: 16.0,
            line_height: 19.0,
            tab_width: 2,
            ligatures: false,
        }
    );
    assert!(text_settings(&Config::defaults()).ligatures);
    assert!((text_settings(&Config::defaults()).line_height - 14.0).abs() < f32::EPSILON);
    let tall = Config {
        line_height: 1.5,
        ..config
    };
    assert!((text_settings(&tall).line_height - 24.0).abs() < f32::EPSILON);
}

#[test]
fn default_colors_are_the_default_theme() {
    assert_eq!(
        theme(&Colors::default(), &BTreeMap::new()),
        Theme::default()
    );
    let defaults = Settings::defaults();
    assert_eq!(
        theme(&defaults.config.colors, &BTreeMap::new()),
        Theme::default()
    );
}

#[test]
fn jump_labels_follow_the_config_on_start_and_reload() {
    let mut editor = Editor::with_builtin_commands();
    let mut config = Config::defaults();
    apply_settings(&mut editor, &config, &Host::of_process());
    assert_eq!(editor.jump_labels(), config.jump_labels.as_slice());
    config.jump_labels = vec!['a', 'o', 'e'];
    apply_settings(&mut editor, &config, &Host::of_process());
    assert_eq!(editor.jump_labels(), ['a', 'o', 'e']);
}

#[test]
fn search_labels_follow_the_config_on_start_and_reload() {
    let mut editor = Editor::with_builtin_commands();
    let mut config = Config::defaults();
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(!editor.search_labels());
    config.search_labels = true;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.search_labels());
}

#[test]
fn code_blocks_follow_the_config_on_start_and_reload() {
    let mut editor = Editor::with_builtin_commands();
    let mut config = Config::defaults();
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.code_blocks_on());
    config.code_blocks = false;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(!editor.code_blocks_on());
}

#[test]
fn inline_diagnostics_come_from_the_config_and_reload_keeps_the_toggle() {
    let mut editor = Editor::with_builtin_commands();
    let mut config = Config::defaults();
    apply_settings(&mut editor, &config, &Host::of_process());
    assert_eq!(editor.inline_diagnostics(), InlineDiagnostics::default());
    config.diagnostics = glyph_config::Diagnostics {
        cursor_line: Threshold::Hint,
        other_lines: Threshold::Error,
        end_of_line: Threshold::Off,
    };
    editor.set_inline_diagnostics_shown(false);
    apply_settings(&mut editor, &config, &Host::of_process());
    assert_eq!(
        editor.inline_diagnostics(),
        InlineDiagnostics {
            cursor_line: Some(Severity::Hint),
            other_lines: Some(Severity::Error),
            end_of_line: None,
        }
    );
    assert!(!editor.inline_diagnostics_shown());
    config.diagnostics.other_lines = Threshold::Info;
    config.diagnostics.cursor_line = Threshold::Warning;
    assert_eq!(
        inline_diagnostics(&config).other_lines,
        Some(Severity::Info)
    );
    assert_eq!(
        inline_diagnostics(&config).cursor_line,
        Some(Severity::Warning)
    );
}

#[test]
fn breadcrumb_symbols_are_kept_unless_breadcrumbs_are_off() {
    let mut editor = Editor::with_builtin_commands();
    let mut config = Config::defaults();
    assert!(!editor.breadcrumbs_on());
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.breadcrumbs_on());
    config.breadcrumbs = Breadcrumbs::Symbols;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.breadcrumbs_on());
    config.breadcrumbs = Breadcrumbs::Off;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(!editor.breadcrumbs_on());
}

#[test]
fn color_preview_comes_from_the_config_and_reload_keeps_the_toggle() {
    let mut editor = Editor::with_builtin_commands();
    let mut config = Config::defaults();
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.color_preview());
    config.color_preview = false;
    editor.set_color_preview_shown(false);
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(!editor.color_preview());
    assert!(!editor.color_preview_shown());
}

#[test]
fn the_status_of_the_agent_comes_from_the_config_and_reload_keeps_the_toggle() {
    let mut editor = Editor::with_builtin_commands();
    let mut config = Config::defaults();
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.agent_status_on());
    config.agent_status = false;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(!editor.agent_status_on());
    editor
        .run(
            "toggle_agent_status",
            glyph_editor::Invocation::new(Instant::now()),
        )
        .expect("toggled");
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.agent_status_on());
}

#[test]
fn the_box_with_the_tasks_comes_from_the_config_and_reload_keeps_the_toggle() {
    let mut editor = Editor::with_builtin_commands();
    let mut config = Config::defaults();
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.agent_tasks_box_on());
    config.agent_tasks_box = false;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(!editor.agent_tasks_box_on());
    editor
        .run(
            "toggle_agent_tasks_box",
            glyph_editor::Invocation::new(Instant::now()),
        )
        .expect("toggled");
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.agent_tasks_box_on());
}

#[test]
fn inlay_hints_come_from_the_config_and_a_new_value_ends_the_toggle() {
    let mut editor = Editor::with_builtin_commands();
    let mut config = Config::defaults();
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(!editor.inlay_hints());
    editor.set_inlay_hints_toggled(Some(true));
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.inlay_hints(), "a reload keeps the toggle");
    config.lsp.inlay_hints = true;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert_eq!(editor.inlay_hints_toggled(), None);
    assert!(editor.inlay_hints());
    config.lsp.inlay_hints = false;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(!editor.inlay_hints());
}

#[test]
fn panel_settings_come_from_the_config() {
    assert_eq!(
        panel_settings(&Config::defaults()),
        PanelSettings::default()
    );
    let config = Config {
        panels: glyph_config::Panels {
            left_size: 20,
            right_size: 50,
            bottom_size: 8,
            problems: PanelDock::Left,
            locations: PanelDock::Right,
            preview_panel_selection: false,
        },
        ..Config::defaults()
    };
    assert_eq!(
        panel_settings(&config),
        PanelSettings {
            left_size: 20,
            right_size: 50,
            bottom_size: 8,
            problems: DockSide::Left,
            locations: DockSide::Right,
            preview: false,
        }
    );
}

#[test]
fn drawing_options_come_from_the_config() {
    assert_eq!(options(&Config::defaults()), Options::default());
    let config = Config {
        line_numbers: LineNumbers::Relative,
        tab_bar: TabBar::Always,
        ..Config::defaults()
    };
    assert_eq!(
        options(&config),
        Options {
            line_numbers: UiLineNumbers::Relative,
            tab_bar: TabBarMode::Always,
            breadcrumbs: BreadcrumbsMode::Full,
            picker_hints: true,
            icons: true,
        }
    );
    let config = Config {
        line_numbers: LineNumbers::Off,
        tab_bar: TabBar::Never,
        breadcrumbs: Breadcrumbs::Off,
        picker_hints: false,
        icons: false,
        ..Config::defaults()
    };
    assert_eq!(
        options(&config),
        Options {
            line_numbers: UiLineNumbers::Off,
            tab_bar: TabBarMode::Never,
            breadcrumbs: BreadcrumbsMode::Off,
            picker_hints: false,
            icons: false,
        }
    );
    for (mode, shown) in [
        (Breadcrumbs::File, BreadcrumbsMode::File),
        (Breadcrumbs::Symbols, BreadcrumbsMode::Symbols),
    ] {
        let config = Config {
            breadcrumbs: mode,
            ..Config::defaults()
        };
        assert_eq!(options(&config).breadcrumbs, shown);
    }
    assert_eq!(
        options(&Config {
            tab_bar: TabBar::Multiple,
            line_numbers: LineNumbers::Absolute,
            ..Config::defaults()
        }),
        Options::default()
    );
}

#[test]
fn syntax_styles_map_by_name() {
    let syntax = BTreeMap::from([
        (
            "keyword".to_owned(),
            glyph_config::SyntaxStyle::from(Color::rgba(1, 2, 3, 4)),
        ),
        (
            "constant".to_owned(),
            glyph_config::SyntaxStyle {
                color: None,
                bold: true,
                italic: true,
            },
        ),
    ]);
    let theme = theme(&Colors::default(), &syntax);
    assert_eq!(
        theme.syntax_style("keyword.control"),
        Some(glyph_ui::SyntaxStyle::from(Rgba::new(1, 2, 3, 4)))
    );
    assert_eq!(
        theme.syntax_style("constant"),
        Some(glyph_ui::SyntaxStyle {
            color: None,
            bold: true,
            italic: true,
        })
    );
    assert_eq!(theme.syntax.len(), 2);
}

#[test]
#[allow(clippy::too_many_lines)]
fn each_color_maps_to_its_theme_field() {
    let colors = Colors {
        background: Color::rgba(1, 0, 0, 1),
        foreground: Color::rgba(2, 0, 0, 2),
        current_line: Color::rgba(3, 0, 0, 3),
        selection: Color::rgba(4, 0, 0, 4),
        search_hit: Color::rgba(9, 0, 0, 9),
        cursor: Color::rgba(5, 0, 0, 5),
        secondary_cursor: Color::rgba(6, 0, 0, 6),
        status_background: Color::rgba(7, 0, 0, 7),
        status_foreground: Color::rgba(8, 0, 0, 8),
        status_inactive_foreground: Color::rgba(16, 0, 0, 16),
        separator: Color::rgba(17, 0, 0, 17),
        border: Color::rgba(66, 0, 0, 66),
        error: Color::rgba(10, 0, 0, 10),
        warning: Color::rgba(11, 0, 0, 11),
        info: Color::rgba(12, 0, 0, 12),
        hint: Color::rgba(13, 0, 0, 13),
        picker_background: Color::rgba(14, 0, 0, 14),
        picker_group: Color::rgba(93, 0, 0, 93),
        picker_match: Color::rgba(15, 0, 0, 15),
        tree_guide: Color::rgba(94, 0, 0, 94),
        gutter_background: Color::rgba(65, 0, 0, 65),
        line_number: Color::rgba(18, 0, 0, 18),
        line_number_current: Color::rgba(19, 0, 0, 19),
        mark: Color::rgba(20, 0, 0, 20),
        scrollbar: Color::rgba(21, 0, 0, 21),
        scrollbar_focused: Color::rgba(22, 0, 0, 22),
        scrollbar_hit: Color::rgba(23, 0, 0, 23),
        popup_background: Color::rgba(24, 0, 0, 24),
        markup_heading: Color::rgba(26, 0, 0, 26),
        markup_code: Color::rgba(27, 0, 0, 27),
        markup_link: Color::rgba(28, 0, 0, 28),
        signature_active: Color::rgba(29, 0, 0, 29),
        explorer_dir: Color::rgba(30, 0, 0, 30),
        explorer_error: Color::rgba(31, 0, 0, 31),
        panel_background: Color::rgba(32, 0, 0, 32),
        git_lane_1: Color::rgba(33, 0, 0, 33),
        git_lane_2: Color::rgba(34, 0, 0, 34),
        git_lane_3: Color::rgba(35, 0, 0, 35),
        git_lane_4: Color::rgba(36, 0, 0, 36),
        git_lane_5: Color::rgba(37, 0, 0, 37),
        git_lane_6: Color::rgba(38, 0, 0, 38),
        git_lane_7: Color::rgba(39, 0, 0, 39),
        git_lane_8: Color::rgba(40, 0, 0, 40),
        git_head: Color::rgba(41, 0, 0, 41),
        git_branch: Color::rgba(42, 0, 0, 42),
        git_remote: Color::rgba(43, 0, 0, 43),
        git_tag: Color::rgba(44, 0, 0, 44),
        diff_added: Color::rgba(45, 0, 0, 45),
        diff_changed: Color::rgba(46, 0, 0, 46),
        diff_deleted: Color::rgba(47, 0, 0, 47),
        diff_added_background: Color::rgba(48, 0, 0, 48),
        diff_added_word: Color::rgba(49, 0, 0, 49),
        diff_deleted_background: Color::rgba(50, 0, 0, 50),
        diff_deleted_word: Color::rgba(51, 0, 0, 51),
        conflict: Color::rgba(52, 0, 0, 52),
        conflict_ours_background: Color::rgba(53, 0, 0, 53),
        conflict_theirs_background: Color::rgba(54, 0, 0, 54),
        conflict_base_background: Color::rgba(55, 0, 0, 55),
        code_block_1: Color::rgba(56, 0, 0, 56),
        code_block_2: Color::rgba(57, 0, 0, 57),
        code_block_3: Color::rgba(58, 0, 0, 58),
        code_block_4: Color::rgba(59, 0, 0, 59),
        code_block_scope: Color::rgba(60, 0, 0, 60),
        agent_prompt: Color::rgba(95, 0, 0, 95),
        agent_prompt_background: Color::rgba(96, 0, 0, 96),
        agent_call_background: Color::rgba(101, 0, 0, 101),
        agent_question_background: Color::rgba(97, 0, 0, 97),
        agent_command_background: Color::rgba(98, 0, 0, 98),
        agent_done: Color::rgba(99, 0, 0, 99),
        agent_muted: Color::rgba(100, 0, 0, 100),
        agent_status_background: Color::rgba(102, 0, 0, 102),
        jump_label: Color::rgba(61, 0, 0, 61),
        jump_label_background: Color::rgba(62, 0, 0, 62),
        jump_label_preview: Color::rgba(63, 0, 0, 63),
        jump_target: Color::rgba(64, 0, 0, 64),
        snippet_tabstop: Color::rgba(90, 0, 0, 90),
        inlay_foreground: Color::rgba(91, 0, 0, 91),
        inlay_background: Color::rgba(92, 0, 0, 92),
        file_icon: Color::rgba(67, 0, 0, 67),
        file_icon_rust: Color::rgba(68, 0, 0, 68),
        file_icon_config: Color::rgba(69, 0, 0, 69),
        file_icon_json: Color::rgba(70, 0, 0, 70),
        file_icon_markdown: Color::rgba(71, 0, 0, 71),
        file_icon_shell: Color::rgba(72, 0, 0, 72),
        file_icon_python: Color::rgba(73, 0, 0, 73),
        file_icon_javascript: Color::rgba(74, 0, 0, 74),
        file_icon_typescript: Color::rgba(75, 0, 0, 75),
        file_icon_vue: Color::rgba(76, 0, 0, 76),
        file_icon_html: Color::rgba(77, 0, 0, 77),
        file_icon_css: Color::rgba(78, 0, 0, 78),
        file_icon_c: Color::rgba(79, 0, 0, 79),
        file_icon_go: Color::rgba(80, 0, 0, 80),
        file_icon_lua: Color::rgba(81, 0, 0, 81),
        file_icon_php: Color::rgba(82, 0, 0, 82),
        file_icon_git: Color::rgba(83, 0, 0, 83),
        file_icon_docker: Color::rgba(84, 0, 0, 84),
        file_icon_make: Color::rgba(85, 0, 0, 85),
        file_icon_image: Color::rgba(86, 0, 0, 86),
        file_icon_archive: Color::rgba(87, 0, 0, 87),
        file_icon_lock: Color::rgba(88, 0, 0, 88),
        file_icon_license: Color::rgba(89, 0, 0, 89),
    };
    assert_eq!(
        theme(&colors, &BTreeMap::new()),
        Theme {
            background: Rgba::new(1, 0, 0, 1),
            foreground: Rgba::new(2, 0, 0, 2),
            current_line: Rgba::new(3, 0, 0, 3),
            selection: Rgba::new(4, 0, 0, 4),
            search_hit: Rgba::new(9, 0, 0, 9),
            cursor: Rgba::new(5, 0, 0, 5),
            secondary_cursor: Rgba::new(6, 0, 0, 6),
            status_background: Rgba::new(7, 0, 0, 7),
            status_foreground: Rgba::new(8, 0, 0, 8),
            status_inactive_foreground: Rgba::new(16, 0, 0, 16),
            separator: Rgba::new(17, 0, 0, 17),
            border: Rgba::new(66, 0, 0, 66),
            error: Rgba::new(10, 0, 0, 10),
            warning: Rgba::new(11, 0, 0, 11),
            info: Rgba::new(12, 0, 0, 12),
            hint: Rgba::new(13, 0, 0, 13),
            picker_background: Rgba::new(14, 0, 0, 14),
            picker_group: Rgba::new(93, 0, 0, 93),
            picker_match: Rgba::new(15, 0, 0, 15),
            tree_guide: Rgba::new(94, 0, 0, 94),
            gutter_background: Rgba::new(65, 0, 0, 65),
            line_number: Rgba::new(18, 0, 0, 18),
            line_number_current: Rgba::new(19, 0, 0, 19),
            mark: Rgba::new(20, 0, 0, 20),
            scrollbar: Rgba::new(21, 0, 0, 21),
            scrollbar_focused: Rgba::new(22, 0, 0, 22),
            scrollbar_hit: Rgba::new(23, 0, 0, 23),
            popup_background: Rgba::new(24, 0, 0, 24),
            markup_heading: Rgba::new(26, 0, 0, 26),
            markup_code: Rgba::new(27, 0, 0, 27),
            markup_link: Rgba::new(28, 0, 0, 28),
            signature_active: Rgba::new(29, 0, 0, 29),
            explorer_dir: Rgba::new(30, 0, 0, 30),
            explorer_error: Rgba::new(31, 0, 0, 31),
            panel_background: Rgba::new(32, 0, 0, 32),
            git_lanes: [33, 34, 35, 36, 37, 38, 39, 40].map(|n| Rgba::new(n, 0, 0, n)),
            git_head: Rgba::new(41, 0, 0, 41),
            git_branch: Rgba::new(42, 0, 0, 42),
            git_remote: Rgba::new(43, 0, 0, 43),
            git_tag: Rgba::new(44, 0, 0, 44),
            diff_added: Rgba::new(45, 0, 0, 45),
            diff_changed: Rgba::new(46, 0, 0, 46),
            diff_deleted: Rgba::new(47, 0, 0, 47),
            diff_added_background: Rgba::new(48, 0, 0, 48),
            diff_added_word: Rgba::new(49, 0, 0, 49),
            diff_deleted_background: Rgba::new(50, 0, 0, 50),
            diff_deleted_word: Rgba::new(51, 0, 0, 51),
            conflict: Rgba::new(52, 0, 0, 52),
            conflict_ours_background: Rgba::new(53, 0, 0, 53),
            conflict_theirs_background: Rgba::new(54, 0, 0, 54),
            conflict_base_background: Rgba::new(55, 0, 0, 55),
            code_blocks: [56, 57, 58, 59].map(|n| Rgba::new(n, 0, 0, n)),
            code_block_scope: Rgba::new(60, 0, 0, 60),
            agent_prompt: Rgba::new(95, 0, 0, 95),
            agent_prompt_background: Rgba::new(96, 0, 0, 96),
            agent_call_background: Rgba::new(101, 0, 0, 101),
            agent_question_background: Rgba::new(97, 0, 0, 97),
            agent_command_background: Rgba::new(98, 0, 0, 98),
            agent_done: Rgba::new(99, 0, 0, 99),
            agent_muted: Rgba::new(100, 0, 0, 100),
            agent_status_background: Rgba::new(102, 0, 0, 102),
            jump_label: Rgba::new(61, 0, 0, 61),
            jump_label_background: Rgba::new(62, 0, 0, 62),
            jump_label_preview: Rgba::new(63, 0, 0, 63),
            jump_target: Rgba::new(64, 0, 0, 64),
            snippet_tabstop: Rgba::new(90, 0, 0, 90),
            inlay_foreground: Rgba::new(91, 0, 0, 91),
            inlay_background: Rgba::new(92, 0, 0, 92),
            file_icons: std::array::from_fn(|n| {
                let n = u8::try_from(n).map_or(0, |n| n + 67);
                Rgba::new(n, 0, 0, n)
            }),
            syntax: BTreeMap::new(),
        }
    );
}

#[test]
fn word_completion_follows_the_config() {
    let mut config = Config::defaults();
    assert!(completion_settings(&config).words);
    let mut editor = Editor::with_builtin_commands();
    config.word_completion = false;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(!editor.popups().settings().words);
    config.word_completion = true;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.popups().settings().words);
}

#[test]
fn syntax_completion_follows_the_config() {
    let mut config = Config::defaults();
    assert!(completion_settings(&config).syntax);
    let mut editor = Editor::with_builtin_commands();
    config.syntax_completion = false;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(!editor.popups().settings().syntax);
    config.syntax_completion = true;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.popups().settings().syntax);
}

#[test]
fn path_completion_follows_the_config() {
    let mut config = Config::defaults();
    assert!(completion_settings(&config).paths);
    let mut editor = Editor::with_builtin_commands();
    config.path_completion = false;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(!editor.popups().settings().paths);
    config.path_completion = true;
    apply_settings(&mut editor, &config, &Host::of_process());
    assert!(editor.popups().settings().paths);
}

#[test]
fn a_file_on_the_command_line_is_opened_instead_of_the_dashboard() {
    let editor = Editor::with_builtin_commands();
    let keymap = crate::config_files::builtin_keymap(editor.registry());
    let path = PathBuf::from("/tmp/a.txt");
    let (mut editor, _) = start_editor(editor, keymap, Theme::default(), Some(path.clone()), None);
    assert_eq!(editor.focused_document().text().len_chars(), 0);
    assert_eq!(
        editor.take_requests(),
        [Request::File(FileRequest::Open {
            path,
            place: Place::Focused
        })]
    );
}

#[test]
fn a_bare_start_shows_the_dashboard_over_an_empty_scratch() {
    let editor = Editor::with_builtin_commands();
    let keymap = crate::config_files::builtin_keymap(editor.registry());
    let (mut editor, compositor) = start_editor(editor, keymap, Theme::default(), None, None);
    assert!(editor.dashboard().is_some());
    assert_eq!(editor.take_requests(), Vec::new());
    assert_eq!(compositor.theme(), &Theme::default());
    assert!(!editor.keymap().is_empty());
    assert_eq!(editor.documents().count(), 1);
    assert_eq!(editor.layout().leaves(), [editor.focused()]);
    let document = editor.focused_document();
    assert!(document.path().is_none());
    assert_eq!(document.text().len_chars(), 0);
}

fn saved_workspace(path: &str) -> Workspace {
    let mut saved = Editor::with_builtin_commands();
    saved.set_directories(PathBuf::from("/p"), PathBuf::from("/p"));
    saved.open_file(
        PathBuf::from(path),
        glyph_editor::FileText::new(Rope::from_str("a\n")),
        Place::Focused,
    );
    saved.session().unwrap_or_else(|| panic!("no workspace"))
}

#[test]
fn a_workspace_is_restored_instead_of_the_dashboard() {
    let editor = Editor::with_builtin_commands();
    let keymap = crate::config_files::builtin_keymap(editor.registry());
    let workspace = saved_workspace("/p/a.txt");
    let (mut editor, _) = start_editor(editor, keymap, Theme::default(), None, Some(workspace));
    assert!(editor.is_restoring());
    assert_eq!(editor.focused_document().text().len_chars(), 0);
    assert_eq!(
        editor.take_requests(),
        [Request::File(FileRequest::Open {
            path: PathBuf::from("/p/a.txt"),
            place: Place::Restored
        })]
    );
}

#[test]
fn a_file_on_the_command_line_wins_over_the_workspace() {
    let editor = Editor::with_builtin_commands();
    let keymap = crate::config_files::builtin_keymap(editor.registry());
    let workspace = saved_workspace("/p/a.txt");
    let path = PathBuf::from("/tmp/b.txt");
    let (mut editor, _) = start_editor(
        editor,
        keymap,
        Theme::default(),
        Some(path.clone()),
        Some(workspace),
    );
    assert!(!editor.is_restoring());
    assert_eq!(
        editor.take_requests(),
        [Request::File(FileRequest::Open {
            path,
            place: Place::Focused
        })]
    );
}

#[test]
fn a_file_or_a_workspace_shows_no_dashboard() {
    let editor = Editor::with_builtin_commands();
    let keymap = crate::config_files::builtin_keymap(editor.registry());
    let path = PathBuf::from("/tmp/a.txt");
    let (editor, _) = start_editor(editor, keymap, Theme::default(), Some(path), None);
    assert!(editor.dashboard().is_none());
    let editor = Editor::with_builtin_commands();
    let keymap = crate::config_files::builtin_keymap(editor.registry());
    let workspace = saved_workspace("/p/a.txt");
    let (mut editor, _) = start_editor(editor, keymap, Theme::default(), None, Some(workspace));
    assert!(editor.dashboard().is_none());
    editor.take_requests();
    editor.restore_failed(std::path::Path::new("/p/a.txt"));
    assert!(editor.dashboard().is_some());
    assert_eq!(editor.focused_document().text().len_chars(), 0);
}

#[test]
fn present_mode_names() {
    for (text, mode) in [
        ("mailbox", PresentMode::Mailbox),
        ("fifo", PresentMode::Fifo),
        ("FIFO", PresentMode::Fifo),
        ("Mailbox", PresentMode::Mailbox),
    ] {
        assert_eq!(
            parse_present_mode(Some(OsStr::new(text))),
            Ok(Some(mode)),
            "{text}"
        );
    }
}

#[test]
fn present_mode_unset_or_empty_is_none() {
    assert_eq!(parse_present_mode(None), Ok(None));
    assert_eq!(parse_present_mode(Some(OsStr::new(""))), Ok(None));
}

#[test]
fn present_mode_garbage_returns_the_value() {
    assert_eq!(
        parse_present_mode(Some(OsStr::new("immediate"))),
        Err("immediate".to_owned())
    );
}
