use spike_common::{Args, Backend, Recorder, Scenario};
use spike_floor::layout::{self, Rect};
use spike_floor::present::{self, Presenter};
use spike_floor::run::{self, Mean, Streams};
use spike_floor::scale::{Mode, TileScaler};
use spike_floor::scene::{self, Scene};
use spike_floor::{WIN_H, WIN_W, overlay, png_out};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

const STEP_EVERY: Duration = Duration::from_millis(250);
const STEPS: u32 = 18;

struct Video {
    streams: Streams,
    scalers: Vec<TileScaler>,
    mode: Mode,
    blit_ms: Mean,
}

struct Idle {
    scene: Scene,
    frame: u64,
    draw_hist: Vec<f64>,
    prev_overlay: Vec<Rect>,
    steps_done: u32,
    cursor: (u32, u32),
    area_sum: f64,
    draw_ms: Mean,
}

enum Work {
    Video(Video),
    Idle(Idle),
}

struct Gfx {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct App {
    args: Args,
    work: Work,
    rec: Recorder,
    presenter: Presenter,
    gfx: Option<Gfx>,
    start: Instant,
    requested: bool,
    present_ms: Mean,
    copy_ms: Mean,
}

fn script_step(scene: &mut Scene, n: u32) {
    let (btn, dialog, fill, check, thumb, tip) = (scene.find("btn-ok"), scene.find("dialog"), scene.find("progress-fill"), scene.find("checkbox"), scene.find("slider-thumb"), scene.find("tooltip"));
    let green = |on: bool| if on { [0x40, 0xa0, 0x60, 255] } else { [0x2d, 0x7d, 0x46, 255] };
    match n % 6 {
        0 => scene.set_color(btn, green(n % 12 == 0)),
        1 => scene.move_to(dialog, 700 + n * 10, 300 + n * 6),
        2 => scene.resize_w(fill, 40 + n * 24),
        3 => scene.set_color(check, if n % 12 == 3 { [0x2d, 0x7d, 0x46, 255] } else { [0x4a, 0x90, 0xd9, 255] }),
        4 => scene.move_to(thumb, 520 + n * 12, 250),
        _ => {
            let shown = scene.nodes[tip].visible;
            scene.set_visible(tip, !shown);
        }
    }
}

impl App {
    fn init_gfx(&mut self, event_loop: &ActiveEventLoop) {
        let window = Rc::new(
            event_loop.create_window(Window::default_attributes().with_title("floor-cpu").with_inner_size(LogicalSize::new(WIN_W, WIN_H)).with_resizable(false)).expect("window"),
        );
        let ctx = softbuffer::Context::new(window.clone()).expect("softbuffer context");
        let mut surface = softbuffer::Surface::new(&ctx, window.clone()).expect("surface");
        let size = window.inner_size();
        surface.resize(NonZeroU32::new(size.width).expect("w"), NonZeroU32::new(size.height).expect("h")).expect("resize");
        self.rec.note("window_physical", format!("{}x{}", size.width, size.height));
        self.gfx = Some(Gfx { window, surface });
    }

    fn redraw(&mut self) {
        let Some(gfx) = &mut self.gfx else { return };
        let os_requested = !std::mem::take(&mut self.requested);
        self.rec.frame_begin();
        let overlay_on = self.args.debug_overlay;
        let mut paint_overlay: Option<(u64, Vec<Rect>, Vec<f64>)> = None;
        let damage = match &mut self.work {
            Work::Video(v) => {
                let mut damage = Vec::new();
                for i in 0..v.streams.handles.len() {
                    let (seq, frame) = v.streams.handles[i].latest();
                    if seq == v.streams.last_seq[i] {
                        continue;
                    }
                    v.streams.last_seq[i] = seq;
                    let t = Instant::now();
                    v.scalers[i].scale(&frame, self.args.width, self.args.height);
                    v.scalers[i].blit_to(&mut self.presenter.store, WIN_W);
                    v.blit_ms.add(t.elapsed().as_secs_f64() * 1e3);
                    self.rec.presented(i);
                    damage.push(v.scalers[i].rect);
                }
                if damage.is_empty() && os_requested {
                    damage.push(self.presenter.full());
                }
                damage
            }
            Work::Idle(s) => {
                let t = Instant::now();
                let dirty = s.scene.take_damage(WIN_W, WIN_H);
                for r in &dirty {
                    s.scene.repaint(*r, &mut self.presenter.store, WIN_W);
                }
                let ms = t.elapsed().as_secs_f64() * 1e3;
                s.draw_ms.add(ms);
                s.draw_hist.push(ms);
                s.area_sum += dirty.iter().map(|r| (r.w * r.h) as f64).sum::<f64>() / (WIN_W * WIN_H) as f64;
                let mut damage = dirty.clone();
                if overlay_on {
                    damage.extend(s.prev_overlay.drain(..));
                    damage.push(overlay::HUD);
                    s.prev_overlay = dirty.iter().copied().chain([overlay::HUD]).collect();
                    paint_overlay = Some((s.frame, dirty.clone(), s.draw_hist.clone()));
                } else if dirty.is_empty() && os_requested {
                    damage.push(self.presenter.full());
                }
                if overlay_on {
                    println!(
                        "frame {:>3} t={:>6.2}s rects={} area={:>5.1}% draw={ms:.3} ms {:?}",
                        s.frame,
                        self.rec.elapsed_secs(),
                        dirty.len(),
                        s.area_sum_last(&dirty),
                        dirty.iter().map(|r| (r.x, r.y, r.w, r.h)).collect::<Vec<_>>()
                    );
                }
                s.frame += 1;
                scene::coalesce(damage, WIN_W, WIN_H)
            }
        };
        match self.presenter.present(&mut gfx.surface, &damage, |buf, stride| {
            if let Some((frame, rects, hist)) = &paint_overlay {
                overlay::paint(buf, stride, *frame, rects, hist);
            }
        }) {
            Ok(t) => {
                self.present_ms.add(t.present_ms);
                self.copy_ms.add(t.copy_ms);
            }
            Err(e) => eprintln!("present failed: {e}"),
        }
        self.rec.frame_end();
    }

    fn finish(&mut self, event_loop: &ActiveEventLoop) {
        self.rec.note("age_of_last_buffer", self.presenter.last_age);
        self.rec.note("present_ms_mean", format!("{:.3}", self.present_ms.mean()));
        self.rec.note("store_to_buffer_copy_ms_mean", format!("{:.3}", self.copy_ms.mean()));
        self.rec.note("frame_cpu_covers", "scaling of new tiles into the retained store + copy of damage to the softbuffer buffer + present_with_damage (X11 shm: XShmPutImage request only)");
        let produced = match &self.work {
            Work::Video(v) => {
                self.rec.note("scaler", v.mode.name());
                self.rec.note("threads", std::env::var("FLOOR_THREADS").unwrap_or("1".into()));
                self.rec.note("scale_ms_mean_per_tile_frame", format!("{:.3}", v.blit_ms.mean()));
                v.streams.produced()
            }
            Work::Idle(s) => {
                self.rec.note("draw_ms_mean_per_frame", format!("{:.3}", s.draw_ms.mean()));
                self.rec.note("mean_repainted_area_percent", format!("{:.2}", s.area_sum / s.draw_ms.n.max(1) as f64 * 100.0));
                self.rec.note("hit_dump_center", s.scene.hit_dump(900, 400));
                Vec::new()
            }
        };
        run::finish(&self.rec, &self.args, &produced);
        event_loop.exit();
    }
}

impl Idle {
    fn area_sum_last(&self, dirty: &[Rect]) -> f64 {
        dirty.iter().map(|r| (r.w * r.h) as f64).sum::<f64>() * 100.0 / (WIN_W * WIN_H) as f64
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_none() {
            self.init_gfx(event_loop);
            self.start = Instant::now();
            self.requested = true;
            self.gfx.as_ref().expect("gfx").window.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.finish(event_loop),
            WindowEvent::RedrawRequested => {
                self.redraw();
                if let Work::Idle(_) = self.work {
                    self.rec.set_phase(if self.start.elapsed() < STEP_EVERY * STEPS && self.args.debug_overlay { "churn" } else { "idle_after" });
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Work::Idle(s) = &mut self.work {
                    s.cursor = (position.x.max(0.0) as u32, position.y.max(0.0) as u32);
                    s.scene.hover(s.cursor.0, s.cursor.1);
                    if !s.scene.dirty.is_empty() {
                        self.requested = true;
                        self.gfx.as_ref().expect("gfx").window.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if let Work::Idle(s) = &self.work {
                    println!("{}", s.scene.hit_dump(s.cursor.0, s.cursor.1));
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(gfx) = &self.gfx else { return };
        let elapsed = self.start.elapsed();
        if elapsed >= self.args.duration {
            return self.finish(event_loop);
        }
        let end = self.start + self.args.duration;
        match &mut self.work {
            Work::Video(v) => {
                if (0..v.streams.handles.len()).any(|i| v.streams.handles[i].latest().0 != v.streams.last_seq[i]) {
                    self.requested = true;
                    gfx.window.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(2)));
            }
            Work::Idle(s) => {
                let mut wake = end;
                if self.args.debug_overlay && s.steps_done < STEPS {
                    let due = self.start + STEP_EVERY * (s.steps_done + 1);
                    if Instant::now() >= due {
                        script_step(&mut s.scene, s.steps_done);
                        s.steps_done += 1;
                        self.rec.set_phase("churn");
                        self.requested = true;
                        gfx.window.request_redraw();
                    }
                    wake = wake.min(self.start + STEP_EVERY * (s.steps_done + 1));
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(wake));
            }
        }
    }
}

fn screenshot(args: &Args, path: &std::path::Path) {
    let mut p = Presenter::new(WIN_W, WIN_H);
    match args.scenario {
        Scenario::Video => {
            let ring = spike_common::FrameRing::generate(args.width, args.height);
            let mode = Mode::from_env();
            for (i, rect) in layout::tiles(args.streams, WIN_W, WIN_H).into_iter().enumerate() {
                let mut s = TileScaler::new(rect, mode, 1, args.width);
                s.scale(&ring.frames[i % ring.frames.len()], args.width, args.height);
                s.blit_to(&mut p.store, WIN_W);
            }
        }
        _ => {
            let mut scene = Scene::demo(WIN_W, WIN_H);
            let mut last = Vec::new();
            for n in 0..=if args.debug_overlay { 6 } else { 0 } {
                if n > 0 {
                    script_step(&mut scene, n - 1);
                }
                last = scene.take_damage(WIN_W, WIN_H);
                for r in &last {
                    scene.repaint(*r, &mut p.store, WIN_W);
                }
            }
            if args.debug_overlay {
                overlay::paint(&mut p.store, WIN_W, 6, &last, &[0.4, 0.7, 0.2, 1.3, 0.5, 0.9]);
            }
            print!("{}", scene.hit_dump(900, 400));
        }
    }
    png_out::write_rgba(path, WIN_W, WIN_H, &present::xrgb_to_rgba(&p.store)).expect("png");
    eprintln!("wrote {}", path.display());
}

fn main() {
    let args = run::parse_args();
    if args.backend == Backend::Gpu {
        eprintln!("floor-cpu has no GPU backend; use spike-floor");
        std::process::exit(3);
    }
    if !matches!(args.scenario, Scenario::Video | Scenario::Idle) {
        run::unsupported(&format!("scenario {}", run::scenario_name(args.scenario)));
    }
    if let Some(path) = &args.screenshot {
        return screenshot(&args, path);
    }
    let threads: usize = std::env::var("FLOOR_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    rayon::ThreadPoolBuilder::new().num_threads(threads).build_global().expect("rayon pool");
    let bands: usize = std::env::var("FLOOR_BANDS").ok().and_then(|v| v.parse().ok()).unwrap_or(threads);
    let mut rec = Recorder::new("floor", run::scenario_name(args.scenario));
    rec.note("backend", "cpu: winit + softbuffer (X11 shm) + own scaling / tiny-skia");
    let work = if args.scenario == Scenario::Video {
        let mode = Mode::from_env();
        let streams = Streams::new(&args);
        let scalers = layout::tiles(args.streams, WIN_W, WIN_H).into_iter().map(|r| TileScaler::new(r, mode, bands, args.width)).collect();
        rec.note("variant", format!("cpu-{}-t{threads}-b{bands}", mode.name()));
        Work::Video(Video { streams, scalers, mode, blit_ms: Mean::new() })
    } else {
        rec.note("variant", if args.debug_overlay { "damage-demo-overlay" } else { "damage-demo" });
        Work::Idle(Idle { scene: Scene::demo(WIN_W, WIN_H), frame: 0, draw_hist: Vec::new(), prev_overlay: Vec::new(), steps_done: 0, cursor: (0, 0), area_sum: 0.0, draw_ms: Mean::new() })
    };
    let mut app = App {
        args,
        work,
        rec,
        presenter: Presenter::new(WIN_W, WIN_H),
        gfx: None,
        start: Instant::now(),
        requested: false,
        present_ms: Mean::new(),
        copy_ms: Mean::new(),
    };
    EventLoop::new().expect("event loop").run_app(&mut app).expect("run");
}
