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

    fn do_window_request(&mut self, request: WindowRequest) {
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
            WindowRequest::Drag | WindowRequest::Resize(_) => {}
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
