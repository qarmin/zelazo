//! What reaches the window the handler works on: its winit events, the wake before the loop sleeps, and the events
//! of the shell (finished tasks, control requests, reports of frames, accessibility).

use web_time::Instant;
use winit::{
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow},
};
use zelazo_app::App;
use zelazo_test::FRAME_BUDGET_US;

use super::{Handler, ShellEvent};
use crate::preferences::Preference;

impl<A: App> Handler<A> {
    pub(super) fn this_window_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        self.session.set_time(self.now_ms());
        #[cfg(feature = "accessibility")]
        if let (Some(access), Some(gfx)) = (self.access.as_mut(), self.gfx.as_ref()) {
            access.process_event(&gfx.window, &event);
        }
        self.cursor_deferred = cfg!(target_family = "wasm")
            && matches!(event, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. });
        match event {
            WindowEvent::CloseRequested => {
                if !self.is_stray_close() {
                    self.close_as_asked(event_loop);
                }
            }
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                self.warn_if_resized(size.width, size.height);
                let resized = self
                    .gfx
                    .as_mut()
                    .map_or(Ok(()), |gfx| gfx.resize(size.width, size.height));
                if let Err(error) = resized.or_else(|error| self.recover(error)) {
                    self.fail(event_loop, error);
                }
                self.session.resized(size.width, size.height);
                self.follow_placement();
                self.stale = true;
                #[cfg(target_family = "wasm")]
                if let Err(error) = self.redraw_in_resize() {
                    self.fail(event_loop, error);
                }
            }
            WindowEvent::Focused(focused) => {
                self.session.set_window_focused(focused);
                self.follow_composition();
                self.check_minimized();
            }
            WindowEvent::Occluded(occluded) => self.set_occluded(occluded),
            WindowEvent::ThemeChanged(theme) => {
                let scheme = crate::preferences::scheme_of(theme);
                self.session.harness_mut().set_system_scheme(Some(scheme));
            }
            WindowEvent::ScaleFactorChanged {
                scale_factor,
                mut inner_size_writer,
            } => {
                if self.options.unscaled {
                    self.keep_pixels(&mut inner_size_writer);
                }
                #[cfg(windows)]
                if let (None, Some(gfx)) = (&self.options.icon, &self.gfx) {
                    crate::exe_icon::show(&gfx.window, scale_factor);
                }
                self.session.set_scale(self.options.scale_of(scale_factor));
                self.follow_monitor();
                self.stale = true;
            }
            WindowEvent::Moved(_) => {
                // Another monitor may refresh at another rate.
                self.follow_monitor();
                self.follow_placement();
            }
            WindowEvent::RedrawRequested => {
                self.apply_cursor();
                if self.window_hidden() {
                    self.check_minimized();
                }
                // The system asks without saying why, and it may be because the window lost its content.
                self.stale |= !self.session.needs_frame();
                if let Err(error) = self.redraw() {
                    self.fail(event_loop, error);
                }
                return;
            }
            other => self.input(other),
        }
        self.request_frame_if_needed();
    }

    /// Setting a canvas's size clears it, and the browser paints the page after the resize observer's callbacks: a frame
    /// drawn only on the next animation frame would leave a blank canvas for one paint of the page per step of a drag.
    #[cfg(target_family = "wasm")]
    fn redraw_in_resize(&mut self) -> Result<(), crate::options::ShellError> {
        self.pacing.release();
        self.redraw()
    }

    pub(super) fn follow_monitor(&mut self) {
        if let Some(gfx) = &self.gfx {
            let rate = refresh_rate(&gfx.window);
            self.follow_refresh_rate(rate);
        }
    }

    pub(super) fn follow_refresh_rate(&mut self, millihertz: Option<u32>) {
        self.pacing.follow_display(millihertz);
        let budget_us = millihertz
            .filter(|&rate| rate > 0)
            .map_or(FRAME_BUDGET_US, |rate| 1_000_000_000 / u64::from(rate));
        self.session.set_frame_budget_us(budget_us);
    }

    pub(super) fn wait_for_what_comes(&mut self, event_loop: &ActiveEventLoop) {
        self.update_safe_area();
        self.update_system_bars();
        self.session.set_time(self.now_ms());
        // A turn of the wheel that moved nothing built a frame with nothing to show: no report releases its waiters.
        self.release_parked(!self.frame_coming());
        self.session.deliver_files();
        // Timers that came due while the loop slept are delivered here; without any, the loop sleeps until an event.
        self.session.deliver_tasks();
        self.watch_updates();
        // While a window owes a frame the timers are held and the frame's own event wakes the loop; a due timer would
        // only make it spin until the frame is shown.
        let wake = if self.session.timers_held() {
            None
        } else {
            [self.session.blink(), self.session.next_timer_ms()]
                .into_iter()
                .flatten()
                .min()
        };
        let faults_due = self.look_for_faults();
        let paced = self.pacing.due().filter(|_| self.pacing.waiting(Instant::now()));
        let deadline = wake.and_then(|at_ms| self.clock.deadline(at_ms));
        let flow = match deadline
            .into_iter()
            .chain(paced)
            .chain(faults_due)
            .chain(self.parked_until())
            .min()
        {
            Some(due) => ControlFlow::WaitUntil(due),
            None => ControlFlow::Wait,
        };
        event_loop.set_control_flow(flow);
        self.request_frame_if_needed();
        if self.place_id == zelazo_ir::WindowId::MAIN && !self.frame_coming() {
            let updates = self.session.harness().runtime().updates();
            self.idle_trim.idle(updates);
        }
    }

    pub(super) fn shell_event(&mut self, event_loop: &ActiveEventLoop, event: ShellEvent) {
        self.session.set_time(self.now_ms());
        match event {
            ShellEvent::TasksFinished => self.session.deliver_tasks(),
            #[cfg(feature = "hotpatch")]
            ShellEvent::Patched => {
                self.session.harness_mut().code_changed();
                self.stale = true;
            }
            ShellEvent::Preference(Preference::Scheme(scheme)) => self.session.harness_mut().set_system_scheme(scheme),
            ShellEvent::Preference(Preference::Accent(accent)) => self.session.harness_mut().set_system_accent(accent),
            ShellEvent::Preference(Preference::ReducedMotion(reduced)) => {
                if crate::preferences::forced_reduced_motion().is_none() {
                    self.session.harness_mut().set_reduced_motion(reduced);
                }
            }
            ShellEvent::Preference(Preference::TextScale(scale)) => {
                if crate::preferences::forced_text_scale().is_none() {
                    self.session.harness_mut().set_text_scale(scale);
                }
            }
            ShellEvent::Tray(press) => self.tray_pressed(&press),
            ShellEvent::ThemeFile(reloaded) => match *reloaded {
                Ok(choice) => self.session.harness_mut().set_theme_choice(choice),
                Err(problems) => {
                    for problem in &problems {
                        log::warn!(
                            "the theme file was not loaded again: {} {}",
                            problem.code,
                            problem.message
                        );
                    }
                }
            },
            #[cfg(feature = "accessibility")]
            ShellEvent::Access(event) => {
                if let Some(access) = self.access.as_mut() {
                    access.handle(event.window_event, &mut self.session);
                }
            }
            #[cfg(all(target_family = "wasm", feature = "wgpu"))]
            ShellEvent::PainterMade(_) => self.painter_made(event_loop),
            #[cfg(target_os = "android")]
            ShellEvent::SoftText(event) => self.soft_text_event(event),
            #[cfg(target_family = "wasm")]
            ShellEvent::WebText(super::web_input::WebText::Preedit(text, cursor)) => {
                self.session.ime_preedit(&text, cursor);
                self.ime_composing = self.composing();
            }
            #[cfg(target_family = "wasm")]
            ShellEvent::WebText(super::web_input::WebText::Commit(text)) => self.session.ime_commit(&text),
            ShellEvent::Request(line, answer) => {
                self.take_request(&line, answer);
            }
            ShellEvent::Frame(_, painter, _)
                if self.gfx.as_ref().is_some_and(|gfx| gfx.reporter.painter != painter) => {}
            ShellEvent::Frame(_, _, report) => {
                if let Some(gfx) = &mut self.gfx {
                    gfx.link.reported();
                }
                self.release_timers();
                match report {
                    Ok(report) => self.finish(report),
                    Err(error) => {
                        if let Err(error) = self.recover(error.into()) {
                            self.fail(event_loop, error);
                        }
                    }
                }
                // Due timers go now: a window that owes the next frame at once (a video playing) would hold them
                // again before the loop gets to them, and they would never come.
                self.session.deliver_due_timers();
            }
        }
        self.request_frame_if_needed();
    }
}

/// The refresh rate of the monitor `window` is on, in millihertz, when the system says it.
pub(super) fn refresh_rate(window: &winit::window::Window) -> Option<u32> {
    window.current_monitor()?.refresh_rate_millihertz()
}
