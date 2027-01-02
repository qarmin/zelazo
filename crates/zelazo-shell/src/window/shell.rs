use std::{
    collections::VecDeque,
    sync::{Arc, mpsc},
};

use winit::event_loop::{EventLoop, EventLoopProxy};
use zelazo_app::{App, Clock, Runtime, ThreadPool, Waker};
use zelazo_ir::Cursor;
use zelazo_protocol::Server;
use zelazo_test::Harness;

#[cfg(target_os = "android")]
use super::soft_text;
use super::{Handler, ShellEvent, findings, idle_trim, pacing, placement, visibility};
use crate::{
    control,
    options::{CaretBlink, Renderer, ShellError, WindowOptions},
    platform::platform_for,
    session::Session,
    wall::WallClock,
};

/// The window system connection. It exists before the application so that background tasks can be given a way to
/// wake the window when they finish.
pub struct Shell {
    pub(super) event_loop: EventLoop<ShellEvent>,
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

    pub(super) fn handler<A: App>(
        &mut self,
        server: Server<A>,
        options: WindowOptions,
    ) -> Result<Handler<A>, ShellError> {
        self.warm_up(options.renderer);
        let control = options.control()?;
        let monitor = zelazo_app::WorkMonitor::default();
        if let Some(control) = control.clone() {
            control::serve(control, ask_through(self.event_loop.create_proxy()), monitor.clone())?;
        }
        let mut session = Session::new(server);
        let proxy = self.event_loop.create_proxy();
        crate::preferences::watch(move |preference| drop(proxy.send_event(ShellEvent::Preference(preference))));
        #[cfg(windows)]
        crate::preferences::read_now(|preference| session.prefer(preference));
        if let Some(on) = crate::preferences::forced_high_contrast() {
            session.harness_mut().set_high_contrast(on);
        }
        if let Some(reduced) = crate::preferences::forced_reduced_motion() {
            session.harness_mut().set_reduced_motion(reduced);
        }
        if let Some(scale) = crate::preferences::forced_text_scale() {
            session.harness_mut().set_text_scale(scale);
        }
        if let Some(direction) = crate::preferences::forced_direction() {
            session.harness_mut().set_direction(direction);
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
        crate::fonts::load(session.harness_mut(), &options.fonts);
        crate::fonts::load_from_env(session.harness_mut());
        #[cfg(feature = "system-fonts")]
        {
            let system_fonts = std::env::var("ZELAZO_SYSTEM_FONTS");
            let bundled_only = options.bundled_fonts_only || system_fonts.as_deref() == Ok("0");
            let at_start = options.system_fonts_at_start || system_fonts.as_deref() == Ok("1");
            if !bundled_only && at_start {
                // Before the scan, or another language makes it once more.
                session.harness_mut().follow_language();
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
        let blink = options.caret_blink();
        session.caret_follows_system = blink == CaretBlink::System;
        match blink.half_period_ms() {
            Some(half_period_ms) => session.set_caret_blink_ms(half_period_ms),
            None => session.set_caret_steady(true),
        }
        session.harness_mut().set_middle_scrolls(options.middle_scrolls());
        session.set_trace_input(options.trace_input || std::env::var_os("ZELAZO_TRACE_INPUT").is_some());
        session.set_debug_overlay(options.debug_overlay || std::env::var_os("ZELAZO_DEBUG_OVERLAY").is_some());
        if options.still || std::env::var("ZELAZO_STILL").as_deref() == Ok("1") {
            session.harness_mut().set_still(true);
        }
        session.set_clock_frozen(options.frozen_clock || std::env::var("ZELAZO_CLOCK").as_deref() == Ok("frozen"));
        if let Some(path) = options.session_file() {
            session.begin_file(&path, &options.title);
        }
        let mut clock = WallClock::start();
        clock.set_frozen(session.clock_frozen());
        session.harness_mut().check_memory(findings::checks_memory(&options));
        let pacing = pacing::Pacing::new(options.max_frame_rate());
        let slow_watch = crate::slow_watch::SlowWatch::wanted(&options);
        session.harness_mut().runtime_mut().monitor_work(Some(monitor.clone()));
        #[cfg(not(target_family = "wasm"))]
        let stand_still = slow_watch
            .is_on()
            .then(|| crate::stand_still::StandStill::watch(monitor, super::watch::say));
        let keyboard = crate::keyboard::Keyboard::of_this_system();
        session.harness_mut().set_apple_keys(keyboard.is_apple());
        let mut handler = Handler {
            session,
            keyboard,
            options,
            proxy: self.event_loop.create_proxy(),
            waiting: VecDeque::new(),
            parked: Vec::new(),
            spare: None,
            last_shown: None,
            own_decorations: false,
            frame_pointer: crate::frame_pointer::FramePointer::default(),
            fullscreen: false,
            asked: None,
            warned: None,
            report: None,
            ime: None,
            ime_composing: false,
            pacing,
            visibility: visibility::Visibility::default(),
            awake: crate::awake::Awake::default(),
            #[cfg(windows)]
            taskbar: crate::taskbar::Taskbar::default(),
            tray_seen: None,
            #[cfg(all(feature = "tray", not(any(target_os = "android", target_family = "wasm"))))]
            tray: None,
            #[cfg(not(all(feature = "tray", not(any(target_os = "android", target_family = "wasm")))))]
            tray_missing_told: false,
            findings: findings::Findings::default(),
            slow_watch,
            #[cfg(not(target_family = "wasm"))]
            _stand_still: stand_still,
            idle_trim: idle_trim::IdleTrim::default(),
            gfx: None,
            surface_released: false,
            #[cfg(feature = "accessibility")]
            access: None,
            clock,
            stale: true,
            redraw_pending: false,
            cursor: Cursor::Arrow,
            place: placement::PlaceFollower::default(),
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
