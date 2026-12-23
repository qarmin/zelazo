//! The window's size: what the system gave against what was asked, and a size a control client asks for
//! (`window {"resize": {"width", "height"}}`).

use winit::{
    dpi::{LogicalSize, PhysicalSize, Size},
    event::InnerSizeWriter,
    window::Fullscreen,
};
use zelazo_app::App;
use zelazo_ir::WindowId;

use super::Handler;
use crate::options::WindowMode;

impl<A: App> Handler<A> {
    pub(super) fn warn_if_resized(&mut self, width: u32, height: u32) {
        let (Some(asked), Some(gfx)) = (self.asked, &self.gfx) else {
            return;
        };
        if gfx.window.fullscreen().is_some() {
            return;
        }
        let scale = f64::from(self.options.scale_of(gfx.window.scale_factor()));
        if self.warned == Some((width, height)) {
            return;
        }
        if let Some(line) = crate::startup::size_warning(asked, scale, (width, height)) {
            self.warned = Some((width, height));
            crate::startup::print(&self.options, &[line], true);
        }
    }

    /// An `--unscaled` window keeps its pixels when the display's scale changes, where winit would keep its size in
    /// logical units; a held size is held again, since the system keeps its limits in logical units too.
    pub(super) fn keep_pixels(&self, writer: &mut InnerSizeWriter) {
        let Some(gfx) = &self.gfx else {
            return;
        };
        let pixels = PhysicalSize::new(gfx.size.0, gfx.size.1);
        if let Err(error) = writer.request_inner_size(pixels) {
            log::warn!("the window could not keep its pixels at the new scale: {error}");
        }
        if matches!(self.options.mode, WindowMode::Fixed | WindowMode::Borderless) {
            crate::gfx::hold_size(&gfx.window, pixels.into());
        }
    }

    /// Asks the system for the size a `window` request named, in layout units (pixels for an `--unscaled` window);
    /// the new size arrives with `Resized` as any other, unless the system applied it at once.
    pub(super) fn resize_as_asked(&mut self) {
        let (Some((width, height)), Some(gfx)) = (self.session.resize_requested.take(), self.gfx.as_ref()) else {
            return;
        };
        let size = self.layout_size(width, height);
        let now = if matches!(self.options.mode, WindowMode::Fixed | WindowMode::Borderless) {
            // Only of a window that is held: another is the user's to resize, also after it was full screen.
            self.asked = Some((width, height));
            crate::gfx::hold_size(&gfx.window, size);
            None
        } else {
            gfx.window.request_inner_size(size)
        };
        if let Some(now) = now.filter(|now| now.width > 0 && now.height > 0) {
            if let Some(Err(error)) = self.gfx.as_mut().map(|gfx| gfx.resize(now.width, now.height)) {
                log::warn!("the window could not take its new size: {error}");
            }
            self.session.resized(now.width, now.height);
            self.stale = true;
        }
    }

    fn layout_size(&self, width: u32, height: u32) -> Size {
        if self.options.unscaled {
            PhysicalSize::new(width, height).into()
        } else {
            LogicalSize::new(width, height).into()
        }
    }

    /// Fills the monitor or leaves it as a `window` request asked. A held size is let go meanwhile, since an X11
    /// window manager refuses to make a window of fixed size full screen, and held again after.
    pub(super) fn fullscreen_as_asked(&mut self) {
        let (Some(fullscreen), Some(gfx)) = (self.session.fullscreen_requested.take(), self.gfx.as_ref()) else {
            return;
        };
        let held = self.asked.map(|(width, height)| self.layout_size(width, height));
        let window = &gfx.window;
        if fullscreen {
            if held.is_some() {
                window.set_min_inner_size(None::<Size>);
                window.set_max_inner_size(None::<Size>);
                window.set_resizable(true);
            }
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        } else {
            window.set_fullscreen(None);
            if let Some(held) = held {
                window.set_resizable(false);
                crate::gfx::hold_size(window, held);
            }
        }
    }
}

impl<A: App> Handler<A> {
    /// Tells the view when the window was maximized or restored, for the button of a title bar it draws itself.
    pub(super) fn follow_maximized(&mut self) {
        let Some(gfx) = self.gfx.as_ref().filter(|_| self.place_id == WindowId::MAIN) else {
            return;
        };
        let maximized = gfx.window.is_maximized();
        if self.frame.maximized != maximized {
            self.frame.maximized = maximized;
            let frame = self.frame;
            self.session.harness_mut().set_window_frame(frame);
        }
    }
}
