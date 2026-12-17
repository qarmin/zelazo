#![expect(clippy::print_stdout, reason = "a command line tool prints what it sees")]

//! A bare winit window that prints every key event as winit reports it, one line each: what a layout, a dead key, an
//! input method or `SendInput` really delivers, before zelazo translates it. Closing the window ends it.

use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

const TITLE: &str = "zelazo key probe";

#[derive(Default)]
struct Probe {
    window: Option<Window>,
}

impl ApplicationHandler for Probe {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            match event_loop.create_window(Window::default_attributes().with_title(TITLE)) {
                Ok(window) => {
                    window.set_ime_allowed(true);
                    self.window = Some(window);
                }
                Err(error) => {
                    println!("no window: {error}");
                    event_loop.exit();
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput {
                event, is_synthetic, ..
            } => println!(
                "key {:?} logical={:?} text={:?} physical={:?} location={:?} repeat={} synthetic={is_synthetic}",
                event.state, event.logical_key, event.text, event.physical_key, event.location, event.repeat
            ),
            WindowEvent::Ime(ime) => println!("ime {ime:?}"),
            WindowEvent::ModifiersChanged(modifiers) => println!("modifiers {:?}", modifiers.state()),
            _ => {}
        }
    }
}

fn main() -> Result<(), winit::error::EventLoopError> {
    let event_loop = EventLoop::new()?;
    event_loop.run_app(&mut Probe::default())
}
