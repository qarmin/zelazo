//! What updates ask of the main window (`Task::window`), and the user's wish to close it.

use winit::{
    dpi::{LogicalPosition, PhysicalPosition, Position},
    event_loop::ActiveEventLoop,
    window::{ResizeDirection, UserAttentionType, WindowLevel},
};
use zelazo_app::{App, ResizeEdge, WindowRequest};

use super::Handler;

impl<A: App> Handler<A> {
    pub(super) fn do_window_requests(&mut self) {
        for request in self.session.harness_mut().take_window_requests() {
            self.do_window_request(request);
        }
    }

    fn show_window(&mut self, visible: bool) {
        let Some(gfx) = &self.gfx else {
            return;
        };
        gfx.window.set_visible(visible);
        #[cfg(windows)]
        if visible {
            let harness = self.session.harness();
            let theme = harness.runtime().theme();
            self.taskbar.show_again(&gfx.window, harness.text_engine(), theme);
        }
        self.set_withdrawn(!visible);
    }

    fn do_window_request(&mut self, request: WindowRequest) {
        if let WindowRequest::Visible(visible) = request {
            self.show_window(visible);
            return;
        }
        let Some(gfx) = &self.gfx else {
            return;
        };
        let window = &gfx.window;
        let result = match request {
            WindowRequest::Drag => window.drag_window(),
            WindowRequest::Resize(edge) => window.drag_resize_window(direction(edge)),
            _ => Ok(()),
        };
        if let Err(error) = result {
            log::warn!("the window manager refused {request:?}: {error}");
        }
        match request {
            WindowRequest::Drag | WindowRequest::Resize(_) | WindowRequest::Visible(_) => {}
            #[cfg(windows)]
            WindowRequest::Progress(progress) => self.taskbar.set_progress(window, progress),
            #[cfg(windows)]
            WindowRequest::Badge(count) => {
                let harness = self.session.harness();
                let theme = harness.runtime().theme();
                self.taskbar.set_badge(window, count, harness.text_engine(), theme);
            }
            #[cfg(not(windows))]
            WindowRequest::Progress(_) | WindowRequest::Badge(_) => {}
            WindowRequest::Minimize => window.set_minimized(true),
            WindowRequest::ToggleMaximize => window.set_maximized(!window.is_maximized()),
            WindowRequest::Maximize(maximized) => window.set_maximized(maximized),
            WindowRequest::Fullscreen(fullscreen) => {
                self.session.fullscreen_requested = Some(fullscreen);
                self.fullscreen_as_asked();
            }
            WindowRequest::SetSize { width, height } if width > 0 && height > 0 => {
                self.session.resize_requested = Some((width, height));
                self.resize_as_asked();
            }
            WindowRequest::SetSize { .. } => log::warn!("a window cannot take the size of {request:?}"),
            WindowRequest::MoveTo { x, y } => window.set_outer_position(self.layout_position(x, y)),
            WindowRequest::AlwaysOnTop(above) => window.set_window_level(if above {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            }),
            WindowRequest::Focus => window.focus_window(),
            WindowRequest::FocusFor(token) => crate::activation::focus(window, &token),
            WindowRequest::Attention(wanted) => {
                window.request_user_attention(wanted.then_some(UserAttentionType::Informational));
            }
            WindowRequest::Menu { x, y } => {
                let scale = self.session.harness().scale_factor();
                window.show_window_menu(PhysicalPosition::new(x * scale, y * scale));
            }
        }
    }

    fn layout_position(&self, x: i32, y: i32) -> Position {
        if self.options.unscaled {
            PhysicalPosition::new(x, y).into()
        } else {
            LogicalPosition::new(x, y).into()
        }
    }

    /// Whether the wish to close is of a button of the title bar that was let go but not pressed.
    pub(super) fn is_stray_close(&self) -> bool {
        self.gfx
            .as_ref()
            .is_some_and(|gfx| self.frame_pointer.is_stray_close(&gfx.window))
    }

    /// The user wants the window gone: it closes unless the application has something to settle first.
    pub(super) fn close_as_asked(&mut self, event_loop: &ActiveEventLoop) {
        if self.session.harness_mut().runtime_mut().ask_to_close() {
            self.close(event_loop);
        }
    }

    /// Closes the window and ends the loop, after the application's last word.
    pub(super) fn close(&mut self, event_loop: &ActiveEventLoop) {
        self.follow_placement();
        self.session.harness_mut().runtime_mut().close();
        event_loop.exit();
    }
}

const fn direction(edge: ResizeEdge) -> ResizeDirection {
    match edge {
        ResizeEdge::North => ResizeDirection::North,
        ResizeEdge::South => ResizeDirection::South,
        ResizeEdge::East => ResizeDirection::East,
        ResizeEdge::West => ResizeDirection::West,
        ResizeEdge::NorthEast => ResizeDirection::NorthEast,
        ResizeEdge::NorthWest => ResizeDirection::NorthWest,
        ResizeEdge::SouthEast => ResizeDirection::SouthEast,
        ResizeEdge::SouthWest => ResizeDirection::SouthWest,
    }
}
