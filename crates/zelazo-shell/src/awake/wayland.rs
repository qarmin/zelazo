use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry,
};
use wayland_protocols::wp::idle_inhibit::zv1::client::{
    zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
};
use winit::window::Window;

use super::{Held, Hold};
use crate::wayland_display;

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
delegate_noop!(Asking: ZwpIdleInhibitManagerV1);
delegate_noop!(Asking: ZwpIdleInhibitorV1);

struct Inhibitor {
    inhibitor: ZwpIdleInhibitorV1,
    connection: Connection,
}

impl Hold for Inhibitor {}

impl Drop for Inhibitor {
    fn drop(&mut self) {
        self.inhibitor.destroy();
        if let Err(error) = self.connection.flush() {
            log::debug!("the idle inhibitor was not taken back: {error}");
        }
    }
}

pub(super) fn hold(window: &Window) -> Result<Option<Held>, String> {
    let Some(connection) = wayland_display::connection(window)? else {
        return Ok(None);
    };
    let surface = wayland_display::surface(&connection, window)?;
    let (globals, queue) = registry_queue_init::<Asking>(&connection).map_err(|error| error.to_string())?;
    let manager: ZwpIdleInhibitManagerV1 = globals
        .bind(&queue.handle(), 1..=1, ())
        .map_err(|error| format!("this Wayland compositor has no idle inhibitors: {error}"))?;
    let inhibitor = manager.create_inhibitor(&surface, &queue.handle(), ());
    manager.destroy();
    connection.flush().map_err(|error| error.to_string())?;
    Ok(Some(Box::new(Inhibitor { inhibitor, connection })))
}
