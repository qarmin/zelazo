use winit::window::CursorIcon;
use zelazo_app::App;
use zelazo_ir::Cursor;

use super::Handler;

impl<A: App> Handler<A> {
    pub(super) fn apply_cursor(&mut self) {
        let Some(gfx) = &self.gfx else {
            return;
        };
        let cursor = self.session.cursor();
        if cursor == self.cursor {
            return;
        }
        let before = std::mem::replace(&mut self.cursor, cursor);
        if before == Cursor::Hidden || cursor == Cursor::Hidden {
            gfx.window.set_cursor_visible(cursor != Cursor::Hidden);
        }
        if cursor == Cursor::Hidden {
            return;
        }
        gfx.window.set_cursor(match cursor {
            Cursor::Text => CursorIcon::Text,
            Cursor::Pointer => CursorIcon::Pointer,
            Cursor::Move => CursorIcon::Move,
            Cursor::Grab => CursorIcon::Grab,
            Cursor::Grabbing => CursorIcon::Grabbing,
            Cursor::ColResize => CursorIcon::ColResize,
            Cursor::RowResize => CursorIcon::RowResize,
            Cursor::NotAllowed => CursorIcon::NotAllowed,
            Cursor::Crosshair => CursorIcon::Crosshair,
            Cursor::Wait => CursorIcon::Wait,
            Cursor::Progress => CursorIcon::Progress,
            Cursor::Help => CursorIcon::Help,
            Cursor::Copy => CursorIcon::Copy,
            Cursor::Alias => CursorIcon::Alias,
            Cursor::ZoomIn => CursorIcon::ZoomIn,
            Cursor::ZoomOut => CursorIcon::ZoomOut,
            Cursor::NsResize => CursorIcon::NsResize,
            Cursor::EwResize => CursorIcon::EwResize,
            Cursor::NwseResize => CursorIcon::NwseResize,
            Cursor::NeswResize => CursorIcon::NeswResize,
            // `Cursor` may grow; a shape this window does not know is the arrow.
            _ => CursorIcon::Default,
        });
    }
}
