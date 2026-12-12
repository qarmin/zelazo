use spike_common::{Args, Backend, Recorder, Scenario};
use spike_floor::gpu::{self, FrameSet, Kind, Renderer};
use spike_floor::run::{self, Mean, Streams};
use spike_floor::{WIN_H, WIN_W, layout, png_out};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

struct Gfx {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
}

struct App {
    args: Args,
    kind: Kind,
    streams: Streams,
    set: FrameSet,
    rec: Recorder,
    gfx: Option<Gfx>,
    start: Instant,
    dirty: bool,
    upload_ms: Mean,
    submit_present_ms: Mean,
    uploaded_bytes: usize,
}

impl App {
    fn init_gfx(&mut self, event_loop: &ActiveEventLoop) {
        let window = Arc::new(
            event_loop
                .create_window(Window::default_attributes().with_title("floor-wgpu").with_inner_size(LogicalSize::new(WIN_W, WIN_H)).with_resizable(false))
                .expect("window"),
        );
        let size = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let surface = instance.create_surface(window.clone()).expect("surface");
        let (adapter, device, queue) = gpu::request_device(&instance, Some(&surface));
        let caps = surface.get_capabilities(&adapter);
        let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(caps.formats[0]);
        let want = match std::env::var("FLOOR_PRESENT").as_deref() {
            Ok("fifo") => wgpu::PresentMode::Fifo,
            Ok("mailbox") => wgpu::PresentMode::Mailbox,
            _ => wgpu::PresentMode::Immediate,
        };
        let present_mode = if caps.present_modes.contains(&want) { want } else { wgpu::PresentMode::Fifo };
        let mut config = surface.get_default_config(&adapter, size.width, size.height).expect("config");
        config.format = format;
        config.present_mode = present_mode;
        surface.configure(&device, &config);
        let info = adapter.get_info();
        self.rec.note("backend", format!("wgpu {:?} on {} ({:?}), surface {format:?}, present {present_mode:?}", info.backend, info.name, info.device_type));
        self.rec.note("window_physical", format!("{}x{}", size.width, size.height));
        let tiles = layout::tiles(self.args.streams, size.width, size.height);
        let renderer = Renderer::new(&device, format, self.kind, self.args.width, self.args.height, &tiles, (size.width, size.height));
        self.gfx = Some(Gfx { window, surface, device, queue, renderer });
    }

    fn redraw(&mut self) {
        let Some(gfx) = &self.gfx else { return };
        self.rec.frame_begin();
        for i in 0..self.streams.handles.len() {
            let (seq, frame) = self.streams.handles[i].latest();
            if seq == self.streams.last_seq[i] {
                continue;
            }
            self.streams.last_seq[i] = seq;
            let t = Instant::now();
            let ring_index = self.streams.ring_index(&frame);
            self.uploaded_bytes = gfx.renderer.upload(&gfx.queue, i, ring_index, &frame, &self.set);
            self.upload_ms.add(t.elapsed().as_secs_f64() * 1e3);
            self.rec.presented(i);
        }
        let t = Instant::now();
        let texture = match gfx.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            other => {
                eprintln!("surface texture unavailable: {other:?}");
                self.rec.frame_end();
                return;
            }
        };
        let view = texture.texture.create_view(&Default::default());
        let mut enc = gfx.device.create_command_encoder(&Default::default());
        gfx.renderer.draw(&mut enc, &view);
        gfx.queue.submit([enc.finish()]);
        gfx.window.pre_present_notify();
        gfx.queue.present(texture);
        self.submit_present_ms.add(t.elapsed().as_secs_f64() * 1e3);
        self.rec.frame_end();
        self.dirty = false;
    }

    fn finish(&mut self, event_loop: &ActiveEventLoop) {
        self.rec.note("upload_format", self.kind.name());
        self.rec.note("upload_api", "queue.write_texture per plane, no mips, linear sampler");
        self.rec.note("upload_bytes_per_frame", self.uploaded_bytes);
        self.rec.note("upload_ms_mean_per_stream_frame", format!("{:.3}", self.upload_ms.mean()));
        self.rec.note("acquire_encode_submit_present_ms_mean", format!("{:.3}", self.submit_present_ms.mean()));
        self.rec.note("frame_cpu_covers", "all new-frame write_texture calls + acquire + encode + submit + present call (GPU/llvmpipe work is on other threads, visible only in CPU%)");
        self.rec.note("scenario_notes", "no fps text overlay (no text stack in the floor)");
        run::finish(&self.rec, &self.args, &self.streams.produced());
        event_loop.exit();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_none() {
            self.init_gfx(event_loop);
            self.start = Instant::now();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.finish(event_loop),
            WindowEvent::RedrawRequested => self.redraw(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(gfx) = &self.gfx else { return };
        if self.start.elapsed() >= self.args.duration {
            return self.finish(event_loop);
        }
        let fresh = self.dirty || (0..self.streams.handles.len()).any(|i| self.streams.handles[i].latest().0 != self.streams.last_seq[i]);
        if fresh {
            gfx.window.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(2)));
    }
}

fn screenshot(args: &Args, kind: Kind, path: &std::path::Path) {
    let ring = spike_common::FrameRing::generate(args.width, args.height);
    let set = FrameSet::build(kind, &ring);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let (adapter, device, queue) = gpu::request_device(&instance, None);
    let tiles = layout::tiles(args.streams, WIN_W, WIN_H);
    let renderer = Renderer::new(&device, wgpu::TextureFormat::Rgba8Unorm, kind, args.width, args.height, &tiles, (WIN_W, WIN_H));
    for i in 0..args.streams {
        let idx = i % ring.frames.len();
        renderer.upload(&queue, i, idx, &ring.frames[idx], &set);
    }
    let pixels = gpu::render_offscreen(&device, &queue, &renderer, WIN_W, WIN_H);
    png_out::write_rgba(path, WIN_W, WIN_H, &pixels).expect("png");
    eprintln!("wrote {} via {:?} ({})", path.display(), adapter.get_info().name, kind.name());
}

fn main() {
    let args = run::parse_args();
    if args.backend == Backend::Cpu {
        eprintln!("spike-floor is the wgpu floor (llvmpipe/lavapipe when no GPU); use floor-cpu for the CPU path");
        std::process::exit(3);
    }
    if args.scenario != Scenario::Video {
        run::unsupported(&format!("scenario {}", run::scenario_name(args.scenario)));
    }
    let kind = Kind::from_env();
    if let Some(path) = &args.screenshot {
        return screenshot(&args, kind, path);
    }
    let streams = Streams::new(&args);
    let set = FrameSet::build(kind, &streams.ring);
    let mut rec = Recorder::new("floor", "video");
    rec.note("variant", format!("wgpu-{}", kind.name()));
    let mut app = App {
        args,
        kind,
        streams,
        set,
        rec,
        gfx: None,
        start: Instant::now(),
        dirty: true,
        upload_ms: Mean::new(),
        submit_present_ms: Mean::new(),
        uploaded_bytes: 0,
    };
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.run_app(&mut app).expect("run");
}
