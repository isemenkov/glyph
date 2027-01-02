use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glyph_config::{
    Breadcrumbs, Color, Colors, Config, Languages, LineNumbers, PanelDock, TabBar, Threshold,
};
use glyph_editor::edit::words::WordSet;
use glyph_editor::{
    AgentRequest, Axis, ChangesBase, CompletionSettings, DockSide, DocumentId, Editor, EditorError,
    ExplorerMode, FileRequest, Focus, InlineDiagnostics, KeyPress, Keymap, Measure, Mode,
    PanelSettings, Place, ProjectOpen, PromptKind, Request, Severity, Unit, Workspace,
    grapheme_column,
};
use glyph_render::{Drawn, Rect, Rgba, TextSettings, TextSystem};
use glyph_ui::{
    AgentStatusBox, Bar, BreadcrumbsMode, CommentBox, Compositor, DashboardBox, DockPane,
    FrameInput, HBar, Hit, LineNumbers as UiLineNumbers, Minibuffer, Options, Panes,
    Picker as PickerBox, Popup, TabBar as TabBarBox, TabBarMode, Theme, Viewport as PaneViewport,
};
use log::{LevelFilter, debug, info, warn};
use wgpu::PresentMode;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::ModifiersState;

use crate::activity::{Guard, Loader};
use crate::agent::{AgentFiles, accounts};
use crate::blink::Blink;
use crate::config_files::{Settings, Snippets};
use crate::files::disk::QuitStep;
use crate::logo::{self, Logo};
use crate::lsp::Groups;
use crate::mouse::{self, Held, Pointer, Shape};
use crate::outcome::{Outcome, RemoteOutcome, UiOutcome};
use crate::profile::{FrameSample, JobKind};
use crate::recovery::Shared;
use crate::remote::{Backend, Remote};
use crate::undo::UndoFiles;
use crate::workers::Workers;
use crate::{clipboard::Clipboard, project};

/// Calls a domain's method, or with `app, job(..)` a function keeping no
/// state, with the parts of `App` every domain works with, then does
/// what it asked for. A macro, since a method would borrow all of `App`,
/// the domain with it.
macro_rules! domain {
    ($app:ident.$domain:ident.$method:ident($($arg:expr),* $(,)?)) => {
        domain!(@$app, ctx => $app.$domain.$method(&mut ctx, $($arg),*))
    };
    ($app:ident, $job:ident($($arg:expr),* $(,)?)) => {
        domain!(@$app, ctx => $job(&mut ctx, $($arg),*))
    };
    (@$app:ident, $ctx:ident => $call:expr) => {{
        let mut $ctx = $crate::app::Ctx {
            editor: &mut $app.editor,
            workers: &$app.workers,
            loader: &$app.loader,
            backend: &$app.backend,
            host: &$app.host,
            then: Vec::new(),
        };
        let answer = $call;
        let then = $ctx.then;
        $app.then(then);
        answer
    }};
}

pub(crate) mod agent;
pub(crate) mod file;
pub(crate) mod git;
mod host;
pub(crate) mod lsp;
pub(crate) mod remote;
pub(crate) mod search;
pub(crate) mod session;
pub(crate) mod shell;
mod ssh;
pub(crate) mod syntax;
pub(crate) mod ui;
mod window;

use self::agent::{AgentDomain, Elsewhere};
use self::file::{FileDomain, SaveWait};
use self::git::GitDomain;
pub(crate) use self::host::Host;
use self::lsp::LspDomain;
use self::remote::RemoteDomain;
pub(crate) use self::remote::RemoteEvent;
use self::search::SearchDomain;
use self::session::{ConfigState, SessionDomain};
use self::shell::ShellDomain;
use self::syntax::SyntaxDomain;
use self::ui::UiDomain;
pub(crate) use self::window::run;
use self::window::{Desktop, Event, Screen, ScreenId, TokenId};

const WORKER_THREADS: usize = 2;
/// How long one step of a spinner shows.
const SPIN_STEP: Duration = Duration::from_millis(100);

/// What a start of Glyph brings.
#[derive(Debug)]
pub(crate) struct Start {
    pub(crate) at: Instant,
    pub(crate) config_files: ConfigFiles,
    pub(crate) editor: Editor,
    pub(crate) keymap: Keymap,
    pub(crate) file: Option<PathBuf>,
    pub(crate) state: StateFiles,
}

/// What starts the activities the loader shows.
fn activity_loader(workers: &Workers<Outcome>) -> Loader {
    let spawner = workers.spawner();
    Loader::new(Arc::new(move |event| {
        spawner.deliver(Outcome::Ui(UiOutcome::Activity(event)));
    }))
}

/// Stops the servers once the event loop is gone, writes the session and
/// the undo histories taken at quit and ends the recovery session.
fn finish(
    mut app: App,
    ran: Result<(), String>,
    shared: Option<Arc<Shared>>,
) -> Result<(), String> {
    app.shell.stop_all();
    app.agent.stop();
    domain!(app.lsp.stop());
    let saving = app.file.disk.busy();
    let fatal = app.fatal.take();
    let quit_write = app.session.quit_write.take();
    let undo = app.file.undo.take();
    drop(app);
    ran?;
    if let Some(message) = fatal {
        return Err(message);
    }
    if let Some(job) = quit_write
        && let Err(err) = job.run()
    {
        warn!("cannot save the session: {err}");
    }
    if let Some(undo) = undo
        && let Err(err) = undo.write()
    {
        warn!("cannot keep an undo history: {err}");
    }
    if let Some(shared) = shared {
        end_session(&shared, saving);
    }
    Ok(())
}

/// The config dir, the `GLYPH_LOG` level, which wins over `log-level`,
/// and the settings loaded at start.
#[derive(Debug)]
pub(crate) struct ConfigFiles {
    pub(crate) dir: Option<PathBuf>,
    pub(crate) env_level: Option<LevelFilter>,
    pub(crate) settings: Settings,
    /// The languages as the files give them, before experiments add to
    /// them.
    pub(crate) languages: Languages,
    pub(crate) snippets: Snippets,
}

/// Where the log goes, the recovery session, the undo histories and the
/// session files, all in the state dir, the workspace read to restore,
/// the language servers' process groups the panic hook kills, and the
/// activation token the window takes the focus with.
#[derive(Debug)]
pub(crate) struct StateFiles {
    pub(crate) log: Option<PathBuf>,
    pub(crate) recovery: Option<Arc<Shared>>,
    pub(crate) undo: Option<Arc<UndoFiles>>,
    pub(crate) groups: Groups,
    pub(crate) agent_files: AgentFiles,
    pub(crate) session: Option<crate::session::Files>,
    pub(crate) workspace: Option<Workspace>,
    pub(crate) activation: Option<String>,
    /// The socket other starts in the project hand their files to.
    pub(crate) instance: Option<crate::instance::Listening>,
    /// The `ssh://` target of a remote Glyph.
    pub(crate) remote: Option<glyph_remote::Target>,
}

/// A quit removes the session's recovery files, unless a save was cut
/// short: then they stay, brought up to date, for the next start.
fn end_session(shared: &Shared, saving: bool) {
    if !saving {
        shared.quit();
        return;
    }
    match shared.keep() {
        Ok(kept) => info!("a save was still running, {kept} documents kept for recovery"),
        Err(err) => warn!("cannot write recovery files: {err}"),
    }
}

/// `font-size × line-height` rounded to whole logical pixels.
pub(crate) fn line_height(font_size: f32, factor: f32) -> f32 {
    (font_size * factor).round()
}

pub(crate) fn text_settings(config: &Config) -> TextSettings {
    TextSettings {
        family: config.font_family.clone(),
        font_size: config.font_size,
        line_height: line_height(config.font_size, config.line_height),
        tab_width: config.tab_width.into(),
        ligatures: config.ligatures,
    }
}

/// How the editor measures text for wrapping, as `text` lays it out.
fn measure(text: &TextSystem) -> Measure {
    let advances = Arc::new(text.advances());
    let (tab, cell) = (advances.tab(), advances.cell());
    Measure::new(move |grapheme| advances.advance(grapheme), tab, cell)
}

/// `None` when unset or empty.
pub(crate) fn parse_present_mode(value: Option<&OsStr>) -> Result<Option<PresentMode>, String> {
    match value {
        None => Ok(None),
        Some(value) if value.is_empty() => Ok(None),
        Some(value) => match value.to_str().map(str::to_ascii_lowercase).as_deref() {
            Some("mailbox") => Ok(Some(PresentMode::Mailbox)),
            Some("fifo") => Ok(Some(PresentMode::Fifo)),
            _ => Err(value.to_string_lossy().into_owned()),
        },
    }
}

fn completion_settings(config: &Config) -> CompletionSettings {
    CompletionSettings {
        auto: config.auto_completion,
        trigger_len: usize::from(config.completion_trigger_len),
        delay: Duration::from_millis(u64::from(config.completion_delay)),
        words: config.word_completion,
        paths: config.path_completion,
        syntax: config.syntax_completion,
    }
}

#[allow(clippy::too_many_lines)]
pub(crate) fn theme(
    colors: &Colors,
    syntax: &BTreeMap<String, glyph_config::SyntaxStyle>,
) -> Theme {
    const fn rgba(Color(channels): Color) -> Rgba {
        Rgba(channels)
    }
    Theme {
        syntax: syntax
            .iter()
            .map(|(name, style)| {
                let style = glyph_ui::SyntaxStyle {
                    color: style.color.map(rgba),
                    bold: style.bold,
                    italic: style.italic,
                };
                (name.clone(), style)
            })
            .collect(),
        background: rgba(colors.background),
        foreground: rgba(colors.foreground),
        current_line: rgba(colors.current_line),
        selection: rgba(colors.selection),
        search_hit: rgba(colors.search_hit),
        cursor: rgba(colors.cursor),
        secondary_cursor: rgba(colors.secondary_cursor),
        status_background: rgba(colors.status_background),
        status_foreground: rgba(colors.status_foreground),
        status_inactive_foreground: rgba(colors.status_inactive_foreground),
        separator: rgba(colors.separator),
        border: rgba(colors.border),
        error: rgba(colors.error),
        warning: rgba(colors.warning),
        info: rgba(colors.info),
        hint: rgba(colors.hint),
        picker_background: rgba(colors.picker_background),
        picker_group: rgba(colors.picker_group),
        picker_match: rgba(colors.picker_match),
        tree_guide: rgba(colors.tree_guide),
        gutter_background: rgba(colors.gutter_background),
        line_number: rgba(colors.line_number),
        line_number_current: rgba(colors.line_number_current),
        mark: rgba(colors.mark),
        scrollbar: rgba(colors.scrollbar),
        scrollbar_focused: rgba(colors.scrollbar_focused),
        scrollbar_hit: rgba(colors.scrollbar_hit),
        popup_background: rgba(colors.popup_background),
        markup_heading: rgba(colors.markup_heading),
        markup_code: rgba(colors.markup_code),
        markup_link: rgba(colors.markup_link),
        signature_active: rgba(colors.signature_active),
        explorer_dir: rgba(colors.explorer_dir),
        explorer_error: rgba(colors.explorer_error),
        panel_background: rgba(colors.panel_background),
        git_lanes: [
            rgba(colors.git_lane_1),
            rgba(colors.git_lane_2),
            rgba(colors.git_lane_3),
            rgba(colors.git_lane_4),
            rgba(colors.git_lane_5),
            rgba(colors.git_lane_6),
            rgba(colors.git_lane_7),
            rgba(colors.git_lane_8),
        ],
        git_head: rgba(colors.git_head),
        git_branch: rgba(colors.git_branch),
        git_remote: rgba(colors.git_remote),
        git_tag: rgba(colors.git_tag),
        diff_added: rgba(colors.diff_added),
        diff_changed: rgba(colors.diff_changed),
        diff_deleted: rgba(colors.diff_deleted),
        diff_added_background: rgba(colors.diff_added_background),
        diff_added_word: rgba(colors.diff_added_word),
        diff_deleted_background: rgba(colors.diff_deleted_background),
        diff_deleted_word: rgba(colors.diff_deleted_word),
        conflict: rgba(colors.conflict),
        conflict_ours_background: rgba(colors.conflict_ours_background),
        conflict_theirs_background: rgba(colors.conflict_theirs_background),
        conflict_base_background: rgba(colors.conflict_base_background),
        code_blocks: [
            rgba(colors.code_block_1),
            rgba(colors.code_block_2),
            rgba(colors.code_block_3),
            rgba(colors.code_block_4),
        ],
        code_block_scope: rgba(colors.code_block_scope),
        agent_prompt: rgba(colors.agent_prompt),
        agent_prompt_background: rgba(colors.agent_prompt_background),
        agent_call_background: rgba(colors.agent_call_background),
        agent_question_background: rgba(colors.agent_question_background),
        agent_command_background: rgba(colors.agent_command_background),
        agent_done: rgba(colors.agent_done),
        agent_muted: rgba(colors.agent_muted),
        agent_status_background: rgba(colors.agent_status_background),
        jump_label: rgba(colors.jump_label),
        jump_label_background: rgba(colors.jump_label_background),
        jump_label_preview: rgba(colors.jump_label_preview),
        jump_target: rgba(colors.jump_target),
        snippet_tabstop: rgba(colors.snippet_tabstop),
        inlay_foreground: rgba(colors.inlay_foreground),
        inlay_background: rgba(colors.inlay_background),
        file_icons: [
            rgba(colors.file_icon),
            rgba(colors.file_icon_rust),
            rgba(colors.file_icon_config),
            rgba(colors.file_icon_json),
            rgba(colors.file_icon_markdown),
            rgba(colors.file_icon_shell),
            rgba(colors.file_icon_python),
            rgba(colors.file_icon_javascript),
            rgba(colors.file_icon_typescript),
            rgba(colors.file_icon_vue),
            rgba(colors.file_icon_html),
            rgba(colors.file_icon_css),
            rgba(colors.file_icon_c),
            rgba(colors.file_icon_go),
            rgba(colors.file_icon_lua),
            rgba(colors.file_icon_php),
            rgba(colors.file_icon_git),
            rgba(colors.file_icon_docker),
            rgba(colors.file_icon_make),
            rgba(colors.file_icon_image),
            rgba(colors.file_icon_archive),
            rgba(colors.file_icon_lock),
            rgba(colors.file_icon_license),
        ],
    }
}

/// The `[panels]` settings of `config.toml`.
/// Hands `editor` the settings of `config` it reads.
fn apply_settings(editor: &mut Editor, config: &Config, host: &Host) {
    editor.set_primary_selection(config.primary_selection);
    editor.set_auto_pairs(config.auto_pairs);
    editor.set_undo_history(config.undo_history);
    editor.set_soft_wrap(config.soft_wrap);
    editor.set_code_blocks(config.code_blocks);
    editor.set_tab_width(config.tab_width.into());
    editor.set_color_preview(config.color_preview);
    editor.set_agent_status(config.agent_status);
    editor.set_agent_tasks_box(config.agent_tasks_box);
    editor.set_semantic_tokens(config.lsp.semantic_tokens);
    editor.set_inlay_hints(config.lsp.inlay_hints);
    editor.set_code_lens(config.lsp.code_lens);
    editor.set_breadcrumbs(config.breadcrumbs != Breadcrumbs::Off);
    editor.set_jump_labels(config.jump_labels.clone());
    editor.set_search_labels(config.search_labels);
    editor.set_dashboard_on_last_close(config.dashboard_on_last_close);
    editor.set_auto_format(config.auto_format);
    editor.set_picker_preview(config.picker_preview);
    editor.set_panel_settings(panel_settings(config));
    editor.set_completion_settings(completion_settings(config));
    editor.set_inline_diagnostics(inline_diagnostics(config));
    editor.set_agent_accounts(accounts::accounts(&config.agent_accounts, |name| {
        host.variable(name)
    }));
    editor.set_experiments(config.experimental.clone());
}

/// The `[diagnostics]` settings of `config.toml`.
pub(crate) const fn inline_diagnostics(config: &Config) -> InlineDiagnostics {
    const fn lowest(threshold: Threshold) -> Option<Severity> {
        match threshold {
            Threshold::Error => Some(Severity::Error),
            Threshold::Warning => Some(Severity::Warning),
            Threshold::Info => Some(Severity::Info),
            Threshold::Hint => Some(Severity::Hint),
            Threshold::Off => None,
        }
    }
    let diagnostics = &config.diagnostics;
    InlineDiagnostics {
        cursor_line: lowest(diagnostics.cursor_line),
        other_lines: lowest(diagnostics.other_lines),
        end_of_line: lowest(diagnostics.end_of_line),
    }
}

pub(crate) const fn panel_settings(config: &Config) -> PanelSettings {
    const fn side(dock: PanelDock) -> DockSide {
        match dock {
            PanelDock::Left => DockSide::Left,
            PanelDock::Right => DockSide::Right,
            PanelDock::Bottom => DockSide::Bottom,
        }
    }
    let panels = &config.panels;
    PanelSettings {
        left_size: panels.left_size,
        right_size: panels.right_size,
        bottom_size: panels.bottom_size,
        problems: side(panels.problems),
        locations: side(panels.locations),
        preview: panels.preview_panel_selection,
    }
}

/// The drawing settings of `config.toml`.
pub(crate) const fn options(config: &Config) -> Options {
    Options {
        line_numbers: match config.line_numbers {
            LineNumbers::Absolute => UiLineNumbers::Absolute,
            LineNumbers::Relative => UiLineNumbers::Relative,
            LineNumbers::Off => UiLineNumbers::Off,
        },
        tab_bar: match config.tab_bar {
            TabBar::Multiple => TabBarMode::Multiple,
            TabBar::Always => TabBarMode::Always,
            TabBar::Never => TabBarMode::Never,
        },
        breadcrumbs: match config.breadcrumbs {
            Breadcrumbs::Full => BreadcrumbsMode::Full,
            Breadcrumbs::File => BreadcrumbsMode::File,
            Breadcrumbs::Symbols => BreadcrumbsMode::Symbols,
            Breadcrumbs::Off => BreadcrumbsMode::Off,
        },
        picker_hints: config.picker_hints,
        icons: config.icons,
    }
}

/// The tab bar over the views shown by the panes, each with its status
/// line, the docks beside and under them, above the minibuffer, with the
/// dashboard over the panes and the popups and the picker over them. With a file it keeps the empty
/// scratch and queues the file's opening, which replaces it; else with a
/// workspace it restores it; else, and when every restored file fails,
/// it shows the dashboard over the empty scratch.
fn start_editor(
    mut editor: Editor,
    keymap: Keymap,
    theme: Theme,
    file: Option<PathBuf>,
    workspace: Option<Workspace>,
) -> (Editor, Compositor) {
    editor.set_keymap(keymap);
    let started = match (file, workspace) {
        (Some(path), _) => {
            editor.request(Request::File(FileRequest::Open {
                path,
                place: Place::Focused,
            }));
            true
        }
        (None, Some(workspace)) => {
            editor.restore_session(workspace);
            editor.is_restoring()
        }
        (None, None) => false,
    };
    if !started {
        editor.show_dashboard();
    }
    (editor, new_compositor(theme))
}

/// A compositor with every component of a window.
fn new_compositor(theme: Theme) -> Compositor {
    let mut compositor = Compositor::new(theme);
    compositor.push(Box::new(TabBarBox::new()));
    compositor.push(Box::new(Panes::new()));
    compositor.push(Box::new(AgentStatusBox::new()));
    compositor.push(Box::new(DockPane::new(DockSide::Left)));
    compositor.push(Box::new(DockPane::new(DockSide::Right)));
    compositor.push(Box::new(DockPane::new(DockSide::Bottom)));
    compositor.push(Box::new(DashboardBox::new()));
    compositor.push(Box::new(Minibuffer::new()));
    compositor.push(Box::new(CommentBox::new()));
    compositor.push(Box::new(Popup::new()));
    compositor.push(Box::new(PickerBox::new()));
    compositor
}

/// Whether the input method may take a prompt's text. A secret never
/// reaches it, since it sees and may store what is typed; one-key answers
/// would sit in its preedit.
const fn ime_prompt(kind: &PromptKind) -> bool {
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
        | PromptKind::AgentAnswer { .. }
        | PromptKind::AgentComment {
            dropping: false, ..
        }
        | PromptKind::AgentTalk { .. }
        | PromptKind::Answer => true,
        PromptKind::Quit { .. }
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
        | PromptKind::AgentComment { dropping: true, .. }
        | PromptKind::AgentTalkTrust { .. }
        | PromptKind::Secret => false,
    }
}

/// The profile row a job's outcome is timed under; `None` for results
/// that are not one job's answer (language servers, file watches, the
/// clipboard's own events).
const fn job_kind(outcome: &Outcome) -> Option<JobKind> {
    match outcome {
        Outcome::Git(outcome) => git::job_kind(outcome),
        Outcome::File(outcome) => file::job_kind(outcome),
        Outcome::Search(outcome) => Some(search::job_kind(outcome)),
        Outcome::Syntax(outcome) => Some(syntax::job_kind(outcome)),
        Outcome::Session(outcome) => session::job_kind(outcome),
        Outcome::Ui(outcome) => ui::job_kind(outcome),
        Outcome::Lsp(_)
        | Outcome::Shell(_)
        | Outcome::Agent(_)
        | Outcome::Remote(RemoteOutcome::Event(_) | RemoteOutcome::SshHosts { .. }) => None,
    }
}

/// What a domain works with besides its own state.
#[derive(Debug)]
struct Ctx<'a> {
    editor: &'a mut Editor,
    workers: &'a Workers<Outcome>,
    loader: &'a Loader,
    /// Where the files are.
    backend: &'a Backend,
    host: &'a Host,
    then: Vec<Then>,
}

impl Ctx<'_> {
    /// Asks for `next` once the method called returns.
    fn then(&mut self, next: Then) {
        self.then.push(next);
    }
}

/// What a domain leaves to the event loop, which other domains and the
/// windows take part in.
#[derive(Debug)]
enum Then {
    /// Carry out the requests the editor queued.
    Requests,
    Redraw,
    /// Compare the open files with the disk.
    CheckFiles,
    /// Stop the jobs whose picker is gone.
    StopClosed,
    /// Cancel a pending quit for this reason, so its message is seen.
    CancelQuit(&'static str),
    /// Start the parse waiting for the document's text, or that base text.
    NextParse(DocumentId, Option<ChangesBase>),
    /// Free a document's words, which may be many, off the event loop.
    FreeWords(Result<WordSet, WordSet>),
}

/// Starts or ends what shows while `on`.
fn follow(slot: &mut Option<Guard>, on: bool, loader: &Loader, label: &str) {
    if !on {
        *slot = None;
    } else if slot.is_none() {
        *slot = Some(loader.start(label));
    }
}

/// The event loop and the windows; what one domain of requests alone
/// uses is in its `app/` module.
#[derive(Debug)]
struct App {
    started: Instant,
    workers: Workers<Outcome>,
    text: Option<TextSystem>,
    /// The OS window of the editor window `shown`, once open.
    running: Option<Box<dyn Screen>>,
    /// The editor window whose parts `running`, `compositor`, `pointer`,
    /// `modifiers`, `ime` and `logo` are.
    shown: glyph_editor::WindowId,
    /// The parts of the other windows.
    parked: BTreeMap<glyph_editor::WindowId, Parts>,
    /// The window with the keyboard focus, or that had it last.
    focused: glyph_editor::WindowId,
    /// Editor windows waiting for their OS window, each with the token
    /// it takes the focus with.
    unopened: Vec<(glyph_editor::WindowId, Option<String>)>,
    /// How many activation tokens were asked for, the number of the last.
    tokens_asked: u64,
    /// Activation tokens asked for new windows, until their deadline.
    window_tokens: Vec<(TokenId, glyph_editor::WindowId, Instant)>,
    /// How windows are drawn, for the compositor of a new one.
    ui_options: Options,
    blink: Blink,
    editor: Editor,
    compositor: Compositor,
    modifiers: ModifiersState,
    pointer: Pointer,
    /// Whether pointer buttons and the wheel do anything.
    pointer_on: bool,
    scroll_lines: u8,
    ime: ImeState,
    key_at: Option<Instant>,
    fatal: Option<String>,
    /// A quit asked for and waiting for saves; true when forced.
    quitting: Option<bool>,
    /// Given to the window when it opens.
    activation: Option<String>,
    /// The token of each window a joining start asked for.
    joined_tokens: BTreeMap<glyph_editor::WindowId, String>,
    logo: Logo,
    /// Where the files are: local, or the host of a remote Glyph.
    backend: Backend,
    loader: Loader,
    host: Host,
    /// When the shown spinners move on.
    spin: Option<Instant>,
    git: GitDomain,
    lsp: LspDomain,
    file: FileDomain,
    search: SearchDomain,
    syntax: SyntaxDomain,
    shell: ShellDomain,
    agent: AgentDomain,
    remote: RemoteDomain,
    session: SessionDomain,
    ui: UiDomain,
}

/// What the window was last told about the input method.
#[derive(Debug, Default)]
struct ImeState {
    allowed: bool,
    area: Option<Rect>,
}

/// What a window that is not the shown one keeps.
#[derive(Debug)]
struct Parts {
    running: Option<Box<dyn Screen>>,
    compositor: Compositor,
    pointer: Pointer,
    modifiers: ModifiersState,
    ime: ImeState,
    logo: Logo,
}

impl App {
    fn new(start: Start, workers: Workers<Outcome>, clipboard: Clipboard, host: Host) -> Self {
        let Start {
            at: started,
            config_files,
            mut editor,
            keymap,
            file,
            state,
        } = start;
        let StateFiles {
            log,
            recovery: shared,
            undo,
            groups,
            agent_files,
            session,
            workspace,
            activation,
            instance,
            remote,
        } = state;
        if let Some(listening) = &instance {
            session::deliver(listening, &workers);
        }
        editor.set_clipboard_available(clipboard.available());
        let config_state = ConfigState::new(config_files);
        let settings = &config_state.settings;
        let config = &settings.config;
        apply_settings(&mut editor, config, &host);
        editor.set_remote(remote.as_ref());
        let opening = file.is_some();
        let theme = theme(&config.colors, &settings.syntax);
        let (editor, mut compositor) = start_editor(editor, keymap, theme, file, workspace);
        let ui_options = options(config);
        compositor.set_options(ui_options);
        let first = editor.active_window();
        let loader = activity_loader(&workers);
        let backend = match remote {
            Some(target) => Backend::Remote(Remote {
                client: remote::client(
                    &target,
                    groups.clone(),
                    &workers.spawner(),
                    loader.clone(),
                    &host,
                ),
                target,
            }),
            None => Backend::Local,
        };
        let remote_host = backend.host().map(str::to_owned);
        let mut app = Self {
            started,
            workers,
            text: None,
            running: None,
            shown: first,
            parked: BTreeMap::new(),
            focused: first,
            unopened: Vec::new(),
            tokens_asked: 0,
            window_tokens: Vec::new(),
            ui_options,
            blink: Blink::new(Instant::now()),
            compositor,
            modifiers: ModifiersState::empty(),
            pointer: Pointer::default(),
            pointer_on: config.mouse,
            scroll_lines: config.scroll_lines,
            ime: ImeState::default(),
            key_at: None,
            fatal: None,
            quitting: None,
            activation,
            joined_tokens: BTreeMap::new(),
            logo: Logo::default(),
            backend,
            spin: None,
            git: GitDomain::new(&groups, &loader, &host),
            lsp: LspDomain::new(&groups, &editor, &config.experimental, &loader),
            file: FileDomain::new(&groups, &loader, remote_host, undo),
            search: SearchDomain::default(),
            syntax: SyntaxDomain::default(),
            shell: ShellDomain::new(&groups),
            agent: AgentDomain::new(&groups, agent_files, &host, instance.as_ref()),
            remote: RemoteDomain::default(),
            session: SessionDomain::new(config_state, shared, session, instance, opening),
            ui: UiDomain::new(clipboard, log),
            editor,
            loader,
            host,
        };
        app.start_remote();
        domain!(app.session.watch_config());
        app.file.sweep_undo();
        app.requests();
        domain!(app.session.scan_recovery(false));
        app
    }

    fn fail(&mut self, desktop: &mut dyn Desktop, message: String) {
        self.fatal.get_or_insert(message);
        self.running = None;
        self.parked.clear();
        desktop.exit();
    }

    /// Opens the OS windows of the editor windows waiting for one; one
    /// that cannot open closes its editor window, or fails the start when
    /// it is the only one.
    fn open_windows(&mut self, desktop: &mut dyn Desktop) {
        for (id, token) in std::mem::take(&mut self.unopened) {
            if self.editor.window_number(id).is_none() {
                continue;
            }
            let opened = desktop.open(&self.title(), token);
            match opened {
                Ok(running) => {
                    running.request_redraw();
                    if id == self.shown {
                        self.running = Some(running);
                    } else {
                        let mut compositor = new_compositor(self.compositor.theme().clone());
                        compositor.set_options(self.ui_options);
                        self.parked.insert(
                            id,
                            Parts {
                                running: Some(running),
                                compositor,
                                pointer: Pointer::default(),
                                modifiers: ModifiersState::empty(),
                                ime: ImeState::default(),
                                logo: Logo::default(),
                            },
                        );
                    }
                }
                Err(message) if self.editor.windows().len() == 1 => {
                    self.fail(desktop, message);
                    return;
                }
                Err(message) => {
                    warn!("{message}");
                    self.editor.close_window(id).ok();
                    self.editor.set_message(message);
                    self.requests();
                }
            }
        }
    }

    /// Opens a window for a start that joined, showing its first file
    /// and the others as tabs.
    fn joined(&mut self, joined: crate::instance::Joined) {
        info!("another start joined with {} files", joined.files.len());
        let window = self.editor.new_window();
        if let Some(token) = joined.token {
            self.joined_tokens.insert(window, token);
        }
        self.in_window(window, false, |app| {
            for (n, file) in joined.files.iter().enumerate() {
                let place = if n == 0 { Place::Focused } else { Place::Tab };
                app.editor.request(Request::File(FileRequest::Open {
                    path: file.clone(),
                    place,
                }));
            }
            if let Some(session) = joined.session {
                app.editor.take_up_agent(session);
            }
            app.requests();
        });
        self.requests();
    }

    /// Asks the shown window for a token the new window takes the focus
    /// with; without one it opens at once. A joining start's window takes
    /// the token it gave.
    fn ask_window_token(&mut self, window: glyph_editor::WindowId) {
        if let Some(token) = self.joined_tokens.remove(&window) {
            self.unopened.push((window, Some(token)));
            return;
        }
        match self.ask_token() {
            Some(token) => {
                let deadline = Instant::now() + project::TOKEN_WAIT;
                self.window_tokens.push((token, window, deadline));
            }
            None => self.unopened.push((window, None)),
        }
    }

    /// Asks the shown window for an activation token; `None` without a
    /// window or token support.
    fn ask_token(&mut self) -> Option<TokenId> {
        let running = self.running.as_ref()?;
        self.tokens_asked += 1;
        let token = TokenId(self.tokens_asked);
        running
            .ask_token(token)
            .inspect_err(|err| debug!("no activation token: {err}"))
            .ok()?;
        Some(token)
    }

    /// Drops the OS window of an editor window that closed.
    fn close_window(&mut self, window: glyph_editor::WindowId) {
        self.unopened.retain(|(id, _)| *id != window);
        self.parked.remove(&window);
        self.sync_window();
        self.redraw_soon();
    }

    /// Makes the inline parts those of the editor's active window.
    fn sync_window(&mut self) {
        let active = self.editor.active_window();
        if active == self.shown {
            return;
        }
        let parts = self.parked.remove(&active).unwrap_or_else(|| {
            let mut compositor = new_compositor(self.compositor.theme().clone());
            compositor.set_options(self.ui_options);
            Parts {
                running: None,
                compositor,
                pointer: Pointer::default(),
                modifiers: ModifiersState::empty(),
                ime: ImeState::default(),
                logo: Logo::default(),
            }
        });
        let left = Parts {
            running: std::mem::replace(&mut self.running, parts.running),
            compositor: std::mem::replace(&mut self.compositor, parts.compositor),
            pointer: std::mem::replace(&mut self.pointer, parts.pointer),
            modifiers: std::mem::replace(&mut self.modifiers, parts.modifiers),
            ime: std::mem::replace(&mut self.ime, parts.ime),
            logo: std::mem::replace(&mut self.logo, parts.logo),
        };
        if self.editor.window_number(self.shown).is_some() {
            self.parked.insert(self.shown, left);
        }
        self.shown = active;
    }

    /// The editor window whose OS window has the id.
    fn window_of(&self, id: ScreenId) -> Option<glyph_editor::WindowId> {
        let is = |running: &Option<Box<dyn Screen>>| {
            running.as_ref().is_some_and(|running| running.id() == id)
        };
        if is(&self.running) {
            return Some(self.shown);
        }
        self.parked
            .iter()
            .find(|(_, parts)| is(&parts.running))
            .map(|(&window, _)| window)
    }

    /// The modifiers held in the window.
    fn modifiers_in(&self, id: ScreenId) -> ModifiersState {
        match self.window_of(id) {
            Some(window) if window != self.shown => self
                .parked
                .get(&window)
                .map_or_default(|parts| parts.modifiers),
            _ => self.modifiers,
        }
    }

    /// Runs `f` in the window, `input` counting it as the one typed in,
    /// then shows the focused window again.
    fn in_window(&mut self, id: glyph_editor::WindowId, input: bool, f: impl FnOnce(&mut Self)) {
        let switched = if input {
            self.editor.activate(id)
        } else {
            self.editor.show_window(id)
        };
        if switched.is_err() {
            return;
        }
        self.sync_window();
        f(self);
        if self.editor.window_number(self.focused).is_none() {
            self.focused = self.editor.active_window();
        }
        self.editor.show_window(self.focused).ok();
        self.sync_window();
    }

    fn finished(&mut self, desktop: &mut dyn Desktop, outcome: Outcome) {
        match outcome {
            Outcome::Git(outcome) => domain!(self.git.finished(outcome)),
            Outcome::Lsp(done) => domain!(self.lsp.finished(done)),
            Outcome::File(outcome) => self.file_finished(outcome),
            Outcome::Search(outcome) => domain!(self.search.finished(outcome)),
            Outcome::Syntax(outcome) => domain!(self.syntax.finished(outcome)),
            Outcome::Remote(outcome) => self.remote_finished(outcome),
            Outcome::Session(outcome) => self.session_finished(outcome),
            Outcome::Shell(outcome) => domain!(self.shell.finished(outcome)),
            Outcome::Agent(done) => domain!(self.agent.finished(done)),
            Outcome::Ui(outcome) => self.ui_finished(desktop, outcome),
        }
    }

    /// The compositor of every window, shown or not.
    fn compositors_mut(&mut self) -> impl Iterator<Item = &mut Compositor> {
        std::iter::once(&mut self.compositor)
            .chain(self.parked.values_mut().map(|parts| &mut parts.compositor))
    }

    /// Starts decoding the logo when the dashboard shows, resizes it to
    /// the pixels the dashboard covers in a frame of `input`, hands each
    /// copy to the renderer in place of the last and frees it when the
    /// dashboard closes.
    fn sync_logo(&mut self, input: FrameInput) {
        let Some(running) = &mut self.running else {
            return;
        };
        self.compositor.set_logo_source(self.logo.source_size());
        let wanted = self
            .text
            .as_ref()
            .and_then(|text| self.compositor.logo_size(&self.editor, text, input));
        match self.logo.step(self.editor.dashboard().is_some(), wanted) {
            logo::Step::Nothing => {}
            logo::Step::Decode => {
                let window = self.shown;
                let started = self.workers.blocking(
                    move || Outcome::Ui(UiOutcome::Logo(window, logo::builtin())),
                    move |message| Outcome::Ui(UiOutcome::Logo(window, Err(message))),
                );
                if let Err(message) = started {
                    self.logo.decoded(Err(message));
                }
            }
            logo::Step::Resize(source, size) => {
                let window = self.shown;
                let started = self.workers.blocking(
                    move || {
                        let image = glyph_render::resize(&source, size.0, size.1);
                        Outcome::Ui(UiOutcome::LogoResized(window, size, Ok(image)))
                    },
                    move |message| Outcome::Ui(UiOutcome::LogoResized(window, size, Err(message))),
                );
                if let Err(message) = started {
                    self.logo.resized(size, Err(message));
                }
            }
            logo::Step::Upload(image) => {
                let id = running.add_image(&image);
                if let Some(old) = self.logo.uploaded(id) {
                    running.remove_image(old);
                }
                self.compositor.set_logo(Some(id));
            }
            logo::Step::Remove(id) => {
                running.remove_image(id);
                self.compositor.set_logo(None);
            }
        }
    }

    /// A frame of the window as it is now, before anything is drawn.
    fn frame_input(&self, cursor_visible: bool, spinner: usize) -> Option<FrameInput> {
        let running = self.running.as_ref()?;
        let size = running.size();
        let scale = running.scale();
        #[allow(clippy::cast_precision_loss)]
        let logical = (size.0 as f32 / scale, size.1 as f32 / scale);
        Some(FrameInput {
            size: logical,
            cursor_visible,
            spinner,
            scale,
        })
    }

    /// Stops the file listings, the searches and the preview parse whose
    /// picker is gone.
    fn check_walk(&mut self) {
        self.search.stop_closed(&self.editor);
        self.file.stop_closed(&self.editor);
    }

    /// Records a presented frame whose layout, `prepare` and draw started
    /// at `stamps`.
    fn presented(&mut self, [start, laid_out, prepared]: [Instant; 3]) {
        let now = Instant::now();
        let key_at = self.key_at.take();
        if let Some(key_at) = key_at {
            debug!(
                "key to present {} µs",
                now.duration_since(key_at).as_micros()
            );
        }
        self.ui.profile.frame(FrameSample {
            key_wait: key_at.map(|at| start.saturating_duration_since(at)),
            layout: laid_out.duration_since(start),
            prepare: prepared.duration_since(laid_out),
            draw: now.duration_since(prepared),
            key_to_present: key_at.map(|at| now.duration_since(at)),
        });
        if !self.ui.profile.first_frame_shown() {
            let took = now.duration_since(self.started);
            self.ui.profile.first_frame(took);
            debug!("startup to first frame {} µs", took.as_micros());
        }
    }

    /// Titles every OS window after the project, which they share.
    fn retitle(&self) {
        let title = self.title();
        let parked = self.parked.values().map(|parts| &parts.running);
        for running in std::iter::once(&self.running).chain(parked).flatten() {
            running.set_title(&title);
        }
    }

    /// Asks every window for a frame: they show the same documents.
    fn redraw_soon(&self) {
        let parked = self.parked.values().map(|parts| &parts.running);
        for running in std::iter::once(&self.running).chain(parked).flatten() {
            running.request_redraw();
        }
    }

    /// Carries out the requests the editor queued.
    fn requests(&mut self) {
        self.sync_window();
        for request in self.editor.take_requests() {
            let Some(request) = self.route_remote(request) else {
                continue;
            };
            match request {
                Request::Git(request) => domain!(self.git.request(request)),
                Request::Lsp(request) => domain!(self.lsp.request(request)),
                Request::File(request) => self.file_request(request),
                Request::Search(request) => domain!(self.search.request(request)),
                Request::Syntax(request) => domain!(self.syntax.request(request)),
                Request::Remote(request) => self.remote_request(request),
                Request::Session(request) => self.session_request(request),
                Request::Shell(request) => {
                    let program = self.session.config.settings.config.shell.clone();
                    domain!(self.shell.request(request, program));
                }
                Request::Agent(AgentRequest::OpenElsewhere {
                    editor,
                    conversation,
                    project,
                }) => self.go_elsewhere(Elsewhere::Window {
                    editor,
                    conversation,
                    project,
                }),
                Request::Agent(AgentRequest::TakeUp { root, session }) => {
                    self.go_elsewhere(Elsewhere::TakeUp { root, session });
                }
                Request::Agent(request) => domain!(self.agent.request(request)),
                Request::Ui(request) => self.ui_request(request),
            }
        }
        domain!(self.git.watch());
        domain!(self.file.watch());
    }

    fn token_done(&mut self, id: TokenId, token: String) {
        if let Some(at) = self
            .window_tokens
            .iter()
            .position(|(asked, ..)| *asked == id)
        {
            let (_, window, _) = self.window_tokens.remove(at);
            self.unopened.push((window, Some(token)));
            return;
        }
        if let Some(launch) = self.session.launch.take_if(|launch| launch.token == id) {
            self.launched(&launch.root, launch.how, Some(token), launch.shown);
            return;
        }
        domain!(self.agent.token_done(id, token));
    }

    fn token_timed_out(&mut self, now: Instant) {
        let (late, waiting) = std::mem::take(&mut self.window_tokens)
            .into_iter()
            .partition(|(.., deadline)| *deadline <= now);
        self.window_tokens = waiting;
        for (_, window, _) in late {
            debug!("no activation token in time for window {window}");
            self.unopened.push((window, None));
        }
        if let Some(launch) = self.session.launch.take_if(|launch| launch.deadline <= now) {
            debug!("no activation token in time");
            self.launched(&launch.root, launch.how, None, launch.shown);
        }
        domain!(self.agent.token_timed_out(now));
    }

    /// Goes on with a waiting switch, then a waiting quit.
    fn settle(&mut self, desktop: &mut dyn Desktop) {
        self.settle_switch();
        self.settle_quit(desktop);
        self.say_saves();
    }

    /// What waits for the saves running says so in their place.
    fn say_saves(&mut self) {
        let wait = if self.quitting.is_some() {
            SaveWait::Quit
        } else if self.session.switch.waits() {
            SaveWait::Switch
        } else {
            SaveWait::Nothing
        };
        self.file.say_saves(wait);
    }

    /// Starts and ends what shows while the editor waits for it.
    fn follow(&mut self) {
        domain!(self.ui.follow());
        domain!(self.git.follow());
        domain!(self.file.follow());
    }

    /// Does what a domain's method asked for, in its order.
    fn then(&mut self, then: Vec<Then>) {
        for next in then {
            match next {
                Then::Requests => self.requests(),
                Then::Redraw => self.redraw_soon(),
                Then::CheckFiles => domain!(self.file.check_files()),
                Then::StopClosed => self.check_walk(),
                Then::CancelQuit(why) => {
                    if self.quitting.take().is_some() {
                        info!("quit cancelled: {why}");
                    }
                }
                Then::NextParse(document, side) => {
                    domain!(self.syntax.next_parse(document, side));
                }
                Then::FreeWords(words) => self.syntax.free(words),
            }
        }
    }

    /// Brings the loader and what loads up to `now` and asks for a frame
    /// of the focused window every `SPIN_STEP` while a spinner shows;
    /// every window gets one when what is said changed.
    fn animate(&mut self, now: Instant) {
        let silent = self.backend.remote().and_then(|remote| {
            let since = remote.client.silent_since(now)?;
            Some((format!("{} is not answering", remote.host()), since))
        });
        self.editor.activities_mut().set_silent(silent);
        let changed = self.editor.tick_activities(now);
        if changed {
            self.redraw_soon();
        }
        if !self.editor.is_animated() {
            self.spin = None;
        } else if self.spin.is_none_or(|due| due <= now) {
            self.spin = Some(now + SPIN_STEP);
            let focused = if self.shown == self.focused {
                self.running.as_ref()
            } else {
                self.parked
                    .get(&self.focused)
                    .and_then(|parts| parts.running.as_ref())
            };
            if let Some(running) = focused {
                running.request_redraw();
            }
        }
    }

    /// The step of the spinners at `now`.
    fn spinner(&self, now: Instant) -> usize {
        let steps = now.saturating_duration_since(self.started).as_millis() / SPIN_STEP.as_millis();
        usize::try_from(steps % glyph_ui::SPINNER_STEPS as u128).unwrap_or_default()
    }

    /// Exits for a pending quit once no save or commit runs, unless it is not forced
    /// and documents are still modified, which cancels it.
    fn settle_quit(&mut self, desktop: &mut dyn Desktop) {
        let Some(force) = self.quitting else {
            return;
        };
        if self.git.committing() {
            return;
        }
        match self.file.disk.quit_step(&self.editor, force) {
            QuitStep::Wait => {}
            QuitStep::Exit => self.exit(desktop),
            QuitStep::Cancel(names) => {
                let message = format!("not quit: {names} not saved");
                info!("{message}");
                self.quitting = None;
                self.editor.set_message(message);
                self.redraw_soon();
            }
        }
    }

    fn exit(&mut self, desktop: &mut dyn Desktop) {
        info!("quit");
        self.session.quit_write = self.session.saver.quit(&self.editor);
        self.queue_undo();
        self.quitting = None;
        self.running = None;
        self.parked.clear();
        desktop.exit();
    }

    /// Closing one of several windows closes it alone. Closing the last
    /// one asks as `:quit-all` does; closing it again while that question
    /// is open or a quit waits for saves exits at once.
    fn close_requested(&mut self, desktop: &mut dyn Desktop, window: glyph_editor::WindowId) {
        if self.editor.windows().len() > 1 {
            if let Err(error) = self.editor.close_window(window) {
                warn!("close window: {error}");
            }
            self.requests();
            return;
        }
        let asking = self
            .editor
            .prompt()
            .is_some_and(|prompt| matches!(prompt.kind(), PromptKind::Quit { .. }));
        if asking || self.quitting.is_some() {
            warn!("window closed again, quitting without waiting");
            self.exit(desktop);
            return;
        }
        let now = Instant::now();
        if let Err(error) = self.editor.run_typed("quit-all", now) {
            warn!("quit: {error}");
            self.editor.set_message(error.to_string());
        }
        self.after_input(now);
    }

    fn key(&mut self, press: &KeyPress, now: Instant) {
        if let Err(error) = self.editor.key(press, now) {
            warn!("{}: {error}", press.key);
            self.editor.set_message(error.to_string());
        }
    }

    /// What the last frame has under the pointer.
    fn hit(&self) -> Hit {
        match (&self.text, self.pointer.at) {
            (Some(text), Some(at)) => self.compositor.hit(&self.editor, text, at),
            _ => Hit::None,
        }
    }

    fn report(&mut self, result: Result<bool, EditorError>) -> bool {
        result.unwrap_or_else(|error| {
            warn!("pointer: {error}");
            self.editor.set_message(error.to_string());
            true
        })
    }

    fn set_shape(&mut self, shape: Shape) {
        if shape != self.pointer.shape
            && let Some(running) = &self.running
        {
            running.set_shape(shape);
            self.pointer.shape = shape;
        }
    }

    fn pointer_moved(&mut self, at: (f32, f32), now: Instant) {
        self.pointer.at = Some(at);
        let Some(held) = self.pointer.held else {
            let hit = self.hit();
            self.set_shape(match hit {
                Hit::Text { .. } => Shape::Text,
                Hit::DockEdge {
                    side: DockSide::Bottom,
                }
                | Hit::ViewEdge {
                    axis: Axis::Horizontal,
                    ..
                } => Shape::RowResize,
                Hit::DockEdge { .. } | Hit::ViewEdge { .. } => Shape::ColumnResize,
                _ => Shape::Arrow,
            });
            let mut changed = self.compositor.hover(hit);
            if let Hit::Dashboard { row: Some(row) } = hit {
                changed |= self.editor.hover_dashboard(row);
            }
            if changed {
                self.redraw_soon();
            }
            return;
        };
        if self.drag(held, at) {
            self.after_input(now);
        }
        self.pointer.autoscroll = match held {
            Held::Text { view, .. }
                if self.past_text(view, at).is_some() || self.past_side(view, at).is_some() =>
            {
                self.pointer.autoscroll.or(Some(now))
            }
            Held::Text { .. }
            | Held::Thumb { .. }
            | Held::HThumb { .. }
            | Held::Edge { .. }
            | Held::ViewEdge { .. } => None,
        };
    }

    /// The held drag follows the pointer at `at`.
    fn drag(&mut self, held: Held, at: (f32, f32)) -> bool {
        let Some(text) = &self.text else {
            return false;
        };
        match held {
            Held::Text { view, .. } => {
                let Some(pos) = self.compositor.text_at(&self.editor, text, view, at) else {
                    return false;
                };
                if let Ok(v) = self.editor.view(view)
                    && let Ok(doc) = self.editor.document(v.document())
                {
                    let column = grapheme_column(doc.text().slice(..), pos);
                    self.pointer.held = Some(Held::Text { view, column });
                }
                let dragged = self.editor.drag(view, pos);
                self.report(dragged)
            }
            Held::Thumb { view, grab } => {
                let Some(top) = self.compositor.scrollbar_top(view, at.1, grab) else {
                    return false;
                };
                let scrolled = self.editor.scroll_view_to(view, top);
                self.report(scrolled)
            }
            Held::HThumb { view, grab } => {
                let Some(left) = self.compositor.scrollbar_left(view, at.0, grab) else {
                    return false;
                };
                let scrolled = self.editor.scroll_view_x_to(view, left);
                self.report(scrolled)
            }
            Held::Edge { side } => self
                .compositor
                .dock_cells_at(text, side, at)
                .is_some_and(|cells| self.editor.resize_dock(side, cells)),
            Held::ViewEdge { edge, axis, grab } => {
                let along = match axis {
                    Axis::Vertical => at.0,
                    Axis::Horizontal => at.1,
                };
                #[allow(clippy::cast_possible_truncation)]
                let to = (along - grab).round() as i64;
                self.editor.drag_edge(edge, to)
            }
        }
    }

    /// The start of `line` in the view's text, its end past the last line.
    fn line_start(&self, view: glyph_editor::ViewId, line: usize) -> Option<usize> {
        let v = self.editor.view(view).ok()?;
        let text = self.editor.document(v.document()).ok()?.text();
        Some(if line < text.len_lines() {
            text.line_to_char(line)
        } else {
            text.len_chars()
        })
    }

    /// How far above (negative) or below the view's text the pointer is.
    fn past_text(&self, view: glyph_editor::ViewId, (_, y): (f32, f32)) -> Option<f32> {
        let area = self.compositor.text_area(view)?;
        if y < area.y {
            Some(y - area.y)
        } else if y >= area.y + area.height {
            Some(y - (area.y + area.height) + 1.0)
        } else {
            None
        }
    }

    /// How far left (negative) or right of the view's text the pointer
    /// is.
    fn past_side(&self, view: glyph_editor::ViewId, (x, _): (f32, f32)) -> Option<f32> {
        let area = self.compositor.text_area(view)?;
        if x < area.x {
            Some(x - area.x)
        } else if x >= area.x + area.width {
            Some(x - (area.x + area.width) + 1.0)
        } else {
            None
        }
    }

    /// One autoscroll step when it is due: lines past the top or bottom,
    /// cells past the left or right edge.
    fn autoscroll(&mut self, now: Instant) {
        let (Some(due), Some(Held::Text { view, column }), Some(at)) =
            (self.pointer.autoscroll, self.pointer.held, self.pointer.at)
        else {
            self.pointer.autoscroll = None;
            return;
        };
        if now < due {
            return;
        }
        let (past, side) = (self.past_text(view, at), self.past_side(view, at));
        if past.is_none() && side.is_none() {
            self.pointer.autoscroll = None;
            return;
        }
        let (line_height, cell) = self.text.as_ref().map_or((0.0, 0.0), |text| {
            (text.settings().line_height, text.cell_width())
        });
        let mut changed = false;
        if let Some(side) = side {
            #[allow(clippy::cast_precision_loss)]
            let cells = mouse::autoscroll_lines(side.abs(), cell) as f32;
            let dx = cells * cell * side.signum();
            let scrolled = self.editor.scroll_view_x(view, dx);
            changed |= self.report(scrolled);
        }
        if let Some(past) = past {
            let lines = mouse::autoscroll_lines(past.abs(), line_height);
            #[allow(clippy::cast_possible_wrap)]
            let lines = if past < 0.0 {
                -(lines as isize)
            } else {
                lines as isize
            };
            let dragged = self.editor.drag_lines(view, lines, column);
            changed |= self.report(dragged);
        } else if let Some(text) = &self.text
            && let Some(pos) = self.compositor.text_at(&self.editor, text, view, at)
        {
            let dragged = self.editor.drag(view, pos);
            changed |= self.report(dragged);
        }
        if changed {
            self.after_input(now);
        }
        self.pointer.autoscroll = Some(now + mouse::AUTOSCROLL_STEP);
    }

    fn pointer_button(&mut self, button: MouseButton, state: ElementState, now: Instant) {
        if !self.pointer_on {
            return;
        }
        if state == ElementState::Released {
            if button == MouseButton::Left && self.pointer.held.take().is_some() {
                self.pointer.autoscroll = None;
                self.editor.release();
                self.after_input(now);
            }
            return;
        }
        let Some(at) = self.pointer.at else {
            return;
        };
        let count = self.pointer.clicks.press(now, at, button);
        let hit = self.hit();
        let closed = self.editor.popups().is_open();
        self.editor.close_popups();
        let changed = closed
            | match button {
                MouseButton::Left => self.left_press(hit, count, now),
                MouseButton::Middle => match hit {
                    Hit::Tab { document } => {
                        let closed = self.editor.close_tab(document);
                        self.report(closed)
                    }
                    _ => false,
                },
                _ => false,
            };
        if changed {
            self.after_input(now);
        }
    }

    fn left_press(&mut self, hit: Hit, count: u32, now: Instant) -> bool {
        if self.editor.picker().is_some() {
            let result = match hit {
                Hit::Picker { row: Some(row) } => self.editor.click_picker(row, count, now),
                Hit::Picker { row: None } | Hit::PickerPreview => Ok(false),
                _ => {
                    self.editor.close_picker();
                    Ok(true)
                }
            };
            return self.report(result);
        }
        if self.editor.explorer().is_some() {
            let result = match hit {
                Hit::Explorer { row: Some(row) } => self.editor.click_explorer(row, count),
                Hit::Explorer { row: None } | Hit::PickerPreview => Ok(false),
                _ => {
                    self.editor.close_explorer();
                    Ok(true)
                }
            };
            return self.report(result);
        }
        let kind = mouse::click_kind(self.modifiers);
        let (result, held) = match hit {
            Hit::Text { view, pos } => (
                self.editor.click(view, pos, Unit::of_clicks(count), kind),
                Some(Held::Text { view, column: 0 }),
            ),
            Hit::Gutter { view, line } => (
                self.editor.click_line(view, line, kind),
                Some(Held::Text { view, column: 0 }),
            ),
            Hit::Virtual { view, line, .. } => (
                self.line_start(view, line).map_or(Ok(false), |pos| {
                    self.editor.click(view, pos, Unit::Grapheme, kind)
                }),
                Some(Held::Text { view, column: 0 }),
            ),
            Hit::Scrollbar { view, part } => {
                let (result, grab) = match part {
                    Bar::Thumb { grab } => (Ok(false), grab),
                    Bar::Track { top, grab } => (self.editor.scroll_view_to(view, top), grab),
                };
                (result, Some(Held::Thumb { view, grab }))
            }
            Hit::HScrollbar { view, part } => {
                let (result, grab) = match part {
                    HBar::Thumb { grab } => (Ok(false), grab),
                    HBar::Track { left, grab } => (self.editor.scroll_view_x_to(view, left), grab),
                };
                (result, Some(Held::HThumb { view, grab }))
            }
            Hit::Status { view } => (self.editor.click_status(view), None),
            Hit::AgentStatus { view } => (self.editor.click_agent_status(view, now), None),
            Hit::AgentTasks { view, task } => (self.editor.click_agent_tasks(view, task), None),
            Hit::Breadcrumb { view, part } => (self.editor.click_breadcrumb(view, part, now), None),
            Hit::Tab { document } | Hit::TabEdge { document, .. } => {
                (self.editor.click_tab(document), None)
            }
            Hit::Dashboard { row: Some(row) } => {
                let how = if self.modifiers.control_key() {
                    ProjectOpen::NewWindow
                } else {
                    ProjectOpen::Switch
                };
                (self.editor.click_dashboard(row, how, now), None)
            }
            Hit::Panel { side, row } => (self.editor.click_panel(side, row, count), None),
            Hit::PanelTab { panel, .. } => (Ok(self.editor.click_panel_tab(panel)), None),
            Hit::DockEdge { side } => (Ok(false), Some(Held::Edge { side })),
            Hit::ViewEdge { edge, axis, grab } => {
                (Ok(false), Some(Held::ViewEdge { edge, axis, grab }))
            }
            Hit::Minibuffer
            | Hit::Picker { .. }
            | Hit::Explorer { .. }
            | Hit::PickerPreview
            | Hit::Popup
            | Hit::Dashboard { row: None }
            | Hit::None => (Ok(false), None),
        };
        let keep = match result {
            Ok(true) => true,
            Ok(false) => matches!(
                held,
                Some(
                    Held::Thumb { .. }
                        | Held::HThumb { .. }
                        | Held::Edge { .. }
                        | Held::ViewEdge { .. }
                )
            ),
            Err(_) => false,
        };
        if keep {
            self.pointer.held = held;
        }
        self.report(result)
    }

    fn pointer_wheel(&mut self, delta: MouseScrollDelta, now: Instant) {
        if !self.pointer_on {
            return;
        }
        match self.hit() {
            Hit::Popup => {
                self.popup_wheel(delta, now);
                return;
            }
            hit @ (Hit::Picker { .. } | Hit::Explorer { .. } | Hit::PickerPreview) => {
                self.picker_wheel(delta, hit == Hit::PickerPreview, now);
                return;
            }
            Hit::Panel { side, .. } | Hit::PanelTab { side, .. } => {
                self.panel_wheel(side, delta, now);
                return;
            }
            _ => {}
        }
        let (Hit::Text { view, .. }
        | Hit::Gutter { view, .. }
        | Hit::Virtual { view, .. }
        | Hit::Scrollbar { view, .. }
        | Hit::HScrollbar { view, .. }
        | Hit::Status { view }
        | Hit::AgentStatus { view }
        | Hit::AgentTasks { view, .. }
        | Hit::Breadcrumb { view, .. }) = self.hit()
        else {
            return;
        };
        let (Some(text), Some(running)) = (&self.text, &self.running) else {
            return;
        };
        let line_height = text.settings().line_height;
        let cell = text.cell_width();
        let scale = running.scale();
        let editor = &self.editor;
        self.pointer.wheel.keep(|view| editor.view(view).is_ok());
        let shift = self.modifiers.shift_key();
        let dx = self
            .pointer
            .wheel
            .pixels(view, delta, shift, self.scroll_lines, cell, scale);
        let notch = matches!(delta, MouseScrollDelta::LineDelta(..));
        let lines = if shift && notch {
            0
        } else {
            self.pointer
                .wheel
                .lines(view, delta, self.scroll_lines, line_height, scale)
        };
        let mut changed = false;
        if dx != 0.0 {
            let scrolled = self.editor.scroll_view_x(view, dx);
            changed |= self.report(scrolled);
        }
        if lines != 0 {
            let scrolled = self.editor.scroll_view(view, lines);
            changed |= self.report(scrolled);
        }
        if changed {
            self.after_input(now);
        }
    }

    /// The wheel over the picker scrolls its list, or over the preview
    /// the preview, in steps of the focused view's wheel count.
    fn picker_wheel(&mut self, delta: MouseScrollDelta, preview: bool, now: Instant) {
        let (Some(text), Some(running)) = (&self.text, &self.running) else {
            return;
        };
        let line_height = text.settings().line_height;
        let scale = running.scale();
        let view = self.editor.focused();
        let lines = self
            .pointer
            .wheel
            .lines(view, delta, self.scroll_lines, line_height, scale);
        let scrolled = lines != 0
            && if preview {
                self.editor.scroll_picker_preview(lines)
            } else {
                self.editor.scroll_picker(lines)
            };
        if scrolled {
            self.after_input(now);
        }
    }

    /// The wheel over a dock scrolls its rows, in steps of the focused
    /// view's wheel count.
    fn panel_wheel(&mut self, side: DockSide, delta: MouseScrollDelta, now: Instant) {
        let (Some(text), Some(running)) = (&self.text, &self.running) else {
            return;
        };
        let line_height = text.settings().line_height;
        let scale = running.scale();
        let view = self.editor.focused();
        let lines = self
            .pointer
            .wheel
            .lines(view, delta, self.scroll_lines, line_height, scale);
        if lines != 0 && self.editor.scroll_panel(side, lines) {
            self.after_input(now);
        }
    }

    /// The wheel over a popup scrolls it, in steps of the focused view's
    /// wheel count.
    fn popup_wheel(&mut self, delta: MouseScrollDelta, now: Instant) {
        let (Some(text), Some(running)) = (&self.text, &self.running) else {
            return;
        };
        let line_height = text.settings().line_height;
        let scale = running.scale();
        let view = self.editor.focused();
        let lines = self
            .pointer
            .wheel
            .lines(view, delta, self.scroll_lines, line_height, scale);
        if lines != 0 && self.editor.scroll_popup(lines) {
            self.after_input(now);
        }
    }

    fn after_input(&mut self, now: Instant) {
        self.editor.settle_dashboard();
        self.requests();
        self.check_walk();
        self.session.recovery.sync(&self.editor, now, true);
        self.session.saver.input(now);
        self.key_at.get_or_insert(now);
        self.blink.on_input(now);
        let Some(running) = &self.running else {
            return;
        };
        let prompting = self
            .editor
            .prompt()
            .is_some_and(|prompt| ime_prompt(prompt.kind()));
        let filtering = self
            .editor
            .explorer()
            .is_some_and(|explorer| explorer.mode() == ExplorerMode::Filter);
        let panel_filtering = match self.editor.focused_on() {
            Focus::Panel(id) => self
                .editor
                .panel(id)
                .is_some_and(|panel| panel.list().is_filtering()),
            Focus::View(_) => false,
        };
        let allowed = self.editor.mode() == Mode::Insert
            || prompting
            || filtering
            || panel_filtering
            || self.editor.picker().is_some();
        if allowed != self.ime.allowed {
            running.set_ime_allowed(allowed);
            self.ime = ImeState {
                allowed,
                area: None,
            };
        }
        self.redraw_soon();
    }

    fn redraw(&mut self, desktop: &mut dyn Desktop) {
        let start = Instant::now();
        let cursor_visible = self.shown != self.focused || self.blink.visible();
        let spinner = self.spinner(start);
        let Some(input) = self.frame_input(cursor_visible, spinner) else {
            return;
        };
        self.sync_logo(input);
        let (Some(running), Some(text)) = (&mut self.running, &mut self.text) else {
            return;
        };
        for (side, rows, columns) in self.compositor.dock_sizes(&self.editor, text, input) {
            self.editor.set_dock_size(side, rows, columns);
        }
        if let Some(room) = self.compositor.layout_room(&self.editor, text, input) {
            self.editor.set_layout_room(room);
        }
        for PaneViewport {
            view,
            rows,
            columns,
            width,
        } in self.compositor.viewports(&self.editor, text, input)
        {
            if let Err(error) = self.editor.set_view_size(view, rows, columns) {
                warn!("{error}");
            }
            if let Err(error) = self.editor.set_view_width(view, width) {
                warn!("{error}");
            }
        }
        let mut asked = false;
        if let Some((rows, preview)) = self.compositor.picker_rows(&self.editor, text, input) {
            asked = self.editor.set_picker_room(rows, preview);
        }
        if let Some((columns, rows)) = self.compositor.popup_size(&self.editor, text, input) {
            self.editor.set_popup_size(columns, rows);
        }
        self.compositor.shape(&self.editor, text, input);
        for (view, measured) in self.compositor.follows(&self.editor, text) {
            if let Err(error) = self.editor.follow_x(view, measured) {
                warn!("{error}");
            }
        }
        let scene = self.compositor.render(&self.editor, text);
        let caret = self.compositor.caret();
        if self.ime.allowed
            && caret != self.ime.area
            && let Some(rect) = caret
        {
            running.set_ime_area(rect);
            self.ime.area = caret;
        }
        let stats = self.compositor.stats();
        let laid_out = Instant::now();
        let prepared = running.prepare(text, &scene);
        let prepared_at = Instant::now();
        if stats.shaped > 0 {
            debug!(
                "top line {}: shaped {} lines ({} cached, {} evicted), {} lines in the cache, {} glyphs",
                self.editor.focused_view().top(),
                stats.shaped,
                stats.hits,
                stats.evicted,
                text.cached_lines(),
                running.glyphs()
            );
        }
        let drawn = running.present(&scene);
        if let Err(error) = prepared {
            warn!("{error}");
        }
        match drawn {
            Ok(Drawn::Presented) => self.presented([start, laid_out, prepared_at]),
            Ok(Drawn::Skipped) => {}
            Ok(Drawn::Retry) => running.request_redraw(),
            Err(error) => self.fail(desktop, error),
        }
        if asked {
            self.requests();
        }
    }

    fn resumed(&mut self, desktop: &mut dyn Desktop) {
        if self.running.is_some() || self.fatal.is_some() {
            return;
        }
        self.sync_window();
        let token = self.activation.take();
        self.unopened.insert(0, (self.shown, token));
        let others = self
            .editor
            .windows()
            .into_iter()
            .filter(|&id| id != self.shown);
        self.unopened.extend(others.map(|id| (id, None)));
        self.open_windows(desktop);
    }

    /// Worker results are ready.
    fn woken(&mut self, desktop: &mut dyn Desktop) {
        let results = self.workers.take_timed();
        self.take_results(desktop, results);
    }

    fn take_results(
        &mut self,
        desktop: &mut dyn Desktop,
        results: Vec<(Outcome, Option<Duration>)>,
    ) {
        for (outcome, took) in results {
            if let (Some(kind), Some(took)) = (job_kind(&outcome), took) {
                self.ui.profile.job(kind, took);
            }
            self.finished(desktop, outcome);
        }
        self.requests();
        if self.editor.dashboard().is_some() {
            self.editor.settle_dashboard();
            if self.editor.dashboard().is_none() {
                self.redraw_soon();
            }
        }
        self.session
            .recovery
            .sync(&self.editor, Instant::now(), false);
        self.settle(desktop);
    }

    fn window_event(&mut self, desktop: &mut dyn Desktop, screen: ScreenId, event: Event) {
        let Some(window) = self.window_of(screen) else {
            return;
        };
        match event {
            Event::Close => {
                info!("window close requested");
                self.close_requested(desktop, window);
            }
            Event::Redraw => {
                self.in_window(window, false, |app| app.redraw(desktop));
            }
            Event::Resized(size) => self.in_window(window, false, |app| {
                if let Some(running) = &mut app.running {
                    running.resize(size);
                    running.request_redraw();
                }
            }),
            Event::Scaled(scale) => {
                debug!("scale factor {scale}");
                self.in_window(window, false, |app| {
                    if let Some(running) = &mut app.running {
                        running.rescale(scale);
                        running.request_redraw();
                    }
                });
            }
            Event::Modifiers(modifiers) => {
                self.in_window(window, false, |app| app.modifiers = modifiers);
            }
            Event::PointerMoved(position) => self.in_window(window, false, |app| {
                if let Some(running) = &app.running {
                    let at = mouse::logical(position, running.scale());
                    app.pointer_moved(at, Instant::now());
                }
            }),
            Event::PointerLeft => self.in_window(window, false, |app| {
                if app.pointer.held.is_none() {
                    app.pointer.at = None;
                }
                if app.compositor.hover(Hit::None) {
                    app.redraw_soon();
                }
            }),
            Event::Button(button, state) => {
                let input = state == ElementState::Pressed;
                self.in_window(window, input, |app| {
                    app.pointer_button(button, state, Instant::now());
                });
            }
            Event::Wheel(delta) => self.in_window(window, false, |app| {
                app.pointer_wheel(delta, Instant::now());
            }),
            Event::Key(press) => self.in_window(window, true, |app| {
                let now = Instant::now();
                if let Some(press) = &press {
                    app.key(press, now);
                }
                app.after_input(now);
            }),
            Event::Text(text) => self.in_window(window, true, |app| {
                let now = Instant::now();
                if let Err(error) = app.editor.insert_text(&text, now) {
                    warn!("input method: {error}");
                    app.editor.set_message(error.to_string());
                }
                app.after_input(now);
            }),
            Event::Token(id, token) => self.token_done(id, token),
            Event::Occluded(occluded) => debug!("window {window} occluded {occluded}"),
            Event::Focused(focused) => {
                debug!("window {window} focused {focused}");
                if focused {
                    self.focused = window;
                    self.in_window(window, true, |app| {
                        app.agent_window_focused(window);
                        domain!(app.file.check_files());
                        domain!(app.git.refresh());
                        app.editor.refresh_git_log();
                        app.editor.refresh_explorer();
                        app.editor.refresh_explorer_git();
                        app.requests();
                        app.redraw_soon();
                    });
                }
            }
            Event::Other => {}
        }
        self.settle(desktop);
    }

    fn about_to_wait(&mut self, desktop: &mut dyn Desktop) {
        let now = Instant::now();
        self.token_timed_out(now);
        if self.running.is_some() || !self.parked.is_empty() {
            self.open_windows(desktop);
        }
        self.paste_timed_out(now);
        self.autoscroll(now);
        if self.blink.on_time(now)
            && let Some(running) = &self.running
        {
            running.request_redraw();
        }
        self.settle(desktop);
        domain!(self.session.write_recovery(now));
        domain!(self.session.write_session(now));
        domain!(self.lsp.tick(now));
        self.editor.settle_blame(now);
        if self.editor.deadline().is_some_and(|due| due <= now) {
            self.editor.tick(now);
            self.requests();
            self.redraw_soon();
        }
        self.follow();
        self.animate(now);
        domain!(self.agent.tell_watchers(now));
        let paste = self.ui.paste_deadline.map(|(_, at)| at);
        let deadline = [
            self.blink.next_deadline(),
            paste,
            self.session.recovery.deadline(),
            self.session.saver.deadline(),
            self.lsp.servers.deadline(),
            self.editor.deadline(),
            self.spin,
            self.editor.activity_deadline(now),
            self.pointer.autoscroll,
            self.session.launch.as_ref().map(|launch| launch.deadline),
            self.window_tokens
                .iter()
                .map(|(.., deadline)| *deadline)
                .min(),
            self.agent.deadline(),
        ]
        .into_iter()
        .flatten()
        .min();
        desktop.wake_at(deadline);
    }
}

#[cfg(test)]
mod tests;
