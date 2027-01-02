use std::{collections::VecDeque, sync::mpsc};

use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoopProxy},
    window::WindowId,
};
use zelazo_app::App;
use zelazo_gpu::GpuError;
use zelazo_ir::Cursor;
use zelazo_layout::Rect;
use zelazo_test::{Raster, RenderPath};

use crate::{
    gfx::{Gfx, Opening},
    options::{ShellError, WindowMode, WindowOptions},
    painter::Report,
    session::Session,
    wall::WallClock,
};

mod answer;
mod awake;
mod capture;
mod cursor;
mod events;
mod extra;
mod findings;
mod idle_trim;
mod input;
mod made;
mod pacing;
mod paint;
mod parked;
mod placement;
mod recover;
mod requests;
mod resize;
mod safe_area;
mod shell;
#[cfg(target_os = "android")]
mod soft_text;
mod tray;
mod visibility;
mod watch;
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
use placement::Screen;
pub use shell::{Shell, run_app, run_app_in};
use web_time::Instant;
use windowing::windowing;

type Answer = mpsc::Sender<Option<String>>;

pub(crate) enum ShellEvent {
    TasksFinished,
    Request(String, Answer),
    /// The render thread of a window is done with the frame it was given; the number is `Reporter::painter`.
    Frame(zelazo_ir::WindowId, u32, Result<Report, GpuError>),
    /// The desktop's dark mode or reduced motion setting, as the portal tells it.
    Preference(crate::preferences::Preference),
    /// The theme file of `WindowOptions::theme_file` changed and was loaded again.
    ThemeFile(Box<crate::theme_watch::Reloaded>),
    /// The icon in the tray or an item of its menu was pressed.
    #[cfg_attr(not(feature = "tray"), expect(dead_code, reason = "nothing in the tray to press"))]
    Tray(zelazo_app::TrayPress),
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
    keyboard: crate::keyboard::Keyboard,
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
    place: placement::PlaceFollower,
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
    /// Control requests not answered yet, in the order they came.
    waiting: VecDeque<answer::Waiting>,
    /// `window` requests answered later: after the main window's next frame, or once a node was pointed at.
    parked: Vec<parked::Parked>,
    /// The pixel buffer of the last CPU frame, to be filled again.
    spare: Option<Vec<u8>>,
    last_shown: Option<Instant>,
    /// What the view is told of the main window's frame (`ViewCx::window_frame`).
    own_decorations: bool,
    frame_pointer: crate::frame_pointer::FramePointer,
    /// As last seen by `follow_placement`.
    fullscreen: bool,
    /// The size a window that is not resizable asked for, and the last size it was warned about.
    asked: Option<(u32, u32)>,
    warned: Option<(u32, u32)>,
    /// The startup report until the render thread has made the painter it ends with.
    report: Option<Vec<String>>,
    /// The caret area the input method was told last; `None` while it is switched off.
    ime: Option<Rect>,
    /// The input method was composing when it last told of something.
    ime_composing: bool,
    pacing: pacing::Pacing,
    visibility: visibility::Visibility,
    awake: crate::awake::Awake,
    #[cfg(windows)]
    taskbar: crate::taskbar::Taskbar,
    /// The update after which the tray was last brought up to date.
    tray_seen: Option<u64>,
    #[cfg(all(feature = "tray", not(any(target_os = "android", target_family = "wasm"))))]
    tray: Option<crate::tray::Tray>,
    #[cfg(not(all(feature = "tray", not(any(target_os = "android", target_family = "wasm")))))]
    tray_missing_told: bool,
    findings: findings::Findings,
    slow_watch: crate::slow_watch::SlowWatch,
    #[cfg(not(target_family = "wasm"))]
    _stand_still: Option<crate::stand_still::StandStill>,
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
        self.stale |= self.session.take_pick_change();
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
        self.follow_refresh_rate(events::refresh_rate(&gfx.window));
        // On Linux winit knows only the theme it was told to draw its own frame in; the portal says the setting there.
        #[cfg(not(target_os = "linux"))]
        if let Some(theme) = gfx.window.theme() {
            let scheme = crate::preferences::scheme_of(theme);
            self.session.harness_mut().set_system_scheme(Some(scheme));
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
        self.set_suspended(false);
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
        self.own_decorations = crate::decorations::own(event_loop, &self.options);
        self.frame_pointer = crate::frame_pointer::FramePointer::new(event_loop);
        let position = if self.options.monitor.is_some() {
            self.options.position
        } else {
            let screens: Vec<_> = event_loop
                .available_monitors()
                .map(|monitor| Screen::of(&monitor))
                .collect();
            placement::in_sight(self.options.position, asked.0, self.options.unscaled, &screens)
        };
        let opening = Opening {
            title: &self.options.title,
            size: asked,
            mode: self.options.mode,
            own_decorations: self.own_decorations,
            unscaled: self.options.unscaled,
            renderer: self.options.renderer,
            text: self.session.harness().text_engine(),
            threaded: cfg!(not(target_family = "wasm"))
                && !(self.options.single_thread || std::env::var("ZELAZO_RENDER_THREAD").as_deref() == Ok("0")),
            proxy: crate::render::Reporter {
                proxy: self.proxy.clone(),
                window: zelazo_ir::WindowId::MAIN,
                painter: 0,
            },
            identity: crate::identity::Identity {
                icon: self.options.icon.as_ref(),
                app_id: self.options.app_id.as_deref(),
                min_size: self.options.min_size,
                position,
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
                let fullscreen = self.options.mode == WindowMode::Fullscreen;
                let harness = self.session.harness_mut();
                harness.set_own_decorations(self.own_decorations);
                harness.set_window_filling(self.options.maximized, fullscreen);
                let focused = gfx.window.has_focus();
                let ready = gfx.ready;
                self.session.counters.renderer = if gfx.on_gpu { RenderPath::Gpu } else { RenderPath::Cpu };
                self.take_on(&gfx);
                if gfx.size.0 > 0 && gfx.size.1 > 0 {
                    self.session.resized(gfx.size.0, gfx.size.1);
                }
                self.session.set_window_focused(focused);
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
            self.set_suspended(true);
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

    fn memory_warning(&mut self, _event_loop: &ActiveEventLoop) {
        self.session.harness_mut().memory_low();
        self.request_frame_if_needed();
    }

    /// The windows go while the loop can still tell the system: tasks that run on are waited for after it, and until
    /// then a window dropped later would stay on the screen, dead.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Its objects live on winit's connection to the display, which closes with the loop.
        self.frame_pointer = crate::frame_pointer::FramePointer::default();
        self.awake = crate::awake::Awake::default();
        #[cfg(feature = "accessibility")]
        {
            self.access = None;
        }
        self.gfx = None;
        self.places.clear();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, winit: WindowId, event: WindowEvent) {
        self.follow_frame_pointer();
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
        self.follow_frame_pointer();
        // A quit changes nothing on screen, so no frame would come to see it after the event that asked.
        if self.session.harness_mut().take_quit() {
            self.close(event_loop);
            return;
        }
        self.apply_window_asks();
        self.follow_tray();
        self.sync_windows(event_loop);
        self.follow_awake(event_loop);
        self.wait_for_what_comes(event_loop);
        self.request_frames_of_other_windows();
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: ShellEvent) {
        self.follow_frame_pointer();
        let window = match &event {
            ShellEvent::Frame(id, ..) => Some(*id),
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
            | ShellEvent::ThemeFile(_)
            | ShellEvent::Tray(_) => None,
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
            self.close(event_loop);
            return;
        }
        if std::mem::take(&mut self.session.close_asked) {
            self.close_as_asked(event_loop);
        }
        self.sync_windows(event_loop);
    }
}
