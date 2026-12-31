use rustix::time::{ClockId, clock_gettime};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_pointer::{self, ButtonState, WlPointer},
        wl_registry::{self, WlRegistry},
        wl_seat::{self, Capability, WlSeat},
        wl_surface::WlSurface,
    },
};
use winit::{
    event_loop::ActiveEventLoop,
    raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle},
    window::Window,
};

use super::clicks::{Clicks, Surface};

/// `BTN_LEFT` of `linux/input-event-codes.h`.
const MAIN_BUTTON: u32 = 0x110;
/// The first version has all that is listened for here.
const SEAT_VERSION: u32 = 1;

pub(super) struct Listener {
    queue: EventQueue<Clicks>,
    pub(super) clicks: Clicks,
}

impl Listener {
    pub(super) fn new(event_loop: &ActiveEventLoop) -> Result<Self, String> {
        let handle = event_loop.display_handle().map_err(|error| error.to_string())?;
        let RawDisplayHandle::Wayland(display) = handle.as_raw() else {
            return Err("the event loop has no Wayland display".to_owned());
        };
        // SAFETY: the display belongs to winit's event loop, which outlives this connection (the handler drops
        // it in `exiting`); a foreign display is not closed when the connection is dropped.
        let backend =
            unsafe { wayland_backend::client::Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, queue) = registry_queue_init::<Clicks>(&connection).map_err(|error| error.to_string())?;
        for global in globals.contents().clone_list() {
            if global.interface == WlSeat::interface().name {
                globals
                    .registry()
                    .bind::<WlSeat, _, _>(global.name, SEAT_VERSION, &queue.handle(), ());
            }
        }
        connection.flush().map_err(|error| error.to_string())?;
        Ok(Self {
            queue,
            clicks: Clicks::default(),
        })
    }

    /// winit reads the socket for every queue, so what it handles now is already in this one. A broken connection is
    /// winit's to report.
    pub(super) fn follow(&mut self) {
        if let Err(error) = self.queue.dispatch_pending(&mut self.clicks) {
            log::debug!("the pointer over the title bar is not followed: {error}");
        }
    }
}

pub(super) fn surface_of(window: &Window) -> Option<Surface> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Wayland(handle) => Some(handle.surface.as_ptr().addr()),
        _ => None,
    }
}

/// The clock compositors stamp input with, which wraps around as theirs does.
pub(super) fn now_ms() -> u32 {
    let now = clock_gettime(ClockId::Monotonic);
    (now.tv_sec * 1000 + now.tv_nsec / 1_000_000) as u32
}

fn address(surface: &WlSurface) -> Surface {
    surface.id().as_ptr().addr()
}

impl Dispatch<WlRegistry, GlobalListContents> for Clicks {
    fn event(
        _: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, .. } = event
            && interface == WlSeat::interface().name
        {
            registry.bind::<WlSeat, _, _>(name, SEAT_VERSION, queue, ());
        }
    }
}

impl Dispatch<WlSeat, ()> for Clicks {
    fn event(_: &mut Self, seat: &WlSeat, event: wl_seat::Event, (): &(), _: &Connection, queue: &QueueHandle<Self>) {
        // A mouse plugged in later brings the capability later. One seen twice only tells everything twice.
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
            && capabilities.contains(Capability::Pointer)
        {
            seat.get_pointer(queue, ());
        }
    }
}

impl Dispatch<WlPointer, ()> for Clicks {
    fn event(
        clicks: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter { surface, surface_x, .. } => clicks.entered(address(&surface), surface_x),
            wl_pointer::Event::Leave { .. } => clicks.left(),
            wl_pointer::Event::Motion { surface_x, .. } => clicks.moved(surface_x),
            wl_pointer::Event::Button {
                time,
                button: MAIN_BUTTON,
                state: WEnum::Value(state),
                ..
            } => clicks.button(state == ButtonState::Pressed, time),
            _ => {}
        }
    }
}
