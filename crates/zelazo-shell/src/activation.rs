//! Brings the window to the front for a program that handed over an `xdg-activation` token. winit takes such a token only
//! when it creates a window (`docs/EXTERNAL_DEPS.md`, WI-16).

use winit::window::Window;

pub(crate) fn focus(window: &Window, token: &str) {
    #[cfg(all(target_os = "linux", feature = "wayland"))]
    match wayland::activate(window, token) {
        Ok(wayland::Answer::Asked) => return,
        Ok(wayland::Answer::NotWayland) => {}
        Err(error) => log::warn!("the window cannot come to the front on this Wayland compositor: {error}"),
    }
    #[cfg(not(all(target_os = "linux", feature = "wayland")))]
    let _ = token;
    window.focus_window();
}

#[cfg(all(target_os = "linux", feature = "wayland"))]
mod wayland {
    use wayland_client::{
        Connection, Dispatch, Proxy, QueueHandle, delegate_noop,
        globals::{GlobalListContents, registry_queue_init},
        protocol::{wl_registry, wl_surface::WlSurface},
    };
    use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;
    use winit::{
        raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle},
        window::Window,
    };

    pub(super) enum Answer {
        Asked,
        NotWayland,
    }

    struct Asking;

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Asking {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }
    delegate_noop!(Asking: XdgActivationV1);

    pub(super) fn activate(window: &Window, token: &str) -> Result<Answer, String> {
        let display = window.display_handle().map_err(|error| error.to_string())?;
        let handle = window.window_handle().map_err(|error| error.to_string())?;
        let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(handle)) =
            (display.as_raw(), handle.as_raw())
        else {
            return Ok(Answer::NotWayland);
        };
        // SAFETY: the display belongs to winit's event loop, which outlives this connection; a foreign display is not
        // closed when the connection is dropped.
        let backend =
            unsafe { wayland_backend::client::Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        // SAFETY: the pointer is the `wl_surface` of `window`, which is borrowed for as long as the proxy lives.
        let surface = unsafe {
            wayland_backend::client::ObjectId::from_ptr(WlSurface::interface(), handle.surface.as_ptr().cast())
        }
        .map_err(|error| error.to_string())?;
        let surface = WlSurface::from_id(&connection, surface).map_err(|error| error.to_string())?;
        let (globals, queue) = registry_queue_init::<Asking>(&connection).map_err(|error| error.to_string())?;
        let activation: XdgActivationV1 = globals
            .bind(&queue.handle(), 1..=1, ())
            .map_err(|error| error.to_string())?;
        activation.activate(token.to_owned(), &surface);
        activation.destroy();
        connection.flush().map_err(|error| error.to_string())?;
        Ok(Answer::Asked)
    }
}
