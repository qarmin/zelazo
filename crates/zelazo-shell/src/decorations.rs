//! Whether the application draws the title bar and borders of its main window itself (client-side decorations), and
//! the window manager operations its title bar asks for.

use winit::{
    dpi::PhysicalPosition,
    event_loop::ActiveEventLoop,
    window::{ResizeDirection, Window},
};
use zelazo_app::{ResizeEdge, WindowRequest};

use crate::options::{WindowMode, WindowOptions};

/// `1` makes an application that draws its own decorations draw them wherever it runs, `0` never: a title bar of its
/// own is tried out on a desktop that would draw one.
const FORCE_ENV: &str = "ZELAZO_OWN_DECORATIONS";

/// Whether the main window is opened without decorations of the system, for the view to draw its own: the application
/// draws them (`WindowOptions::own_decorations`), the window has a frame at all, and nobody else draws one.
pub(crate) fn own(event_loop: &ActiveEventLoop, options: &WindowOptions) -> bool {
    if !options.own_decorations || !matches!(options.mode, WindowMode::Resizable | WindowMode::Fixed) {
        return false;
    }
    match std::env::var(FORCE_ENV).as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => !system_decorates(event_loop),
    }
}

#[cfg(all(target_os = "linux", feature = "wayland"))]
fn system_decorates(event_loop: &ActiveEventLoop) -> bool {
    use winit::platform::wayland::ActiveEventLoopExtWayland;
    if !event_loop.is_wayland() {
        return true;
    }
    match wayland::offers_server_decorations(event_loop) {
        Ok(offers) => offers,
        Err(error) => {
            log::warn!(
                "could not ask the Wayland compositor for server-side decorations, the window draws its own: {error}"
            );
            false
        }
    }
}

/// X11, Windows and macOS always decorate a window that asks for it.
#[cfg(not(all(target_os = "linux", feature = "wayland")))]
fn system_decorates(_event_loop: &ActiveEventLoop) -> bool {
    true
}

#[cfg(all(target_os = "linux", feature = "wayland"))]
mod wayland {
    use wayland_client::{
        Connection, Dispatch, QueueHandle,
        globals::{GlobalListContents, registry_queue_init},
        protocol::wl_registry,
    };
    use winit::{
        event_loop::ActiveEventLoop,
        raw_window_handle::{HasDisplayHandle, RawDisplayHandle},
    };

    /// The global of xdg-decoration (`zxdg_decoration_manager_v1`): a compositor that offers it draws title bars for
    /// windows that ask (KDE, sway, wlroots); GNOME's and weston do not offer it.
    const DECORATION_MANAGER: &str = "zxdg_decoration_manager_v1";

    struct Probe;

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Probe {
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

    pub(super) fn offers_server_decorations(event_loop: &ActiveEventLoop) -> Result<bool, String> {
        let handle = event_loop.display_handle().map_err(|error| error.to_string())?;
        let RawDisplayHandle::Wayland(display) = handle.as_raw() else {
            return Err("the event loop has no Wayland display".to_owned());
        };
        // SAFETY: the display belongs to winit's event loop, which outlives this connection; a foreign display is not
        // closed when the connection is dropped.
        let backend =
            unsafe { wayland_backend::client::Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, _queue) = registry_queue_init::<Probe>(&connection).map_err(|error| error.to_string())?;
        Ok(globals
            .contents()
            .with_list(|list| list.iter().any(|global| global.interface == DECORATION_MANAGER)))
    }
}

/// Does what the view asked of the window manager; `scale` is the physical pixels of a unit of layout.
pub(crate) fn apply(window: &Window, requests: Vec<WindowRequest>, scale: f32) {
    for request in requests {
        let result = match request {
            WindowRequest::Drag => window.drag_window(),
            WindowRequest::Resize(edge) => window.drag_resize_window(direction(edge)),
            WindowRequest::Minimize => {
                window.set_minimized(true);
                Ok(())
            }
            WindowRequest::ToggleMaximize => {
                window.set_maximized(!window.is_maximized());
                Ok(())
            }
            WindowRequest::Menu { x, y } => {
                window.show_window_menu(PhysicalPosition::new(x * scale, y * scale));
                Ok(())
            }
        };
        if let Err(error) = result {
            log::warn!("the window manager refused {request:?}: {error}");
        }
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
