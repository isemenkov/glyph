//! What the app needs of the desktop and its windows, and winit and wgpu
//! behind it. Only calls are here: what decides is in `App`.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use glyph_render::{
    Drawn, Gpu, Image, ImageId, Rect, RenderError, Renderer, Scene, TextSystem, Viewport,
    WindowSurface,
};
use log::{debug, warn};
use wgpu::PresentMode;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, AsyncRequestSerial, ControlFlow, EventLoop};
use winit::keyboard::ModifiersState;
use winit::platform::startup_notify::{WindowAttributesExtStartupNotify, WindowExtStartupNotify};
use winit::platform::wayland::WindowAttributesExtWayland;
use winit::window::{ActivationToken, CursorIcon, Window, WindowId};

use glyph_editor::KeyPress;

use super::host::Host;
use super::ui::{connect_clipboard, load_fonts};
use super::{App, Start, WORKER_THREADS, finish};
use crate::keys;
use crate::mouse::Shape;
use crate::workers::{WakeFn, Workers};

/// A window on the screen, by the number the desktop gave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScreenId(pub(super) u64);

/// An activation token asked for, by the number `App` gave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TokenId(pub(super) u64);

/// An open window; sizes are in physical pixels.
pub(super) trait Screen: fmt::Debug {
    fn id(&self) -> ScreenId;
    fn size(&self) -> (u32, u32);
    /// Physical pixels per logical one.
    fn scale(&self) -> f32;
    fn resize(&mut self, size: (u32, u32));
    /// Takes the new scale and the size the window has with it.
    fn rescale(&mut self, scale: f32);
    fn request_redraw(&self);
    fn set_title(&self, title: &str);
    fn set_shape(&self, shape: Shape);
    fn set_ime_allowed(&self, allowed: bool);
    /// Where the input method shows its window, in logical pixels.
    fn set_ime_area(&self, area: Rect);

    /// Asks for an activation token, which arrives at `App::token_done`.
    ///
    /// # Errors
    ///
    /// When the desktop gives none.
    fn ask_token(&self, token: TokenId) -> Result<(), String>;
    fn add_image(&mut self, image: &Image) -> ImageId;
    fn remove_image(&mut self, image: ImageId);

    /// Uploads `scene` for `present`.
    ///
    /// # Errors
    ///
    /// When its text cannot be drawn; the rest still is.
    fn prepare(&mut self, text: &mut TextSystem, scene: &Scene) -> Result<(), RenderError>;
    /// Glyphs in the prepared scene.
    fn glyphs(&self) -> usize;

    /// Shows what was prepared of `scene`.
    ///
    /// # Errors
    ///
    /// When the window can no longer be drawn to.
    fn present(&mut self, scene: &Scene) -> Result<Drawn, String>;
}

/// What opens windows and runs the app.
pub(super) trait Desktop {
    /// Opens a window, which takes the focus with `token`.
    ///
    /// # Errors
    ///
    /// When the window or its GPU surface cannot be made.
    fn open(&mut self, title: &str, token: Option<String>) -> Result<Box<dyn Screen>, String>;
    fn exit(&mut self);
    /// Wakes the app at `deadline`, without one only for an event.
    fn wake_at(&mut self, deadline: Option<Instant>);
}

/// What happens to a window.
#[derive(Debug)]
pub(super) enum Event {
    Close,
    Redraw,
    Resized((u32, u32)),
    Scaled(f32),
    Modifiers(ModifiersState),
    PointerMoved(PhysicalPosition<f64>),
    PointerLeft,
    Button(MouseButton, ElementState),
    Wheel(MouseScrollDelta),
    /// A key pressed; `None` for one without a name in key bindings.
    Key(Option<KeyPress>),
    /// Text from the input method.
    Text(String),
    Token(TokenId, String),
    Occluded(bool),
    Focused(bool),
    /// Anything else, after which a waiting quit still goes on.
    Other,
}

/// Wakes the event loop to take worker results.
#[derive(Debug, Clone, Copy)]
struct Wake;

/// Runs the app until its last window closes.
///
/// # Errors
///
/// The message of what made it impossible to start or go on.
pub(crate) fn run(start: Start, forced: Option<PresentMode>, host: Host) -> Result<(), String> {
    let event_loop = EventLoop::<Wake>::with_user_event()
        .build()
        .map_err(|e| format!("cannot connect to the Wayland display: {e}"))?;
    let proxy = event_loop.create_proxy();
    let wake: WakeFn = Arc::new(move || {
        // Closed only once the event loop has exited, when no result is wanted.
        proxy.send_event(Wake).ok();
    });
    let workers = Workers::new(WORKER_THREADS, wake)?;
    let clipboard = connect_clipboard(&workers);
    load_fonts(&workers, &start.config_files.settings.config)?;
    let shared = start.state.recovery.clone();
    let mut handler = Handler {
        app: App::new(start, workers, clipboard, host),
        windows: Windows::new(forced),
    };
    let ran = event_loop
        .run_app(&mut handler)
        .map_err(|e| format!("the event loop failed: {e}"));
    let Handler { app, windows } = handler;
    drop(windows);
    finish(app, ran, shared)
}

/// The activation tokens asked for that have not arrived.
type Tokens = Rc<RefCell<Vec<(AsyncRequestSerial, TokenId)>>>;

/// What the windows share.
#[derive(Debug)]
pub(super) struct Windows {
    forced: Option<PresentMode>,
    /// The device every window draws with, from the first window opened.
    gpu: Option<Rc<Gpu>>,
    tokens: Tokens,
}

/// Hands winit's events to the app.
#[derive(Debug)]
pub(super) struct Handler {
    pub(super) app: App,
    pub(super) windows: Windows,
}

impl ApplicationHandler<Wake> for Handler {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.app.resumed(&mut self.windows.on(event_loop));
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, Wake: Wake) {
        self.app.woken(&mut self.windows.on(event_loop));
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let id = ScreenId(window_id.into());
        let event = self.event(id, event);
        self.app
            .window_event(&mut self.windows.on(event_loop), id, event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.app.about_to_wait(&mut self.windows.on(event_loop));
    }
}

impl Handler {
    pub(super) fn event(&self, id: ScreenId, event: WindowEvent) -> Event {
        match event {
            WindowEvent::CloseRequested => Event::Close,
            WindowEvent::RedrawRequested => Event::Redraw,
            WindowEvent::Resized(size) => Event::Resized((size.width, size.height)),
            #[allow(clippy::cast_possible_truncation)]
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                Event::Scaled(scale_factor as f32)
            }
            WindowEvent::ModifiersChanged(modifiers) => Event::Modifiers(modifiers.state()),
            WindowEvent::CursorMoved { position, .. } => Event::PointerMoved(position),
            WindowEvent::CursorLeft { .. } => Event::PointerLeft,
            WindowEvent::MouseInput { state, button, .. } => Event::Button(button, state),
            WindowEvent::MouseWheel { delta, .. } => Event::Wheel(delta),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                Event::Key(keys::press(
                    &event.logical_key,
                    event.physical_key,
                    event.text.as_deref(),
                    self.app.modifiers_in(id),
                ))
            }
            WindowEvent::Ime(Ime::Commit(text)) => Event::Text(text),
            WindowEvent::ActivationTokenDone { serial, token } => {
                match self.windows.arrived(serial) {
                    Some(id) => Event::Token(id, token.into_raw()),
                    None => Event::Other,
                }
            }
            WindowEvent::Occluded(occluded) => Event::Occluded(occluded),
            WindowEvent::Focused(focused) => Event::Focused(focused),
            _ => Event::Other,
        }
    }
}

impl Windows {
    pub(super) fn new(forced: Option<PresentMode>) -> Self {
        Self {
            forced,
            gpu: None,
            tokens: Tokens::default(),
        }
    }

    fn on<'a>(&'a mut self, event_loop: &'a ActiveEventLoop) -> WinitDesktop<'a> {
        WinitDesktop {
            windows: self,
            event_loop,
        }
    }

    fn arrived(&self, serial: AsyncRequestSerial) -> Option<TokenId> {
        let mut tokens = self.tokens.borrow_mut();
        let at = tokens.iter().position(|(asked, _)| *asked == serial)?;
        Some(tokens.remove(at).1)
    }
}

struct WinitDesktop<'a> {
    windows: &'a mut Windows,
    event_loop: &'a ActiveEventLoop,
}

impl Desktop for WinitDesktop<'_> {
    fn open(&mut self, title: &str, token: Option<String>) -> Result<Box<dyn Screen>, String> {
        let mut attributes = Window::default_attributes()
            .with_title(title)
            .with_name("glyph", "glyph");
        if let Some(token) = token {
            attributes = attributes.with_activation_token(ActivationToken::from_raw(token));
        }
        let window = self
            .event_loop
            .create_window(attributes)
            .map_err(|e| format!("cannot open a window: {e}"))?;
        let window = Arc::new(window);
        let size = window.inner_size();
        let size = (size.width, size.height);
        let forced = self.windows.forced;
        let (gpu, surface) = if let Some(gpu) = &self.windows.gpu {
            let surface = WindowSurface::attach(gpu, Arc::clone(&window), size, forced)
                .map_err(|e| e.to_string())?;
            (Rc::clone(gpu), surface)
        } else {
            let (gpu, surface) = WindowSurface::open(
                Box::new(self.event_loop.owned_display_handle()),
                Arc::clone(&window),
                size,
                forced,
            )
            .map_err(|e| e.to_string())?;
            (Rc::clone(self.windows.gpu.insert(Rc::new(gpu))), surface)
        };
        let renderer = Renderer::new(&gpu, surface.format());
        #[allow(clippy::cast_possible_truncation)]
        let scale = window.scale_factor() as f32;
        debug!("scale factor {scale}");
        Ok(Box::new(WinitScreen {
            surface,
            window,
            renderer,
            scale,
            gpu,
            tokens: Rc::clone(&self.windows.tokens),
        }))
    }

    fn exit(&mut self) {
        self.event_loop.exit();
    }

    fn wake_at(&mut self, deadline: Option<Instant>) {
        self.event_loop.set_control_flow(match deadline {
            Some(deadline) => ControlFlow::WaitUntil(deadline),
            None => ControlFlow::Wait,
        });
    }
}

#[derive(Debug)]
struct WinitScreen {
    surface: WindowSurface<Arc<Window>>,
    window: Arc<Window>,
    renderer: Renderer,
    scale: f32,
    gpu: Rc<Gpu>,
    tokens: Tokens,
}

impl Screen for WinitScreen {
    fn id(&self) -> ScreenId {
        ScreenId(self.window.id().into())
    }

    fn size(&self) -> (u32, u32) {
        self.surface.size()
    }

    fn scale(&self) -> f32 {
        self.scale
    }

    fn resize(&mut self, size: (u32, u32)) {
        self.surface.resize(&self.gpu, size);
    }

    fn rescale(&mut self, scale: f32) {
        self.scale = scale;
        let size = self.window.inner_size();
        self.surface.resize(&self.gpu, (size.width, size.height));
    }

    fn request_redraw(&self) {
        self.window.request_redraw();
    }

    fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    fn set_shape(&self, shape: Shape) {
        self.window.set_cursor(match shape {
            Shape::Arrow => CursorIcon::Default,
            Shape::Text => CursorIcon::Text,
            Shape::ColumnResize => CursorIcon::ColResize,
            Shape::RowResize => CursorIcon::RowResize,
        });
    }

    fn set_ime_allowed(&self, allowed: bool) {
        self.window.set_ime_allowed(allowed);
    }

    fn set_ime_area(&self, area: Rect) {
        self.window.set_ime_cursor_area(
            LogicalPosition::new(area.x, area.y),
            LogicalSize::new(area.width, area.height),
        );
    }

    fn ask_token(&self, token: TokenId) -> Result<(), String> {
        let serial = self
            .window
            .request_activation_token()
            .map_err(|e| e.to_string())?;
        self.tokens.borrow_mut().push((serial, token));
        Ok(())
    }

    fn add_image(&mut self, image: &Image) -> ImageId {
        self.renderer.add_image(&self.gpu, image)
    }

    fn remove_image(&mut self, image: ImageId) {
        self.renderer.remove_image(image);
    }

    fn prepare(&mut self, text: &mut TextSystem, scene: &Scene) -> Result<(), RenderError> {
        let viewport = Viewport {
            size: self.surface.size(),
            scale: self.scale,
        };
        self.renderer.prepare(&self.gpu, text, scene, viewport)
    }

    fn glyphs(&self) -> usize {
        self.renderer.glyphs()
    }

    fn present(&mut self, scene: &Scene) -> Result<Drawn, String> {
        let mut rendered = Ok(());
        let drawn = self.surface.draw(
            &self.gpu,
            scene.background,
            |pass| rendered = self.renderer.render(pass),
            || self.window.pre_present_notify(),
        );
        if let Err(error) = rendered {
            warn!("{error}");
        }
        drawn.map_err(|error| error.to_string())
    }
}
