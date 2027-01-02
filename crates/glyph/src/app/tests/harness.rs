//! An `App` with real workers and files in a directory of its own, on a
//! desktop that only records what is asked of it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use glyph_config::{Key, KeyCode, KeySequence, Modifiers};
use glyph_editor::{Document, Editor, KeyPress, PreviewBody, PromptKind};
use glyph_render::{Drawn, Gpu, Image, ImageId, Rect, RenderError, Renderer, Scene, TextSystem};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::ModifiersState;

use super::super::window::{Desktop, Event, Screen, ScreenId, TokenId};
use super::super::{App, ConfigFiles, Host, Start, StateFiles, finish, text_settings};
use crate::agent::AgentFiles;
use crate::clipboard::Clipboard;
use crate::files::walk;
use crate::instance::{self, Claim};
use crate::lsp::Groups;
use crate::mouse::Shape;
use crate::outcome::{FileOutcome, Outcome, UiOutcome};
use crate::paths::Paths;
use crate::recovery::Shared;
use crate::test_dir::TestDir;
use crate::workers::{Spawner, Workers};
use crate::{laravel, remote, session};

/// How long `until` waits for a state.
const LIMIT: Duration = Duration::from_secs(20);

/// What a window was told.
#[derive(Debug, Default)]
pub(super) struct Seen {
    pub(super) id: u64,
    pub(super) title: String,
    /// The activation token it was opened with.
    pub(super) token: Option<String>,
    pub(super) size: (u32, u32),
    pub(super) scale: f32,
    redraw: bool,
    pub(super) frames: usize,
    pub(super) scene: Scene,
    pub(super) shape: Shape,
    pub(super) ime: bool,
    pub(super) ime_area: Option<Rect>,
    /// The tokens asked for.
    pub(super) asked: Vec<TokenId>,
    /// Why it gives no tokens.
    pub(super) no_tokens: Option<&'static str>,
    pub(super) images: usize,
    /// How the next frames end, before all others are shown.
    pub(super) draws: Vec<Result<Drawn, String>>,
    pub(super) closed: bool,
}

#[derive(Debug)]
struct FakeScreen {
    seen: Rc<RefCell<Seen>>,
    images: Option<(Gpu, Renderer)>,
}

impl Drop for FakeScreen {
    fn drop(&mut self) {
        self.seen.borrow_mut().closed = true;
    }
}

impl Screen for FakeScreen {
    fn id(&self) -> ScreenId {
        ScreenId(self.seen.borrow().id)
    }

    fn size(&self) -> (u32, u32) {
        self.seen.borrow().size
    }

    fn scale(&self) -> f32 {
        self.seen.borrow().scale
    }

    fn resize(&mut self, size: (u32, u32)) {
        self.seen.borrow_mut().size = size;
    }

    fn rescale(&mut self, scale: f32) {
        self.seen.borrow_mut().scale = scale;
    }

    fn request_redraw(&self) {
        self.seen.borrow_mut().redraw = true;
    }

    fn set_title(&self, title: &str) {
        title.clone_into(&mut self.seen.borrow_mut().title);
    }

    fn set_shape(&self, shape: Shape) {
        self.seen.borrow_mut().shape = shape;
    }

    fn set_ime_allowed(&self, allowed: bool) {
        self.seen.borrow_mut().ime = allowed;
    }

    fn set_ime_area(&self, area: Rect) {
        self.seen.borrow_mut().ime_area = Some(area);
    }

    fn ask_token(&self, token: TokenId) -> Result<(), String> {
        let mut seen = self.seen.borrow_mut();
        if let Some(why) = seen.no_tokens {
            return Err(why.to_owned());
        }
        seen.asked.push(token);
        Ok(())
    }

    /// Only a renderer makes an `ImageId`, so a software one is opened for
    /// the first image.
    fn add_image(&mut self, image: &Image) -> ImageId {
        let (gpu, renderer) = self.images.get_or_insert_with(|| {
            let gpu = Gpu::headless(true).unwrap_or_else(|err| panic!("{err}"));
            let renderer = Renderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
            (gpu, renderer)
        });
        self.seen.borrow_mut().images += 1;
        renderer.add_image(gpu, image)
    }

    fn remove_image(&mut self, image: ImageId) {
        if let Some((_, renderer)) = &mut self.images {
            renderer.remove_image(image);
        }
        self.seen.borrow_mut().images -= 1;
    }

    fn prepare(&mut self, _: &mut TextSystem, scene: &Scene) -> Result<(), RenderError> {
        self.seen.borrow_mut().scene = scene.clone();
        Ok(())
    }

    fn glyphs(&self) -> usize {
        0
    }

    fn present(&mut self, _: &Scene) -> Result<Drawn, String> {
        let mut seen = self.seen.borrow_mut();
        if !seen.draws.is_empty() {
            return seen.draws.remove(0);
        }
        seen.frames += 1;
        Ok(Drawn::Presented)
    }
}

#[derive(Debug, Default)]
pub(super) struct FakeDesktop {
    /// Every window opened, closed ones too.
    pub(super) windows: Vec<Rc<RefCell<Seen>>>,
    /// Why the next window does not open.
    pub(super) refuse: Option<&'static str>,
    /// Why windows opened from now on give no tokens.
    pub(super) no_tokens: Option<&'static str>,
    pub(super) exited: bool,
    pub(super) wake: Option<Instant>,
}

impl Desktop for FakeDesktop {
    fn open(&mut self, title: &str, token: Option<String>) -> Result<Box<dyn Screen>, String> {
        if let Some(why) = self.refuse.take() {
            return Err(why.to_owned());
        }
        let seen = Rc::new(RefCell::new(Seen {
            id: self.windows.len() as u64 + 1,
            title: title.to_owned(),
            token,
            size: (800, 600),
            scale: 1.0,
            no_tokens: self.no_tokens,
            ..Seen::default()
        }));
        self.windows.push(Rc::clone(&seen));
        Ok(Box::new(FakeScreen { seen, images: None }))
    }

    fn exit(&mut self) {
        self.exited = true;
    }

    fn wake_at(&mut self, deadline: Option<Instant>) {
        self.wake = deadline;
    }
}

/// The directories and files a Glyph starts on; `Setup::start` starts it.
pub(super) struct Setup {
    pub(super) dir: TestDir,
    pub(super) project: PathBuf,
    file: Option<PathBuf>,
    target: Option<String>,
    activation: Option<String>,
    resume: Option<String>,
    run: Option<PathBuf>,
    pub(super) desktop: FakeDesktop,
}

impl Setup {
    /// An empty project, config and state, with `a.txt` in the project.
    pub(super) fn new() -> Self {
        let dir = TestDir::new("app");
        let root = fs::canonicalize(dir.path()).unwrap_or_else(|err| panic!("{err}"));
        for name in ["home", "config/glyph", "state", "bin"] {
            fs::create_dir_all(root.join(name)).unwrap_or_else(|err| panic!("{err}"));
        }
        fs::DirBuilder::new()
            .mode(0o700)
            .create(root.join("run"))
            .unwrap_or_else(|err| panic!("{err}"));
        let setup = Self {
            project: root.join("project"),
            dir,
            file: None,
            target: None,
            activation: None,
            resume: None,
            run: None,
            desktop: FakeDesktop::default(),
        };
        setup.write("a.txt", "one\ntwo\nthree\n")
    }

    /// Writes a file of the project.
    pub(super) fn write(self, name: &str, text: &str) -> Self {
        write(&self.project.join(name), text);
        self
    }

    pub(super) fn config(self, text: &str) -> Self {
        write(&self.path("config/glyph/config.toml"), text);
        self
    }

    /// Puts a shell script in place of a program.
    pub(super) fn program(self, name: &str, script: &str) -> Self {
        put_program(&self.path("bin"), name, script);
        self
    }

    /// Starts with a file of the project on the command line.
    pub(super) fn file(mut self, name: &str) -> Self {
        self.file = Some(self.project.join(name));
        self
    }

    pub(super) fn target(mut self, target: &str) -> Self {
        self.target = Some(target.to_owned());
        self
    }

    pub(super) fn activation(mut self, token: &str) -> Self {
        self.activation = Some(token.to_owned());
        self
    }

    /// Starts to go on with a conversation.
    pub(super) fn resuming(mut self, session: &str) -> Self {
        self.resume = Some(session.to_owned());
        self
    }

    /// Owns its project in the runtime dir `run`, which it may share with
    /// others.
    pub(super) fn running_in(mut self, run: &Path) -> Self {
        self.run = Some(run.to_path_buf());
        self
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        canonical(self.dir.path()).join(name)
    }

    fn host(&self) -> Host {
        let variables = [
            ("HOME", "home"),
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_STATE_HOME", "state"),
            ("XDG_CACHE_HOME", "cache"),
            ("XDG_RUNTIME_DIR", "run"),
        ];
        let mut variables: BTreeMap<&'static str, OsString> = variables
            .into_iter()
            .map(|(name, dir)| (name, self.path(dir).into_os_string()))
            .collect();
        if let Some(run) = &self.run {
            variables.insert("XDG_RUNTIME_DIR", run.clone().into_os_string());
        }
        Host::fake(variables, &self.path("bin"))
    }

    /// Starts as `main` does, and opens the first window.
    pub(super) fn start(self) -> Bench {
        self.start_with(|_| Clipboard::unavailable())
    }

    pub(super) fn start_with(
        mut self,
        clipboard: impl FnOnce(&Spawner<Outcome>) -> Clipboard,
    ) -> Bench {
        let host = self.host();
        let target = self.target.take().map(|target| {
            glyph_remote::Target::parse(target.as_bytes()).unwrap_or_else(|err| panic!("{err}"))
        });
        let authority = target.as_ref().map(remote::authority);
        let paths = Paths::resolve(|name| host.variable(name));
        let groups = Groups::default();
        let mut editor = Editor::with_builtin_commands();
        laravel::register(&mut editor).unwrap_or_else(|err| panic!("{err}"));
        let loaded = crate::load_config(&paths, &mut editor, None);
        crate::use_config(&mut editor, &loaded);
        editor.set_home(host.home());
        let root = target.is_none().then(|| walk::project_root(&self.project));
        if let Some(root) = &root {
            editor.set_directories(self.project.clone(), root.clone());
        }
        if let Some(session) = self.resume.take() {
            editor.take_up_agent(session);
        }
        let undo = crate::undo_files(&paths, target.as_ref());
        let paths = paths.unwrap_or_else(|err| panic!("{err}"));
        let shared = Shared::on(paths.recovery_dir(), authority.clone());
        let restore = loaded.settings.config.restore_session;
        let files = session::Files::new(&paths, root.as_deref(), restore, self.file.is_some())
            .on_target(authority);
        let workspace = crate::load_session(Some(&files), &mut editor);
        let instance = self.run.as_deref().zip(root.as_deref()).map(|(run, root)| {
            match instance::claim(Some(run), root, &[], None) {
                Claim::Own(listening) => listening,
                other => panic!("{other:?}"),
            }
        });
        let start = Start {
            at: Instant::now(),
            config_files: ConfigFiles {
                dir: Some(paths.config.clone()),
                env_level: None,
                settings: loaded.settings,
                languages: loaded.languages,
                snippets: loaded.snippets,
            },
            editor,
            keymap: loaded.keymap,
            file: self.file.take(),
            state: StateFiles {
                log: Some(paths.log_file()),
                recovery: Some(Arc::clone(&shared)),
                undo,
                groups,
                agent_files: AgentFiles::of(&paths),
                session: Some(files),
                workspace,
                activation: self.activation.take(),
                instance,
                remote: target,
            },
        };
        let (wake, woken) = mpsc::channel();
        let workers = Workers::new(
            2,
            Arc::new(move || {
                wake.send(()).ok();
            }),
        )
        .unwrap_or_else(|err| panic!("{err}"));
        let text = TextSystem::bundled_only(text_settings(&start.config_files.settings.config));
        let spawner = workers.spawner();
        spawner.deliver(Outcome::Ui(UiOutcome::Fonts(Ok(Box::new(text)))));
        let clipboard = clipboard(&spawner);
        let mut bench = Bench {
            app: App::new(start, workers, clipboard, host),
            desktop: std::mem::take(&mut self.desktop),
            woken,
            held: None,
            shared,
            setup: self,
        };
        bench.app.resumed(&mut bench.desktop);
        bench.settle();
        bench
    }
}

/// A started Glyph, driven as the event loop does.
pub(super) struct Bench {
    pub(super) app: App,
    pub(super) desktop: FakeDesktop,
    woken: mpsc::Receiver<()>,
    /// The ends of saves kept from the app; `None` when it takes them.
    held: Option<Vec<(Outcome, Option<Duration>)>>,
    shared: Arc<Shared>,
    pub(super) setup: Setup,
}

impl Bench {
    /// One with `a.txt` open, its frame shown.
    pub(super) fn with_file() -> Self {
        Setup::new().file("a.txt").opened("a.txt")
    }

    /// What the event loop does before it waits: deadlines, then the
    /// frames asked for.
    fn settle(&mut self) {
        self.app.about_to_wait(&mut self.desktop);
        let due: Vec<u64> = self
            .desktop
            .windows
            .iter()
            .filter_map(|seen| {
                let mut seen = seen.borrow_mut();
                (std::mem::take(&mut seen.redraw) && !seen.closed).then_some(seen.id)
            })
            .collect();
        for &id in &due {
            self.app
                .window_event(&mut self.desktop, ScreenId(id), Event::Redraw);
        }
        if !due.is_empty() {
            self.app.about_to_wait(&mut self.desktop);
        }
    }

    /// An event of the window numbered from 1 in the order they opened.
    pub(super) fn event_in(&mut self, window: u64, event: Event) {
        self.app
            .window_event(&mut self.desktop, ScreenId(window), event);
        self.settle();
    }

    /// An event of the window shown.
    pub(super) fn event(&mut self, event: Event) {
        let id = self
            .app
            .running
            .as_ref()
            .unwrap_or_else(|| panic!("no window"))
            .id();
        self.event_in(id.0, event);
    }

    pub(super) fn keys(&mut self, keys: &str) {
        let sequence = KeySequence::parse(keys).unwrap_or_else(|err| panic!("{keys}: {err}"));
        for key in sequence.keys() {
            self.event(Event::Key(Some(KeyPress::new(*key))));
        }
    }

    /// Text typed on the keyboard.
    pub(super) fn typed(&mut self, text: &str) {
        for char in text.chars() {
            let key = Key::new(KeyCode::Char(char), Modifiers::NONE);
            self.event(Event::Key(Some(KeyPress {
                text: Some(char.to_string()),
                ..KeyPress::new(key)
            })));
        }
    }

    /// Text typed through the input method.
    pub(super) fn text(&mut self, text: &str) {
        self.event(Event::Text(text.to_owned()));
    }

    /// A `:` line typed and run.
    pub(super) fn command(&mut self, line: &str) {
        self.keys(":");
        self.text(line);
        self.keys("ret");
    }

    /// Takes results and deadlines as they come until `done`.
    #[track_caller]
    pub(super) fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let limit = Instant::now() + LIMIT;
        while !done(self) {
            let now = Instant::now();
            assert!(
                now < limit,
                "{what}: message {:?}, text {:?}, {}",
                self.message(),
                self.doc_text(),
                self.picker_state()
            );
            let wake = self.desktop.wake.map_or(limit, |at| at.min(limit));
            if self
                .woken
                .recv_timeout(wake.saturating_duration_since(now))
                .is_ok()
            {
                self.take_results();
            }
            self.settle();
        }
    }

    fn take_results(&mut self) {
        let Some(held) = &mut self.held else {
            self.app.woken(&mut self.desktop);
            return;
        };
        let (saves, others) = self
            .app
            .workers
            .take_timed()
            .into_iter()
            .partition::<Vec<_>, _>(|(outcome, _)| {
                matches!(outcome, Outcome::File(FileOutcome::Saved(_)))
            });
        held.extend(saves);
        self.app.take_results(&mut self.desktop, others);
    }

    /// From now on saves write their files, but the app does not hear that
    /// they ended.
    pub(super) fn hold_saves(&mut self) {
        self.held.get_or_insert_default();
    }

    pub(super) fn holds_a_save(&self) -> bool {
        self.held.as_ref().is_some_and(|held| !held.is_empty())
    }

    /// Hands over the ends of saves held back and holds no more.
    pub(super) fn release_saves(&mut self) {
        let held = self.held.take().unwrap_or_default();
        self.app.take_results(&mut self.desktop, held);
        self.settle();
    }

    /// The text the picker previews. The `Debug` of a rope shows its chunks,
    /// which split words in a run with `ropey/small_chunks`.
    pub(super) fn preview_text(&self) -> Option<String> {
        match self.app.editor.picker_preview()?.body {
            PreviewBody::Text { text, .. } => Some(text.to_string()),
            _ => None,
        }
    }

    /// How the picker and its preview stand, for a wait that fails.
    fn picker_state(&self) -> String {
        let editor = &self.app.editor;
        let Some(picker) = editor.picker() else {
            return "no picker".to_owned();
        };
        let rows: Vec<_> = (0..picker.matched().min(5))
            .filter_map(|row| picker.row(row).map(|(item, _)| item))
            .collect();
        let preview = editor.picker_preview().map(|pane| {
            let body = match pane.body {
                PreviewBody::Text { syntax, .. } => {
                    let text = self.preview_text().unwrap_or_default();
                    format!("text {text:?}, parsed {}", syntax.is_some())
                }
                other => format!("{other:?}"),
            };
            (pane.title, body)
        });
        format!(
            "picker {} with query {:?}, {} of {} rows, stale {}, walking {}, \
             selected {:?}, first rows {rows:?}, preview {preview:?}",
            picker.kind().name(),
            picker.query(),
            picker.matched(),
            picker.total(),
            picker.is_stale(),
            picker.walking(),
            picker.selected()
        )
    }

    /// Takes the results there are.
    pub(super) fn take(&mut self) {
        self.take_results();
        self.settle();
    }

    #[track_caller]
    pub(super) fn until_message(&mut self, part: &str) {
        self.until(part, |bench| bench.message().contains(part));
    }

    pub(super) fn message(&self) -> &str {
        self.app.editor.message().unwrap_or_default()
    }

    pub(super) fn doc(&self) -> &Document {
        self.app.editor.focused_document()
    }

    pub(super) fn doc_text(&self) -> String {
        self.doc().text().to_string()
    }

    pub(super) fn prompts(&self, kind: impl Fn(&PromptKind) -> bool) -> bool {
        self.app
            .editor
            .prompt()
            .is_some_and(|prompt| kind(prompt.kind()))
    }

    /// Waits for a picker with the rows its query leaves.
    #[track_caller]
    pub(super) fn until_rows(&mut self, rows: usize) {
        self.until("the picker's rows", |bench| {
            bench.app.editor.picker().is_some_and(|picker| {
                picker.matched() == rows && !picker.is_stale() && !picker.walking()
            })
        });
    }

    /// The window numbered from 1 in the order they opened.
    pub(super) fn window(&self, window: usize) -> std::cell::RefMut<'_, Seen> {
        self.desktop.windows[window - 1].borrow_mut()
    }

    pub(super) fn open_windows(&self) -> usize {
        self.desktop
            .windows
            .iter()
            .filter(|seen| !seen.borrow().closed)
            .count()
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.setup.project.join(name)
    }

    pub(super) fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap_or_default()
    }

    /// What a program of `Setup::program` wrote beside it.
    pub(super) fn written(&self, name: &str) -> String {
        fs::read_to_string(self.setup.path("bin").join(name)).unwrap_or_default()
    }

    pub(super) fn point(&mut self, (x, y): (f32, f32)) {
        self.event(Event::PointerMoved(PhysicalPosition::new(
            x.into(),
            y.into(),
        )));
    }

    pub(super) fn press(&mut self, at: (f32, f32)) {
        self.point(at);
        self.event(Event::Button(MouseButton::Left, ElementState::Pressed));
    }

    pub(super) fn release(&mut self) {
        self.event(Event::Button(MouseButton::Left, ElementState::Released));
    }

    pub(super) fn click(&mut self, at: (f32, f32)) {
        self.press(at);
        self.release();
    }

    pub(super) fn hold(&mut self, modifiers: ModifiersState) {
        self.event(Event::Modifiers(modifiers));
    }

    /// The first place of the last frame, left to right in each line,
    /// where `wanted` lies.
    #[track_caller]
    pub(super) fn find(&self, wanted: impl Fn(glyph_ui::Hit) -> bool) -> (f32, f32) {
        let text = self.app.text.as_ref().unwrap_or_else(|| panic!("no fonts"));
        (0_u16..600)
            .step_by(2)
            .flat_map(|y| (0_u16..800).step_by(2).map(move |x| (x.into(), y.into())))
            .find(|&at| wanted(self.app.compositor.hit(&self.app.editor, text, at)))
            .unwrap_or_else(|| panic!("nothing like it in the window"))
    }

    /// What the process does once the event loop is gone.
    pub(super) fn finish(self) -> (Result<(), String>, Setup) {
        let Self {
            app, shared, setup, ..
        } = self;
        (finish(app, Ok(()), Some(shared)), setup)
    }
}

impl Setup {
    /// Starts and waits for the file named on the command line, or for
    /// the one restored.
    #[track_caller]
    pub(super) fn opened(self, name: &str) -> Bench {
        let path = self.project.join(name);
        let mut bench = self.start();
        bench.until("the file opens", |bench| {
            bench.doc().path() == Some(&path) && bench.window(1).frames > 0
        });
        bench
    }
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|err| panic!("{err}"))
}

pub(super) fn write(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).unwrap_or_else(|err| panic!("{err}"));
    }
    fs::write(path, text).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
}

/// `name` in `dir` as a shell script, which finds `dir` in `$here`.
pub(super) fn put_program(dir: &Path, name: &str, script: &str) {
    let path = dir.join(name);
    write(
        &path,
        &format!("#!/bin/sh\nhere='{}'\n{script}", dir.display()),
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|err| panic!("{err}"));
}
