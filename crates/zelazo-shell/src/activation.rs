//! Brings the window to the front for a program that handed over an `xdg-activation` token. winit takes such a token only
//! when it creates a window (`docs/EXTERNAL_DEPS.md`, winit).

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
        Connection, Dispatch, QueueHandle, delegate_noop,
        globals::{GlobalListContents, registry_queue_init},
        protocol::wl_registry,
    };
    use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;
    use winit::window::Window;

    use crate::wayland_display;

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
        let Some(connection) = wayland_display::connection(window)? else {
            return Ok(Answer::NotWayland);
        };
        let surface = wayland_display::surface(&connection, window)?;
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
