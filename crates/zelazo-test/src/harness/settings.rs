//! How a harness is set up: its window, renderer, assets and what counts as a failure.

use zelazo_app::WindowState;
use zelazo_ir::{Code, Severity};
use zelazo_scene::Assets;

use super::{HarnessCore, Raster};
use crate::cause::Reason;

impl HarnessCore {
    #[must_use]
    pub fn size(mut self, width: u32, height: u32) -> Self {
        (self.width, self.height) = (width, height);
        self.dirty.add(Reason::Window);
        self
    }

    /// Changes the window size of a running application; the next frame is painted from scratch.
    pub fn resize(&mut self, width: u32, height: u32) {
        if (self.width, self.height) != (width, height) {
            (self.width, self.height) = (width, height);
            self.drop_frame();
            self.dirty.add(Reason::Window);
        }
    }

    /// The next frame is painted from scratch; what the last one showed does not appear anew in it.
    pub(crate) fn drop_frame(&mut self) {
        if let Some(rendered) = self.rendered.take() {
            self.memory.dropped_list = Some(rendered.list);
        }
    }

    /// The main window with the size and scale of its next frame.
    pub(crate) fn window_state(&self) -> WindowState {
        WindowState {
            width: self.width as f32 / self.scale,
            height: self.height as f32 / self.scale,
            scale: self.scale,
            hidden: self.occluded,
            ..self.window
        }
    }

    /// Tells the application that its main window gained or lost the keyboard focus (`App::window_changed`), at once:
    /// a window that loses it by being minimized draws no frame.
    pub fn set_window_focused(&mut self, focused: bool) {
        if self.window.focused == focused {
            return;
        }
        self.window.focused = focused;
        self.tell_window();
    }

    /// Tells the application now, not with the next frame, how its main window is.
    pub(crate) fn tell_window(&mut self) {
        if self.pane_id == zelazo_ir::WindowId::MAIN {
            let noticed = self.runtime.set_window(self.window_state());
            self.dirty.add_if(noticed, Reason::Window);
        }
    }

    /// Tells the application with the next frame whether its main window is maximized and whether it fills the
    /// monitor.
    pub fn set_window_filling(&mut self, maximized: bool, fullscreen: bool) {
        if (self.window.maximized, self.window.fullscreen) != (maximized, fullscreen) {
            (self.window.maximized, self.window.fullscreen) = (maximized, fullscreen);
            self.dirty.add(Reason::Window);
        }
    }

    /// Tells the view that it has to draw the title bar and borders of the main window (`WindowState::own_decorations`).
    pub fn set_own_decorations(&mut self, own: bool) {
        self.dirty.add_if(self.window.own_decorations != own, Reason::Window);
        self.window.own_decorations = own;
    }

    /// Tells the application what the system covers at the edges of the window, in physical pixels (`ViewCx::safe_area`
    /// gets it in units of layout).
    pub fn set_safe_area(&mut self, area: zelazo_ir::Edges<f32>) {
        self.safe_area = area;
    }

    /// The window as on a display with `scale` physical pixels per unit of layout: the frame keeps its size in
    /// pixels and shows less, larger. Rects, the tree and points given to input stay in units of layout.
    #[must_use]
    pub fn scale(mut self, scale: f32) -> Self {
        self.set_scale(scale);
        self
    }

    pub fn set_scale(&mut self, scale: f32) {
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        if self.scale.to_bits() != scale.to_bits() {
            self.scale = scale;
            self.drop_frame();
            self.dirty.add(Reason::Window);
        }
    }

    /// Draws or leaves out the text caret, for a window that blinks it; headless the caret is always drawn.
    pub fn set_caret_visible(&mut self, visible: bool) {
        if self.caret_hidden == visible {
            self.caret_hidden = !visible;
            self.dirty.add(Reason::Caret);
        }
    }

    /// Makes the screen stand (`ViewCx::still`): views read it, and spinning lines stay at the angle they were drawn
    /// with. Off by default, so a test sees what animates by itself; a picture (`--png`) turns it on.
    pub fn set_still(&mut self, still: bool) {
        self.runtime.set_still(still);
        self.animation.0.set_still(still);
        for pane in &mut self.panes {
            pane.set_still(still);
        }
        self.dirty.add(Reason::Settings);
    }

    #[must_use]
    pub fn still(mut self) -> Self {
        self.set_still(true);
        self
    }

    /// Whether the last frame's view had a text caret (drawn or not).
    pub fn has_caret(&self) -> bool {
        self.rendered.as_ref().is_some_and(|rendered| rendered.has_caret)
    }

    pub fn scale_factor(&self) -> f32 {
        self.scale
    }

    /// For a window: every frame repaints only the damaged regions of the previous one, instead of rendering the
    /// whole window and checking the repaint against it as tests do.
    #[must_use]
    pub fn incremental(mut self) -> Self {
        self.set_raster(Raster::Incremental);
        self
    }

    /// How the CPU renderer scales video frames: a window on a CPU too slow for bilinear sampling picks nearest.
    pub fn set_video_scaling(&mut self, scaling: zelazo_raster_cpu::VideoScaling) {
        self.renderer.set_video_scaling(scaling);
        self.drop_frame();
        self.dirty.add(Reason::Settings);
    }

    /// The SIMD level the CPU renderer rasterizes with; the reference level unless a window opts into the fastest.
    pub fn set_simd(&mut self, simd: zelazo_raster_cpu::SimdLevel) {
        self.renderer.set_simd(simd);
        self.drop_frame();
        self.dirty.add(Reason::Settings);
    }

    /// Changes when the CPU renderer paints; the window picks the mode that fits how it shows frames.
    pub fn set_raster(&mut self, raster: Raster) {
        if self.raster != raster {
            self.raster = raster;
            self.sync_view_checks();
            self.drop_frame();
            self.dirty.add(Reason::Settings);
        }
    }

    /// Compares every frame with one laid out and built from scratch, as `Raster::Checked` does, in any raster mode:
    /// how a window looks for a stale frame memory (`E-APP-005` in the frame's diagnostics), and checks the view
    /// (`Runtime::check_views`).
    pub fn check_memory(&mut self, on: bool) {
        self.memory_checked = on;
        self.sync_view_checks();
    }

    /// Whether frames are compared with ones from scratch.
    pub(crate) fn is_checked(&self) -> bool {
        self.raster == Raster::Checked || self.memory_checked
    }

    fn sync_view_checks(&mut self) {
        let checked = self.is_checked();
        self.runtime.check_views(checked);
    }

    #[must_use]
    pub fn assets(mut self, assets: impl Assets + 'static) -> Self {
        self.assets.assets = Box::new(assets);
        self.dirty.add(Reason::Settings);
        self
    }

    #[must_use]
    pub fn allow(mut self, code: Code) -> Self {
        self.policy.allowed.push(code);
        self
    }

    #[must_use]
    pub fn fail_from(mut self, minimum: Severity) -> Self {
        self.policy.minimum = minimum;
        self
    }

    /// Holds timers back or lets them go; unlike `runtime_mut` it leaves the frame as it is, so a window that holds
    /// timers for the frame it owes does not owe one more because of it.
    pub fn hold_timers(&mut self, hold: bool) {
        self.runtime.hold_timers(hold);
    }

    /// Like `hold_timers` for any open window.
    pub fn hold_timers_of(&mut self, id: zelazo_ir::WindowId, hold: bool) {
        self.runtime.hold_timers_of(id, hold);
    }
}
