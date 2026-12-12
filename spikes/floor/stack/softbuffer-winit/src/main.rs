use std::num::NonZeroU32;
use std::rc::Rc;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

#[derive(Default)]
struct App {
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let window = Rc::new(el.create_window(Window::default_attributes()).expect("window"));
        let ctx = softbuffer::Context::new(window.clone()).expect("ctx");
        self.surface = Some(softbuffer::Surface::new(&ctx, window.clone()).expect("surface"));
        self.window = Some(window);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        match e {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => {
                let (Some(w), Some(s)) = (&self.window, &mut self.surface) else { return };
                let size = w.inner_size();
                s.resize(NonZeroU32::new(size.width).expect("w"), NonZeroU32::new(size.height).expect("h")).expect("resize");
                let mut b = s.buffer_mut().expect("buffer");
                b.fill(0x00336699);
                b.present().expect("present");
            }
            _ => {}
        }
    }
}

fn main() {
    EventLoop::new().expect("loop").run_app(&mut App::default()).expect("run");
}
