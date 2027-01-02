//! The screen saver and power saving of the X server itself. GNOME and KDE on X11 count the idle time on their own and
//! listen only to D-Bus (`portal.rs`).

use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use x11rb::{connection::Connection, protocol::screensaver::ConnectionExt, rust_connection::RustConnection};

use super::{Held, Hold};

/// The first version that can suspend the screen saver.
const VERSION: (u8, u8) = (1, 1);

/// The server forgets the suspension with the connection that asked for it.
struct Suspended(#[expect(dead_code, reason = "kept open")] RustConnection);

impl Hold for Suspended {}

pub(super) fn hold(window: &Window) -> Result<Option<Held>, String> {
    let handle = window.window_handle().map_err(|error| error.to_string())?;
    if !matches!(handle.as_raw(), RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_)) {
        return Ok(None);
    }
    let connection = suspend().map_err(|error| format!("the screen saver of X11: {error}"))?;
    Ok(Some(Box::new(Suspended(connection))))
}

fn suspend() -> Result<RustConnection, Box<dyn std::error::Error>> {
    let (connection, _) = x11rb::connect(None)?;
    connection.screensaver_query_version(VERSION.0, VERSION.1)?.reply()?;
    connection.screensaver_suspend(1)?.check()?;
    connection.flush()?;
    Ok(connection)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use x11rb::protocol::{
        screensaver::State,
        xproto::{Blanking, ConnectionExt as _, Exposures},
    };

    use super::*;

    const TIMEOUT_SECONDS: i16 = 1;
    const LONGER: Duration = Duration::from_millis(2500);

    fn state(connection: &RustConnection, root: u32) -> State {
        let info = connection.screensaver_query_info(root).unwrap().reply().unwrap();
        State::from(info.state)
    }

    #[test]
    #[ignore = "sets the screen saver of the X11 display, run under Xvfb"]
    fn the_screen_saver_of_the_server_waits_until_the_hold_is_dropped() {
        let (connection, screen) = x11rb::connect(None).unwrap();
        let root = connection.setup().roots[screen].root;
        connection
            .set_screen_saver(TIMEOUT_SECONDS, 0, Blanking::PREFERRED, Exposures::ALLOWED)
            .unwrap()
            .check()
            .unwrap();
        let held = suspend().unwrap();
        std::thread::sleep(LONGER);
        assert_eq!(state(&connection, root), State::OFF);
        drop(held);
        std::thread::sleep(LONGER);
        assert_eq!(state(&connection, root), State::ON);
    }
}
