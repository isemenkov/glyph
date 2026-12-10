use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use glyph_config::Config;
use glyph_editor::{PasteError, Place, SelectionTarget, UiRequest};
use glyph_render::{Image, TextSystem};
use log::{debug, info, warn};
use wayland_client::Connection;
use winit::event_loop::ActiveEventLoop;

use super::ssh::Route;
use super::{App, Ctx, Then, follow, measure, text_settings};
use crate::activity::{Guard, Shown};
use crate::clipboard::{Clipboard, ClipboardEvent, PASTE_TIMEOUT};
use crate::outcome::{Outcome, UiOutcome};
use crate::profile::{JobKind, Profile};
use crate::workers::Workers;
use crate::{config_files, link, project};

/// The clipboard, the timings and the log.
#[derive(Debug)]
pub(super) struct UiDomain {
    clipboard: Clipboard,
    /// The system paste input waits for, and when it gives up.
    pub(super) paste_deadline: Option<(u64, Instant)>,
    pasting: Option<Guard>,
    pub(super) profile: Profile,
    pub(super) log: Option<PathBuf>,
}

impl UiDomain {
    pub(super) fn new(clipboard: Clipboard, log: Option<PathBuf>) -> Self {
        Self {
            clipboard,
            paste_deadline: None,
            pasting: None,
            profile: Profile::new(),
            log,
        }
    }

    /// Starts and ends what shows while input waits for a paste.
    pub(super) fn follow(&mut self, ctx: &mut Ctx<'_>) {
        let waits = self.paste_deadline.is_some();
        follow(&mut self.pasting, waits, ctx.loader, "pasting");
    }

    /// Shows the timings since the last report in the status bar and the
    /// whole table in the log, then starts over.
    fn profile_report(&mut self, ctx: &mut Ctx<'_>) {
        let build = if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        };
        let report = self.profile.report(build);
        info!("{}", report.table);
        ctx.editor.set_message(report.status);
        ctx.then(Then::Redraw);
    }
}

impl App {
    pub(super) fn ui_request(&mut self, request: UiRequest) {
        match request {
            UiRequest::Quit { force } => {
                self.quitting = Some(force || self.quitting.unwrap_or(false));
            }
            UiRequest::NewWindow { window } => self.ask_window_token(window),
            UiRequest::CloseWindow { window } => self.close_window(window),
            UiRequest::ProfileReport => domain!(self.ui.profile_report()),
            UiRequest::OpenLog => match self.ui.log.clone() {
                Some(path) => self.open_file(&path, Place::Focused),
                None => self.editor.set_message("no log file, logging to stderr"),
            },
            UiRequest::SetSelection { target, text } => match self.ui.clipboard.set(target, text) {
                Ok(()) => self.editor.set_selection_owned(target, true),
                Err(error) => {
                    debug!("{target:?} selection: {error}");
                    self.editor.set_clipboard_available(false);
                }
            },
            UiRequest::Paste { target, seq } => match self.ui.clipboard.paste(target, seq) {
                Ok(()) => self.ui.paste_deadline = Some((seq, Instant::now() + PASTE_TIMEOUT)),
                Err(error) => self.pasted(seq, target, Err(error)),
            },
            UiRequest::CopyLocation { path, lines } => domain!(self, copy_location(path, lines)),
            UiRequest::OpenUrl { url } => domain!(self, open_link(url)),
            UiRequest::SetTheme { name } => domain!(self.session.switch_theme(name)),
        }
    }

    pub(super) fn ui_finished(&mut self, event_loop: &ActiveEventLoop, outcome: UiOutcome) {
        match outcome {
            UiOutcome::Fonts(Ok(text)) => {
                debug!(
                    "fonts ready {} µs after start",
                    self.started.elapsed().as_micros()
                );
                let mut text = *text;
                text.set_settings(text_settings(&self.session.config.settings.config));
                self.editor.set_measure(measure(&text));
                self.text = Some(text);
                self.redraw_soon();
            }
            UiOutcome::Fonts(Err(message)) => {
                self.fail(event_loop, format!("cannot load fonts: {message}"));
            }
            UiOutcome::Clipboard(event) => self.clipboard(event),
            UiOutcome::Logo(window, result) => self.logo_decoded(window, result),
            UiOutcome::LogoResized(window, size, result) => self.logo_resized(window, size, result),
            UiOutcome::ThemeRead { seq, name, result } => self.theme_read(seq, &name, result),
            UiOutcome::Located { path, lines } => domain!(self, located(path, &lines)),
            UiOutcome::LinkOpened(result) => domain!(self, link_opened(result)),
            UiOutcome::Activity(event) => event.apply(&mut self.editor),
        }
    }

    fn clipboard(&mut self, event: ClipboardEvent) {
        match event {
            ClipboardEvent::Pasted {
                seq,
                target,
                result,
            } => self.pasted(seq, target, result),
            ClipboardEvent::Lost(target) => {
                debug!("another app took the {target:?} selection");
                self.editor.set_selection_owned(target, false);
            }
            ClipboardEvent::Disconnected => self.editor.set_clipboard_available(false),
        }
    }

    /// Hands a system paste to the editor, which then runs the input held
    /// while it waited.
    fn pasted(&mut self, seq: u64, target: SelectionTarget, result: Result<String, PasteError>) {
        if let Some((waited, deadline)) = self.ui.paste_deadline
            && waited == seq
        {
            self.ui.paste_deadline = None;
            if let Some(asked) = deadline.checked_sub(PASTE_TIMEOUT) {
                self.ui.profile.job(JobKind::Paste, asked.elapsed());
            }
        }
        if result == Err(PasteError::Unavailable) {
            self.editor.set_clipboard_available(false);
        }
        let now = Instant::now();
        if let Err(error) = self.editor.paste_result(seq, target, result, now) {
            warn!("paste: {error}");
            self.editor.set_message(error.to_string());
        }
        self.after_input(now);
    }

    /// Gives up a paste past its deadline.
    pub(super) fn paste_timed_out(&mut self, now: Instant) {
        let Some((seq, at)) = self.ui.paste_deadline else {
            return;
        };
        if now < at {
            return;
        }
        self.ui.paste_deadline = None;
        if let Err(error) = self.editor.paste_timeout(seq) {
            warn!("paste: {error}");
            self.editor.set_message(error.to_string());
        }
        self.after_input(now);
    }

    /// The theme of the newest `:theme` goes under the `[colors]` of
    /// `config.toml` until the next config reload.
    fn theme_read(
        &mut self,
        seq: u64,
        name: &str,
        result: Result<Box<glyph_config::Theme>, Vec<String>>,
    ) {
        if seq != self.session.config.theme_seq {
            return;
        }
        match result {
            Ok(theme) => {
                let settings = self.session.config.settings.with_theme(name, *theme);
                self.apply_config(settings);
                self.editor.set_message(format!("theme {name}"));
            }
            Err(problems) => {
                for problem in &problems {
                    warn!("{problem}");
                }
                if let Some(message) = config_files::startup_message(&problems) {
                    self.editor.set_message(message);
                }
            }
        }
        self.redraw_soon();
    }

    fn logo_decoded(&mut self, window: glyph_editor::WindowId, result: Result<Image, String>) {
        if window == self.shown {
            self.logo.decoded(result);
        } else if let Some(parts) = self.parked.get_mut(&window) {
            parts.logo.decoded(result);
        }
        self.redraw_soon();
    }

    fn logo_resized(
        &mut self,
        window: glyph_editor::WindowId,
        size: (u32, u32),
        result: Result<Image, String>,
    ) {
        if window == self.shown {
            self.logo.resized(size, result);
        } else if let Some(parts) = self.parked.get_mut(&window) {
            parts.logo.resized(size, result);
        }
        self.redraw_soon();
    }
}

/// Resolves the path a location reference shows on a worker, since it
/// looks for the repository on disk.
fn copy_location(ctx: &mut Ctx<'_>, path: PathBuf, lines: Vec<RangeInclusive<usize>>) {
    let working = ctx.editor.working_dir().to_path_buf();
    let failed = lines.clone();
    let started = ctx.workers.blocking(
        move || {
            Outcome::Ui(UiOutcome::Located {
                path: Ok(project::location_path(&path, &working)),
                lines,
            })
        },
        move |message| {
            Outcome::Ui(UiOutcome::Located {
                path: Err(message),
                lines: failed,
            })
        },
    );
    if let Err(message) = started {
        warn!("{message}");
        ctx.editor
            .set_message(format!("cannot copy the location: {message}"));
    }
}

fn located(ctx: &mut Ctx<'_>, path: Result<String, String>, lines: &[RangeInclusive<usize>]) {
    match path {
        Ok(path) => ctx.editor.location_result(&path, lines),
        Err(message) => ctx
            .editor
            .set_message(format!("cannot copy the location: {message}")),
    }
    ctx.then(Then::Requests);
    ctx.then(Then::Redraw);
}

/// Starts the browser opener on a worker, since a spawn can block.
fn open_link(ctx: &mut Ctx<'_>, url: String) {
    let started = ctx.workers.blocking(
        move || {
            Outcome::Ui(UiOutcome::LinkOpened(link::open(
                Path::new(link::OPENER),
                &url,
            )))
        },
        |message| {
            Outcome::Ui(UiOutcome::LinkOpened(Err(format!(
                "{} failed: {message}",
                link::OPENER
            ))))
        },
    );
    if let Err(message) = started {
        link_opened(ctx, Err(format!("{} failed: {message}", link::OPENER)));
    }
}

fn link_opened(ctx: &mut Ctx<'_>, result: Result<(), String>) {
    if let Err(message) = result {
        warn!("{message}");
        ctx.editor.set_message(message);
        ctx.then(Then::Redraw);
    }
}

pub(super) const fn job_kind(outcome: &UiOutcome) -> Option<JobKind> {
    Some(match outcome {
        UiOutcome::Fonts(_) => JobKind::Fonts,
        UiOutcome::Logo(..) | UiOutcome::LogoResized(..) => JobKind::Logo,
        UiOutcome::ThemeRead { .. } => JobKind::Config,
        UiOutcome::Clipboard(_)
        | UiOutcome::Located { .. }
        | UiOutcome::LinkOpened(_)
        | UiOutcome::Activity(_) => return None,
    })
}

/// The system clipboard on a Wayland connection of its own; without one
/// `+` and `*` stay inside Glyph.
pub(super) fn connect_clipboard(workers: &Workers<Outcome>) -> Clipboard {
    let connected = Connection::connect_to_env()
        .map_err(|e| format!("cannot connect to the Wayland display: {e}"))
        .and_then(|conn| Clipboard::connect(conn, Arc::new(workers.spawner())));
    match connected {
        Ok(clipboard) => clipboard,
        Err(message) => {
            warn!("{message}, the system clipboard is not available");
            Clipboard::unavailable()
        }
    }
}

/// Loads the fonts on a thread of their own.
pub(super) fn load_fonts(workers: &Workers<Outcome>, config: &Config) -> Result<(), String> {
    let text = text_settings(config);
    workers.blocking(
        move || Outcome::Ui(UiOutcome::Fonts(Ok(Box::new(TextSystem::new(text))))),
        |message| Outcome::Ui(UiOutcome::Fonts(Err(message))),
    )
}

pub(crate) fn shown(request: &UiRequest) -> Shown {
    match request {
        UiRequest::Paste { .. } => Shown::Followed,
        UiRequest::Quit { .. }
        | UiRequest::NewWindow { .. }
        | UiRequest::CloseWindow { .. }
        | UiRequest::OpenLog
        | UiRequest::ProfileReport
        | UiRequest::SetSelection { .. }
        | UiRequest::CopyLocation { .. }
        | UiRequest::OpenUrl { .. }
        | UiRequest::SetTheme { .. } => Shown::Nothing,
    }
}

pub(super) const fn route(request: &UiRequest) -> Route {
    match request {
        UiRequest::Quit { .. }
        | UiRequest::NewWindow { .. }
        | UiRequest::CloseWindow { .. }
        | UiRequest::ProfileReport
        | UiRequest::SetSelection { .. }
        | UiRequest::Paste { .. }
        | UiRequest::CopyLocation { .. }
        | UiRequest::OpenUrl { .. }
        | UiRequest::SetTheme { .. } => Route::Here,
        UiRequest::OpenLog => Route::Refused("log"),
    }
}
