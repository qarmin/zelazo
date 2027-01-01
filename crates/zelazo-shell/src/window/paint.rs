//! From the session to the painter: the frame the window owes, and what the painter did with it.

use std::sync::Arc;

use web_time::Instant;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use zelazo_app::App;
use zelazo_test::{FrameEnd, Painted, Reason};

use super::Handler;
use crate::{
    frame::{self, Content, Frame},
    frame_log::FrameRecord,
    options::ShellError,
    painter::Report,
};

impl<A: App> Handler<A> {
    pub(super) fn redraw(&mut self) -> Result<(), ShellError> {
        let drawn = self.draw().or_else(|error| self.recover(error));
        // On a render thread the frame is shown when its report comes; until then timers keep waiting.
        if !self.gfx.as_ref().is_some_and(|gfx| gfx.link.busy()) {
            self.release_timers();
            self.session.deliver_tasks();
        }
        drawn
    }

    /// The frame the window owes, with what building it tells the window; `None` when the window shows it already.
    pub(super) fn next_frame(&mut self) -> Result<Option<Frame>, ShellError> {
        // The application may have moved the focus away from what is being composed.
        self.session.ime_finish_left();
        self.follow_composition();
        let Some(gfx) = &mut self.gfx else {
            return Ok(None);
        };
        // A browser canvas has no size until the page has laid it out; its first `Resized` event comes soon after.
        if gfx.size.0 == 0 || gfx.size.1 == 0 {
            return Ok(None);
        }
        let frame = frame::build(&mut self.session, gfx.on_gpu, gfx.size, self.stale, &mut self.spare)?;
        if let Some(Frame {
            content: Content::Scene { media, .. },
            ..
        }) = &frame
        {
            gfx.drawn_media = Some(Arc::clone(media));
        }
        for line in self.findings.of_frame(&self.session) {
            super::watch::say(&line);
        }
        // Right after the frame, when the layout it reads is already there.
        let ime = self.session.ime_area();
        #[cfg(target_os = "android")]
        {
            let field = ime.and(self.session.harness_mut().ime_field());
            self.soft_text.sync(&self.proxy, field.as_ref());
        }
        if ime != self.ime {
            // Android has its own connection to the keyboard (`soft_text`); winit's would show one that hears nothing.
            if !cfg!(target_os = "android") && ime.is_some() != self.ime.is_some() {
                gfx.window.set_ime_allowed(ime.is_some());
            }
            if let Some(caret) = ime {
                gfx.window.set_ime_cursor_area(
                    PhysicalPosition::new(caret.x, caret.y),
                    PhysicalSize::new(caret.width, caret.height),
                );
            }
            #[cfg(target_family = "wasm")]
            if let Some(input) = &self.web_input {
                input.set_area(ime.map(|caret| (caret, gfx.window.scale_factor())));
            }
            self.ime = ime;
        }
        let size = gfx.size;
        self.apply_window_asks();
        if frame.is_some() {
            let mut causes = self.session.harness_mut().take_frame_causes();
            if self.stale {
                causes.add_reason(Reason::System);
            }
            self.session.frames.drawn_for(causes);
            self.stale = false;
        } else {
            self.stale |= self.session.harness().window() != size;
        }
        Ok(frame)
    }

    /// Zoom, title and window manager requests updates asked for. Also called when the loop goes idle: an update
    /// that changes nothing on screen (a press on the maximize button) brings no frame that would apply them.
    pub(super) fn apply_window_asks(&mut self) {
        // A frame of another window comes here too, and what was asked is about the main one.
        if self.place_id != zelazo_ir::WindowId::MAIN {
            return;
        }
        if let Some(factor) = self.session.harness_mut().take_zoom() {
            self.session.set_zoom(factor);
            self.stale = true;
        }
        let Some(gfx) = &self.gfx else {
            return;
        };
        if let Some(title) = self.session.harness_mut().take_title() {
            gfx.window.set_title(&title);
        }
        self.do_window_requests();
    }

    pub(super) fn draw(&mut self) -> Result<(), ShellError> {
        if self.gfx.as_ref().is_none_or(|gfx| gfx.link.busy()) {
            return Ok(());
        }
        if self.pacing.holds(Instant::now()) {
            return Ok(());
        }
        let made = self.session.harness().frames_rendered();
        let Some(frame) = self.next_frame()? else {
            if self.session.harness().frames_rendered() > made && !self.stale {
                let causes = self.session.harness().frame_causes().clone();
                self.watch_frame(None, FrameEnd::Unchanged, &causes);
            }
            self.session.frames.asked_again(false);
            return Ok(());
        };
        self.pacing.built(frame.started);
        if let Some(gfx) = &mut self.gfx
            && let Some(report) = gfx.link.show(frame)?
        {
            self.finish(report);
        }
        Ok(())
    }

    /// Takes in what the painter did with a frame, and asks for the next one when something changed meanwhile.
    pub(super) fn finish(&mut self, report: Report) {
        #[cfg(feature = "accessibility")]
        if let (Some(access), Some(_)) = (self.access.as_mut(), report.shown.as_ref()) {
            access.update(&mut self.session);
        }
        let again = report.retry || self.stale || self.session.needs_frame();
        self.stale |= report.lost;
        self.session.counters.lost_frames += u64::from(report.lost);
        if report.pixels.is_some() {
            self.spare = report.pixels;
        }
        if let Some(shown) = report.shown {
            if let Some(viewer) = self.session.harness().video_viewer() {
                viewer.mark_presented();
            }
            let now = Instant::now();
            let causes = self.session.frames.take_causes();
            let painted = Painted {
                paint_us: shown.paint_us,
                present_us: shown.present_us,
                uploaded_bytes: shown.bytes,
            };
            self.watch_frame(Some(painted), FrameEnd::Shown, &causes);
            let stages = self.session.harness().counted_stages();
            let interval_us = self
                .last_shown
                .replace(now)
                .map(|before| u64::try_from((now - before).as_micros()).unwrap_or(u64::MAX));
            let record = FrameRecord {
                at_ms: self.session.harness().clock().now_ms(),
                interval_us,
                after_idle: self.session.frames.after_idle(),
                stages,
                paint_us: shown.paint_us,
                present_us: shown.present_us,
                gpu_us: shown.gpu_us,
                uploaded_bytes: shown.bytes,
                causes,
            };
            self.session.frames.push(record, self.options.frame_summary.is_some());
            if let Some(every) = self.options.frame_summary
                && let Some(line) = self.session.frames.summary_due(every, now)
            {
                log::info!("frames: {line}");
            }
            let counters = &mut self.session.counters;
            counters.stages = stages;
            if let Some(interval_us) = interval_us {
                counters.last_interval_us = interval_us;
            }
            counters.presented_frames += 1;
            counters.uploaded_bytes += shown.bytes;
            counters.last_uploaded_bytes = shown.bytes;
            counters.uploaded_regions += shown.regions;
            if let Some(scene) = shown.scene {
                counters.instances = scene.instances as u64;
                counters.glyphs = scene.glyphs as u64;
                counters.draw_calls = scene.draw_calls as u64;
                counters.atlas_glyphs = scene.atlas_glyphs as u64;
                counters.textures = scene.textures as u64;
                counters.missing_media = scene.missing_media as u64;
                counters.imported_frames += scene.imported_frames as u64;
            }
            counters.last_paint_us = shown.paint_us;
            counters.last_present_us = shown.present_us;
            counters.slowest_paint_us = counters.slowest_paint_us.max(shown.paint_us);
            if let Some(gpu_us) = shown.gpu_us {
                counters.last_gpu_us = Some(gpu_us);
                counters.slowest_gpu_us = Some(counters.slowest_gpu_us.map_or(gpu_us, |slowest| slowest.max(gpu_us)));
            }
        }
        let animating = self.session.harness().next_animation_ms().is_some();
        self.session.frames.asked_again(again || animating);
        if let (true, Some(gfx)) = (again, &self.gfx) {
            gfx.window.request_redraw();
        }
        self.release_parked(true);
    }
}
