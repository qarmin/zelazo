mod editor;
mod idle;
mod list;
mod overlay;
mod screenshot;
mod ui_scene;
mod video;
mod widgets;
#[cfg(feature = "extra")]
mod widgets_extra;

use eframe::egui;
use spike_common::{Args, Backend, Recorder, Scenario};
use std::time::{Duration, Instant};

pub struct Cx<'a> {
    pub rec: &'a mut Recorder,
    pub args: &'a Args,
    pub t: f64,
    pub done: bool,
    pub wgpu: Option<&'a eframe::egui_wgpu::RenderState>,
}

pub trait Scene {
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Cx);
    fn inject(&mut self, _raw: &mut egui::RawInput, _args: &Args) {}
    fn produced(&self) -> Vec<u64> {
        Vec::new()
    }
}

struct Shell {
    args: Args,
    rec: Recorder,
    scene: Box<dyn Scene>,
    overlay: overlay::Overlay,
    shot: screenshot::Shot,
    start: Instant,
    closing: bool,
    last_flush: Instant,
    full_frame_ms: Vec<f32>,
}

impl Shell {
    fn write(&mut self) {
        let mut v = self.full_frame_ms.clone();
        if !v.is_empty() {
            v.sort_by(f32::total_cmp);
            let mean = v.iter().sum::<f32>() / v.len() as f32;
            self.rec.note("eframe_full_frame_cpu_ms", format!("mean {mean:.2} p95 {:.2} max {:.2} (frame.info().cpu_usage: run+tessellate+paint submit, excl. present wait; n={})", v[(v.len() - 1) * 95 / 100], v[v.len() - 1], v.len()));
        }
        if let Some(out) = &self.args.out {
            if let Err(e) = self.rec.write(out, &self.scene.produced()) {
                eprintln!("cannot write {}: {e}", out.display());
            }
        }
    }
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let begin = Instant::now();
        if let Some(c) = frame.info().cpu_usage {
            self.full_frame_ms.push(c * 1e3);
            self.overlay.full_frame_ms = c * 1e3;
        }
        self.rec.frame_begin();
        let ctx = ui.ctx().clone();
        let t = self.start.elapsed().as_secs_f64();
        let mut cx = Cx { rec: &mut self.rec, args: &self.args, t, done: false, wgpu: frame.wgpu_render_state() };
        self.scene.ui(ui, &mut cx);
        let mut done = cx.done;
        if self.args.debug_overlay {
            self.overlay.show(&ctx, self.rec.frames());
        }
        done |= self.shot.update(&ctx, &self.args, t);
        self.rec.frame_end();
        self.overlay.push_sample(begin.elapsed().as_secs_f64() * 1e3);

        if !self.closing && done {
            self.closing = true;
        }
        if !self.closing {
            ctx.request_repaint_after(Duration::from_secs_f64((self.args.duration.as_secs_f64() - t).max(0.0)) + Duration::from_millis(5));
        }
        if self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.last_flush.elapsed() > Duration::from_secs(1) {
            self.last_flush = Instant::now();
            self.write();
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.scene.inject(raw_input, &self.args);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.write();
    }
}

fn main() {
    let args = match Args::from_env() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if args.backend == Backend::Cpu && std::env::var_os("SPIKE_EGUI_SOFT").is_none() {
        eprintln!("egui has no CPU rasterizer of its own (eframe needs wgpu or glow); --backend cpu is unsupported");
        std::process::exit(3);
    }
    let glow = std::env::var("SPIKE_EGUI_RENDERER").is_ok_and(|v| v == "glow");
    let mut rec = Recorder::new("egui", scenario_name(args.scenario));
    rec.note("backend", if glow { "eframe glow (OpenGL)" } else { "eframe wgpu (Vulkan, adapter chosen by wgpu)" });
    rec.note("frame_cpu_covers", "App::ui() only (egui pass: layout+widgets+overlay); excludes tessellation, GPU submit and swap");
    let scene: Box<dyn Scene> = match args.scenario {
        Scenario::Idle => Box::new(idle::Idle::default()),
        Scenario::Video => Box::new(video::Video::new(&args)),
        Scenario::List => Box::new(list::List::new(&args)),
        Scenario::Editor => Box::new(editor::EditorScene::new(&args)),
        Scenario::Widgets => Box::new(widgets::Widgets::default()),
        Scenario::Ui => Box::new(ui_scene::UiScene::new(args.count)),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1600.0, 900.0]).with_resizable(false).with_clamp_size_to_monitor_size(false).with_title("spike-egui"),
        renderer: if glow { eframe::Renderer::Glow } else { eframe::Renderer::Wgpu },
        ..Default::default()
    };
    let shell = Shell {
        args,
        rec,
        scene,
        overlay: overlay::Overlay::default(),
        shot: screenshot::Shot::default(),
        start: Instant::now(),
        closing: false,
        last_flush: Instant::now(),
        full_frame_ms: Vec::new(),
    };
    let result = eframe::run_native(
        "spike-egui",
        options,
        Box::new(|cc| {
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            #[cfg(debug_assertions)]
            if std::env::var_os("SPIKE_EGUI_DEBUG_OPTS").is_some() {
                cc.egui_ctx.global_style_mut(|s| {
                    s.debug.show_widget_hits = true;
                    s.debug.show_expand_width = true;
                    s.debug.show_expand_height = true;
                    s.debug.show_interactive_widgets = true;
                });
            }
            #[cfg(feature = "hot")]
            {
                dioxus_devtools::connect_subsecond();
                let ctx = cc.egui_ctx.clone();
                subsecond::register_handler(std::sync::Arc::new(move || ctx.request_repaint()));
            }
            Ok(Box::new(shell))
        }),
    );
    if let Err(e) = result {
        eprintln!("eframe error: {e}");
        std::process::exit(1);
    }
}

fn scenario_name(s: Scenario) -> &'static str {
    match s {
        Scenario::Idle => "idle",
        Scenario::Video => "video",
        Scenario::List => "list",
        Scenario::Editor => "editor",
        Scenario::Widgets => "widgets",
        Scenario::Ui => "ui",
    }
}
