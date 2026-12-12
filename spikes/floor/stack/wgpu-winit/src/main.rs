use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

#[derive(Default)]
struct App {
    state: Option<(Arc<Window>, wgpu::Surface<'static>, wgpu::Device, wgpu::Queue)>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let window = Arc::new(el.create_window(Window::default_attributes()).expect("window"));
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone()).expect("surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })).expect("adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
        let size = window.inner_size();
        surface.configure(&device, &surface.get_default_config(&adapter, size.width, size.height).expect("config"));
        self.state = Some((window, surface, device, queue));
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        match e {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => {
                let Some((_, surface, device, queue)) = &self.state else { return };
                if let wgpu::CurrentSurfaceTexture::Success(t) = surface.get_current_texture() {
                    let view = t.texture.create_view(&Default::default());
                    let mut enc = device.create_command_encoder(&Default::default());
                    drop(enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLUE), store: wgpu::StoreOp::Store },
                        })],
                        ..Default::default()
                    }));
                    queue.submit([enc.finish()]);
                    queue.present(t);
                }
            }
            _ => {}
        }
    }
}

fn main() {
    EventLoop::new().expect("loop").run_app(&mut App::default()).expect("run");
}
