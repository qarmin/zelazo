//! The Wayland connection of winit, for the protocols winit does not speak.

use wayland_client::{Connection, Proxy, protocol::wl_surface::WlSurface};
use winit::{
    raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle},
    window::Window,
};

/// `None` on X11. Whoever keeps the connection drops it in `exiting`, before winit closes the display.
pub(crate) fn connection(of: &impl HasDisplayHandle) -> Result<Option<Connection>, String> {
    let handle = of.display_handle().map_err(|error| error.to_string())?;
    let RawDisplayHandle::Wayland(display) = handle.as_raw() else {
        return Ok(None);
    };
    // SAFETY: the display belongs to winit's event loop, which outlives this connection; a foreign display is not
    // closed when the connection is dropped.
    let backend = unsafe { wayland_backend::client::Backend::from_foreign_display(display.display.as_ptr().cast()) };
    Ok(Some(Connection::from_backend(backend)))
}

/// The surface of `window` as an object of `connection`; not to be used once the window is gone.
pub(crate) fn surface(connection: &Connection, window: &Window) -> Result<WlSurface, String> {
    let handle = window.window_handle().map_err(|error| error.to_string())?;
    let RawWindowHandle::Wayland(handle) = handle.as_raw() else {
        return Err("the window has no Wayland surface".to_owned());
    };
    // SAFETY: the pointer is the `wl_surface` of `window`, which is borrowed here and alive.
    let surface =
        unsafe { wayland_backend::client::ObjectId::from_ptr(WlSurface::interface(), handle.surface.as_ptr().cast()) }
            .map_err(|error| error.to_string())?;
    WlSurface::from_id(connection, surface).map_err(|error| error.to_string())
}
