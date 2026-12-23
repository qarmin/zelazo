use std::{
    collections::VecDeque,
    sync::{Arc, mpsc},
};

use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    window::WindowId,
};
use zelazo_app::{App, Clock, Runtime, ThreadPool, Waker};
use zelazo_gpu::GpuError;
use zelazo_ir::Cursor;
use zelazo_layout::Rect;
use zelazo_protocol::Server;
use zelazo_test::{Harness, Raster, RenderPath};

use crate::{
    control,
    gfx::{Gfx, Opening},
    options::{Renderer, ShellError, WindowMode, WindowOptions},
    painter::Report,
    platform::platform_for,
    session::Session,
    wall::WallClock,
};

mod capture;
mod cursor;
mod events;
mod extra;
mod idle_trim;
mod input;
mod made;
mod memory_check;
mod next_frame;
mod pacing;
mod paint;
mod resize;
mod safe_area;
#[cfg(target_os = "android")]
mod soft_text;
mod visibility;
#[cfg(target_family = "wasm")]
mod web;
#[cfg(target_family = "wasm")]
mod web_control;
#[cfg(target_family = "wasm")]
mod web_input;
#[cfg(all(target_family = "wasm", feature = "wgpu"))]
mod web_painter;
#[cfg(target_family = "wasm")]
pub use web::run_app_web;
mod windowing;
use web_time::Instant;
use windowing::windowing;

type Answer = mpsc::Sender<Option<String>>;

pub(crate) enum ShellEvent {
    TasksFinished,
    Request(String, Answer),
    /// The render thread of a window is done with the frame it was given.
    Frame(zelazo_ir::WindowId, Result<Report, GpuError>),
    /// The desktop's dark mode or reduced motion setting, as the portal tells it.
    Preference(crate::preferences::Preference),
    /// The theme file of `WindowOptions::theme_file` changed and was loaded again.
    ThemeFile(Box<crate::theme_watch::Reloaded>),
    /// `dx serve --hotpatch` swapped changed functions into the process.
    #[cfg(feature = "hotpatch")]
    Patched,
    #[cfg(feature = "accessibility")]
    Access(accesskit_winit::Event),
    /// The soft keyboard did something to the text of the focused field.
    #[cfg(target_os = "android")]
    SoftText(jni_high::android::text_input::Event),
    /// The page's input element heard an input method or a soft keyboard.
    #[cfg(target_family = "wasm")]
    WebText(web_input::WebText),
    /// The page's task made the painter of a window, or found it cannot.
    #[cfg(all(target_family = "wasm", feature = "wgpu"))]
    PainterMade(zelazo_ir::WindowId),
}

#[cfg(feature = "accessibility")]
impl From<accesskit_winit::Event> for ShellEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::Access(event)
    }
}

struct Handler<A: App> {
    session: Session<A>,
    options: WindowOptions,
    gfx: Option<Gfx>,
    /// Android took the window's surface, `gfx` keeps the painter for the next `resumed`.
    surface_released: bool,
    #[cfg(feature = "accessibility")]
    access: Option<crate::access::Accessibility>,
    clock: WallClock,
    /// The window content is not what the frame says (new window, new size, the system asked for a redraw), so the
    /// next frame is presented even when nothing in it changed.
    stale: bool,
    /// A frame was asked for and not drawn yet: the application's timers and this window's holds wait for it (see
    /// `Runtime::hold_timers`).
    redraw_pending: bool,
    cursor: Cursor,
    /// A browser reports a resize from inside a borrow of the canvas, where changing the cursor panics: it waits for the next event.
    cursor_deferred: bool,
    #[cfg(target_family = "wasm")]
    web_input: Option<web_input::WebInput>,
    #[cfg(target_os = "android")]
    soft_text: soft_text::SoftText,
    #[cfg_attr(
        not(target_os = "android"),
        expect(dead_code, reason = "only Android covers part of the window")
    )]
    safe_area: zelazo_ir::Edges<f32>,
    #[cfg_attr(
        not(target_os = "android"),
        expect(dead_code, reason = "only Android has system bars to tell")
    )]
    system_bars_light: Option<bool>,
    failure: Option<ShellError>,
    proxy: EventLoopProxy<ShellEvent>,
    /// Control requests that arrived while a frame was with the render thread. They are answered after its
    /// report, so the counters a controller reads never miss a frame that is about to appear.
    waiting: VecDeque<(String, Answer)>,
    /// `window` requests answered after the main window's next frame.
    parked: Vec<next_frame::Parked>,
    /// The pixel buffer of the last CPU frame, to be filled again.
    spare: Option<Vec<u8>>,
    last_shown: Option<Instant>,
    /// What the view is told of the main window's frame (`ViewCx::window_frame`).
    frame: zelazo_app::WindowFrame,
    /// The size a window that is not resizable asked for, and the last size it was warned about.
    asked: Option<(u32, u32)>,
    warned: Option<(u32, u32)>,
    /// The startup report until the render thread has made the painter it ends with.
    report: Option<Vec<String>>,
    /// The caret area the input method was told last; `None` while it is switched off.
    ime: Option<Rect>,
    pacing: pacing::Pacing,
    visibility: visibility::Visibility,
    memory_check: Option<memory_check::MemoryCheck>,
    idle_trim: idle_trim::IdleTrim,
    /// The window the fields above belong to, and the other open windows.
    place_id: zelazo_ir::WindowId,
    places: Vec<extra::Place>,
}

impl<A: App> Handler<A> {
    fn now_ms(&self) -> u64 {
        self.clock.now_ms()
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: ShellError) {
        // A browser page has no one to return the error to.
        if cfg!(target_family = "wasm") {
            log::error!("{error}");
        }
        self.failure.get_or_insert(error);
        event_loop.exit();
    }

    fn request_frame_if_needed(&mut self) {
        if !self.cursor_deferred {
            self.apply_cursor();
        }
        // While a frame is in flight its report asks for the next one; one held back by the frame rate ceiling
        // is asked for when its time comes (`about_to_wait`).
        let Some(gfx) = &self.gfx else {
            return;
        };
        let paced = self.pacing.waiting(Instant::now());
        let wanted = (self.session.needs_frame() || self.stale) && !gfx.link.busy() && !paced;
        if wanted && self.may_draw() {
            let Some(gfx) = &self.gfx else {
                return;
            };
            gfx.window.request_redraw();
            if !self.redraw_pending {
                self.redraw_pending = true;
                self.session.hold_timers(true);
            }
        }
    }

    /// The owed frame is shown (or will not be): timers may run again.
    fn release_timers(&mut self) {
        if self.redraw_pending {
            self.redraw_pending = false;
            self.session.hold_timers(false);
        }
    }

    /// The adapter of a window for assistive technologies, unless they are switched off; made before the window shows.
    #[cfg(feature = "accessibility")]
    fn accessibility(
        &self,
        event_loop: &ActiveEventLoop,
        gfx: &Gfx,
        title: &str,
    ) -> Option<crate::access::Accessibility> {
        let off = self.options.no_accessibility || std::env::var("ZELAZO_ACCESSIBILITY").as_deref() == Ok("0");
        (!off).then(|| crate::access::Accessibility::new(event_loop, &gfx.window, self.proxy.clone(), title))
    }

    /// Paints the active window the way `gfx` shows it, at its scale.
    fn take_on(&mut self, gfx: &Gfx) {
        self.session.set_raster(if gfx.on_gpu {
            Raster::OnDemand
        } else {
            Raster::Incremental
        });
        if !gfx.on_gpu {
            let scaling = self.options.cpu_video_scaling();
            let simd = self.options.cpu_simd();
            let harness = self.session.harness_mut();
            harness.set_video_scaling(scaling);
            harness.set_simd(simd);
        }
        self.session.set_scale(self.options.scale_of(gfx.window.scale_factor()));
        self.pacing.follow_display(events::refresh_rate(&gfx.window));
        // On Linux winit knows only the theme it was told to draw its own frame in; the portal says the setting there.
        #[cfg(not(target_os = "linux"))]
        if let Some(theme) = gfx.window.theme() {
            let scheme = crate::preferences::scheme_of(theme);
            self.session.harness_mut().set_system_scheme(Some(scheme));
        }
    }

    fn answer(&mut self, line: &str, answer: &Answer) {
        let overlay = self.session.debug_overlay();
        // A request may move the application's clock (`hold`, `wait`, `clock`, a flick): the timers it passes come due
        // even while a window owes a frame, and the window's clock goes on from there instead of back.
        let held = self.session.release_timer_holds();
        let of_window = capture::asked(line);
        if of_window {
            let overlay = self.session.overlay_list(Some(&[])).unwrap_or_default();
            let drawn = self.capture(overlay);
            self.session.set_window_frame(Some(drawn));
        }
        let reply = self.session.request(line);
        if of_window {
            self.session.set_window_frame(None);
        }
        self.resize_as_asked();
        self.minimize_as_asked();
        self.fullscreen_as_asked();
        self.session.hold_timers_again(&held);
        self.clock.set_frozen(self.session.clock_frozen());
        self.clock.catch_up(self.session.harness().clock().now_ms());
        self.stale |= overlay != self.session.debug_overlay();
        // After `stale`, so a request that only changes the overlay waits for the frame that shows it. The controller
        // may have hung up while its request waited; then nobody reads the answer.
        if !next_frame::asked(line).is_some_and(|id| self.park(answer, id)) {
            drop(answer.send(reply));
        }
    }
}

impl<A: App> ApplicationHandler<ShellEvent> for Handler<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if crate::preferences::forced_text_scale().is_none()
            && let Some(scale) = crate::preferences::android_text_scale()
            && scale != self.session.harness().runtime().text_scale()
        {
            self.session.harness_mut().set_text_scale(scale);
            self.stale = true;
        }
        if let Some(gfx) = &mut self.gfx {
            if std::mem::take(&mut self.surface_released) {
                match gfx.link.resume(&gfx.window) {
                    Ok(()) => {
                        self.stale = true;
                        self.request_frame_if_needed();
                    }
                    Err(error) => self.fail(event_loop, error),
                }
            }
            return;
        }
        let asked = self.session.harness().window();
        self.frame.own_decorations = crate::decorations::own(event_loop, &self.options);
        let opening = Opening {
            title: &self.options.title,
            size: asked,
            mode: self.options.mode,
            own_decorations: self.frame.own_decorations,
            unscaled: self.options.unscaled,
            renderer: self.options.renderer,
            text: self.session.harness().text_engine(),
            threaded: cfg!(not(target_family = "wasm"))
                && !(self.options.single_thread || std::env::var("ZELAZO_RENDER_THREAD").as_deref() == Ok("0")),
            proxy: crate::render::Reporter {
                proxy: self.proxy.clone(),
                window: zelazo_ir::WindowId::MAIN,
            },
            identity: crate::identity::Identity {
                icon: self.options.icon.as_ref(),
                app_id: self.options.app_id.as_deref(),
                min_size: self.options.min_size,
                position: self.options.position,
                monitor: self
                    .options
                    .monitor
                    .and_then(|index| event_loop.available_monitors().nth(index))
                    .as_ref()
                    .map(crate::identity::MonitorPlace::of),
                unscaled: self.options.unscaled,
            },
        };
        let mut report = crate::startup::system(&self.options.title);
        report.extend(crate::startup::environment());
        match Gfx::new(event_loop, opening) {
            Ok(gfx) => {
                self.asked = matches!(self.options.mode, WindowMode::Fixed | WindowMode::Borderless).then_some(asked);
                if self.options.maximized {
                    gfx.window.set_maximized(true);
                }
                self.frame.maximized = self.options.maximized;
                let frame = self.frame;
                self.session.harness_mut().set_window_frame(frame);
                let ready = gfx.ready;
                self.session.counters.renderer = if gfx.on_gpu { RenderPath::Gpu } else { RenderPath::Cpu };
                self.take_on(&gfx);
                if gfx.size.0 > 0 && gfx.size.1 > 0 {
                    self.session.resized(gfx.size.0, gfx.size.1);
                }
                self.session.counters.render_thread = gfx.link.threaded();
                #[cfg(feature = "accessibility")]
                {
                    self.access = self.accessibility(event_loop, &gfx, &self.options.title);
                }
                gfx.window.set_visible(true);
                #[cfg(target_family = "wasm")]
                {
                    let canvas = winit::platform::web::WindowExtWebSys::canvas(&*gfx.window);
                    self.web_input = canvas.and_then(|canvas| {
                        web_input::WebInput::new(&canvas, &self.proxy)
                            .inspect_err(|error| log::warn!("{error}"))
                            .ok()
                    });
                }
                self.gfx = Some(gfx);
                self.report = Some(report);
                self.stale = true;
                if ready {
                    self.report_graphics(event_loop, None);
                } else {
                    self.first_frame_while_made(event_loop);
                }
                self.request_frame_if_needed();
            }
            Err(error) => {
                crate::startup::print(&self.options, &report, true);
                self.fail(event_loop, error);
            }
        }
    }

    /// Android destroys the window's surface when the screen goes off or the app leaves the screen; what draws into it
    /// must be gone before that, and `resumed` makes it again.
    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        if cfg!(target_os = "android") {
            self.release_timers();
            self.stale = true;
            // The window's surface must be gone before the system takes the window; a painter that can keep its
            // device across that does, and the first frame after the return is not behind a new GPU context.
            let kept = self.gfx.as_mut().is_some_and(|gfx| gfx.link.suspend().unwrap_or(false));
            if kept {
                self.surface_released = true;
            } else {
                self.gfx = None;
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, winit: WindowId, event: WindowEvent) {
        match self.window_of(winit) {
            Some(zelazo_ir::WindowId::MAIN) | None => {
                self.this_window_event(event_loop, event);
                self.sync_windows(event_loop);
            }
            Some(id) => self.other_window_event(event_loop, id, event),
        }
    }

    /// The only reason to wake without an event is the caret's next blink.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // A quit changes nothing on screen, so no frame would come to see it after the event that asked.
        if self.session.harness_mut().take_quit() {
            self.session.harness_mut().runtime_mut().close();
            event_loop.exit();
            return;
        }
        self.apply_window_asks();
        self.sync_windows(event_loop);
        self.wait_for_what_comes(event_loop);
        self.request_frames_of_other_windows();
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: ShellEvent) {
        let window = match &event {
            ShellEvent::Frame(id, _) => Some(*id),
            #[cfg(all(target_family = "wasm", feature = "wgpu"))]
            ShellEvent::PainterMade(id) => Some(*id),
            #[cfg(feature = "accessibility")]
            ShellEvent::Access(access) => self.window_of(access.window_id),
            #[cfg(target_family = "wasm")]
            ShellEvent::WebText(_) => None,
            #[cfg(target_os = "android")]
            ShellEvent::SoftText(_) => None,
            ShellEvent::TasksFinished
            | ShellEvent::Request(..)
            | ShellEvent::Preference(_)
            | ShellEvent::ThemeFile(_) => None,
            #[cfg(feature = "hotpatch")]
            ShellEvent::Patched => None,
        };
        match window {
            Some(id) if id != self.place_id => {
                self.in_window(id, |handler| handler.shell_event(event_loop, event));
            }
            _ => self.shell_event(event_loop, event),
        }
        self.answer_waiting();
        // A close asked while a frame was painting is answered only now, and nothing may come after it.
        if self.session.close_requested {
            self.session.harness_mut().runtime_mut().close();
            event_loop.exit();
            return;
        }
        self.sync_windows(event_loop);
    }
}

/// The window system connection. It exists before the application so that background tasks can be given a way to
/// wake the window when they finish.
pub struct Shell {
    event_loop: EventLoop<ShellEvent>,
    warmed: bool,
}

impl Shell {
    pub fn new() -> Result<Self, ShellError> {
        Self::from_builder(&mut EventLoop::<ShellEvent>::with_user_event())
    }

    /// The loop of an Android activity: `android_main` gets the `AndroidApp` from the system.
    #[cfg(target_os = "android")]
    pub fn for_android(app: winit::platform::android::activity::AndroidApp) -> Result<Self, ShellError> {
        use winit::platform::android::EventLoopBuilderExtAndroid;
        if let Err(error) = jni_high::AndroidContext::init(app.clone()) {
            log::warn!("the Java side of Android is not available: {error}");
        }
        Self::from_builder(EventLoop::<ShellEvent>::with_user_event().with_android_app(app))
    }

    fn from_builder(builder: &mut winit::event_loop::EventLoopBuilder<ShellEvent>) -> Result<Self, ShellError> {
        let event_loop = builder
            .build()
            .map_err(|error| ShellError::EventLoop(error.to_string()))?;
        Ok(Self {
            event_loop,
            warmed: false,
        })
    }

    /// Starts OpenGL's EGL on another thread when `renderer` draws with glow first, so loading the driver overlaps
    /// with whatever runs before the window opens (building the application and its first view). `run` does it too;
    /// calling this right after `new` gains the most.
    pub fn warm_up(&mut self, renderer: Renderer) {
        if std::mem::replace(&mut self.warmed, true) {
            return;
        }
        #[cfg(feature = "glow")]
        {
            let glow_first = match renderer.resolved() {
                Renderer::Glow | Renderer::CpuGl => true,
                Renderer::Auto => !cfg!(feature = "wgpu"),
                Renderer::Gpu | Renderer::Cpu => false,
            };
            if glow_first {
                zelazo_gpu::gl::warm_up(self.event_loop.owned_display_handle());
            }
        }
        #[cfg(not(feature = "glow"))]
        let _ = renderer;
    }

    /// Give this to the executor of the application's runtime: it makes the window apply finished task results.
    pub fn waker(&self) -> Waker {
        let proxy = self.event_loop.create_proxy();
        Arc::new(move || {
            // The loop is gone only when the window closed, and then no one waits for the result.
            drop(proxy.send_event(ShellEvent::TasksFinished));
        })
    }

    /// Shows the application and returns when the window is closed, with the server and its application state.
    pub fn run<A: App>(mut self, server: Server<A>, options: WindowOptions) -> Result<Server<A>, ShellError> {
        let mut handler = self.handler(server, options)?;
        self.event_loop
            .run_app(&mut handler)
            .map_err(|error| ShellError::EventLoop(error.to_string()))?;
        match handler.failure {
            Some(error) => Err(error),
            None => Ok(handler.session.into_server()),
        }
    }

    fn handler<A: App>(&mut self, server: Server<A>, options: WindowOptions) -> Result<Handler<A>, ShellError> {
        self.warm_up(options.renderer);
        let control = options.control()?;
        if let Some(control) = control.clone() {
            control::serve(control, ask_through(self.event_loop.create_proxy()))?;
        }
        let mut session = Session::new(server);
        let proxy = self.event_loop.create_proxy();
        crate::preferences::watch(move |preference| drop(proxy.send_event(ShellEvent::Preference(preference))));
        if let Some(reduced) = crate::preferences::forced_reduced_motion() {
            session.harness_mut().set_reduced_motion(reduced);
        }
        if let Some(scale) = crate::preferences::forced_text_scale() {
            session.harness_mut().set_text_scale(scale);
        }
        #[cfg(feature = "hotpatch")]
        {
            dioxus_devtools::connect_subsecond();
            let proxy = self.event_loop.create_proxy();
            subsecond::register_handler(Arc::new(move || drop(proxy.send_event(ShellEvent::Patched))));
        }
        if let Some(path) = options.theme_file.clone() {
            let proxy = self.event_loop.create_proxy();
            crate::theme_watch::watch(path, move |reloaded| {
                proxy.send_event(ShellEvent::ThemeFile(Box::new(reloaded))).is_ok()
            });
        }
        #[cfg(feature = "glow")]
        zelazo_gpu::gl::set_program_cache(options.gl_program_cache.directory());
        let mut font_sources = options.fonts.clone();
        font_sources.extend(crate::fonts::sources_from_env(
            std::env::var_os(crate::fonts::FONTS_ENV).as_deref(),
        ));
        crate::fonts::load(session.harness_mut(), &font_sources);
        #[cfg(feature = "system-fonts")]
        {
            let system_fonts = std::env::var("ZELAZO_SYSTEM_FONTS");
            let bundled_only = options.bundled_fonts_only || system_fonts.as_deref() == Ok("0");
            let at_start = options.system_fonts_at_start || system_fonts.as_deref() == Ok("1");
            if !bundled_only && at_start {
                let text = session.harness().text_engine().with_system_fonts();
                session.harness_mut().set_text_engine(text);
                session.counters.system_fonts = true;
            } else if !bundled_only {
                session.harness_mut().system_fonts_when_missing();
            }
        }
        if let Some(videos) = session.harness().video_hub() {
            let proxy = self.event_loop.create_proxy();
            videos.set_waker(move || drop(proxy.send_event(ShellEvent::TasksFinished)));
        }
        session.harness().runtime().inbox().set_waker(self.waker());
        session
            .harness_mut()
            .runtime_mut()
            .set_platform(platform_for(&options, control.as_ref()));
        let blink = options.caret_blink().half_period_ms();
        if let Some(half_period_ms) = blink {
            session.set_caret_blink_ms(half_period_ms);
        }
        session.set_caret_blink(blink.is_some());
        session.set_trace_input(options.trace_input || std::env::var_os("ZELAZO_TRACE_INPUT").is_some());
        session.set_debug_overlay(options.debug_overlay || std::env::var_os("ZELAZO_DEBUG_OVERLAY").is_some());
        if options.still || std::env::var("ZELAZO_STILL").as_deref() == Ok("1") {
            session.harness_mut().set_still(true);
        }
        session.set_clock_frozen(options.frozen_clock || std::env::var("ZELAZO_CLOCK").as_deref() == Ok("frozen"));
        let mut clock = WallClock::start();
        clock.set_frozen(session.clock_frozen());
        let memory_check = memory_check::MemoryCheck::wanted(&options);
        session.harness_mut().check_memory(memory_check.is_some());
        let pacing = pacing::Pacing::new(options.max_frame_rate());
        let mut handler = Handler {
            session,
            options,
            proxy: self.event_loop.create_proxy(),
            waiting: VecDeque::new(),
            parked: Vec::new(),
            spare: None,
            last_shown: None,
            frame: zelazo_app::WindowFrame::default(),
            asked: None,
            warned: None,
            report: None,
            ime: None,
            pacing,
            visibility: visibility::Visibility::default(),
            memory_check,
            idle_trim: idle_trim::IdleTrim::default(),
            gfx: None,
            surface_released: false,
            #[cfg(feature = "accessibility")]
            access: None,
            clock,
            stale: true,
            redraw_pending: false,
            cursor: Cursor::Arrow,
            cursor_deferred: false,
            #[cfg(target_family = "wasm")]
            web_input: None,
            #[cfg(target_os = "android")]
            soft_text: soft_text::SoftText::default(),
            safe_area: zelazo_ir::Edges::all(0.0),
            system_bars_light: None,
            failure: None,
            place_id: zelazo_ir::WindowId::MAIN,
            places: Vec::new(),
        };
        handler.session.harness_mut().runtime_mut().resume_views();
        Ok(handler)
    }
}

fn ask_through(proxy: EventLoopProxy<ShellEvent>) -> control::Ask {
    let proxy = std::sync::Mutex::new(proxy);
    Arc::new(move |line| {
        let (sender, receiver) = mpsc::channel();
        let proxy = proxy.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        proxy.send_event(ShellEvent::Request(line, sender)).ok()?;
        Some(receiver)
    })
}

/// The whole of a windowed application: tasks on a thread pool, frames drawn on the GPU, input from the window.
/// `prepare` gets the harness before the window opens, for the size, the theme and anything a server needs.
pub fn run_app<A>(
    app: A,
    options: WindowOptions,
    prepare: impl FnOnce(Harness<A>) -> Server<A>,
) -> Result<Server<A>, ShellError>
where
    A: App,
    A::Msg: Send + 'static,
{
    run_app_in(Shell::new()?, app, options, prepare)
}

/// `run_app` on a shell made by the caller (`Shell::for_android`).
pub fn run_app_in<A>(
    mut shell: Shell,
    app: A,
    options: WindowOptions,
    prepare: impl FnOnce(Harness<A>) -> Server<A>,
) -> Result<Server<A>, ShellError>
where
    A: App,
    A::Msg: Send + 'static,
{
    shell.warm_up(options.renderer);
    let executor = ThreadPool::with_default_threads(Some(&shell.waker()));
    let mut runtime = Runtime::new(app, Box::new(executor), Clock::default());
    runtime.keep_log(zelazo_app::message_log_wanted(options.control.is_some()));
    // Built once more when the window runs, not after each step of setting it up (see `Runtime::defer_views`).
    runtime.defer_views();
    shell.run(prepare(Harness::with_runtime(runtime)), options)
}
