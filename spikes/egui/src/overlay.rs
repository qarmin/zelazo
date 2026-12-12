use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use std::collections::VecDeque;

const HISTORY: usize = 150;

#[derive(Default)]
pub struct Overlay {
    samples: VecDeque<f32>,
    last_frame_nr: u64,
    interval_ms: VecDeque<f32>,
    last_time: f64,
    pub full_frame_ms: f32,
    open_inspection: bool,
    open_memory: bool,
    open_textures: bool,
}

impl Overlay {
    pub fn push_sample(&mut self, ms: f64) {
        if self.samples.len() == HISTORY {
            self.samples.pop_front();
        }
        self.samples.push_back(ms as f32);
    }

    pub fn show(&mut self, ctx: &egui::Context, _frames: usize) {
        let now = ctx.input(|i| i.time);
        if self.last_frame_nr != ctx.cumulative_frame_nr() {
            self.last_frame_nr = ctx.cumulative_frame_nr();
            if self.interval_ms.len() == HISTORY {
                self.interval_ms.pop_front();
            }
            self.interval_ms.push_back(((now - self.last_time) * 1e3) as f32);
            self.last_time = now;
        }
        let layers: Vec<_> = ctx.memory(|m| m.layer_ids().collect());
        let shapes: Vec<_> = ctx.graphics(|g| layers.iter().filter_map(|l| g.get(*l)).flat_map(|p| p.all_entries().cloned().collect::<Vec<_>>()).collect());
        let n_shapes = shapes.len();
        let prims = ctx.tessellate(shapes, ctx.pixels_per_point());
        let (mut verts, mut idx, mut callbacks) = (0, 0, 0);
        for p in &prims {
            match &p.primitive {
                egui::epaint::Primitive::Mesh(m) => {
                    verts += m.vertices.len();
                    idx += m.indices.len();
                }
                egui::epaint::Primitive::Callback(_) => callbacks += 1,
            }
        }
        let causes = ctx.repaint_causes();
        #[cfg(debug_assertions)]
        let mut debug = ctx.global_style().debug;
        egui::Window::new("debug").anchor(egui::Align2::RIGHT_TOP, [-8.0, 8.0]).resizable(false).show(ctx, |ui| {
            let mean = |v: &VecDeque<f32>| v.iter().sum::<f32>() / v.len().max(1) as f32;
            let max = |v: &VecDeque<f32>| v.iter().copied().fold(0.0, f32::max);
            ui.monospace(format!("ui ms   avg {:.2} max {:.2}", mean(&self.samples), max(&self.samples)));
            ui.monospace(format!("prev frame total cpu {:.2} ms (run+tess+paint)", self.full_frame_ms));
            ui.monospace(format!("interval avg {:.1} ms ({:.0} fps)", mean(&self.interval_ms), 1e3 / mean(&self.interval_ms).max(0.001)));
            ui.monospace(format!("frame {} pass {}", ctx.cumulative_frame_nr(), ctx.cumulative_pass_nr()));
            ui.monospace(format!("shapes {n_shapes} draw calls {} (callbacks {callbacks})", prims.len()));
            ui.monospace(format!("vertices {verts} indices {idx}"));
            if let Some(c) = causes.first() {
                ui.monospace(format!("repaint: {}:{} {}", c.file.rsplit('/').next().unwrap_or(c.file), c.line, c.reason));
            }
            graph(ui, &self.samples, "ui ms");
            ui.horizontal(|ui| {
                ui.toggle_value(&mut self.open_inspection, "inspection");
                ui.toggle_value(&mut self.open_memory, "memory");
                ui.toggle_value(&mut self.open_textures, "textures");
            });
            #[cfg(debug_assertions)]
            {
            ui.checkbox(&mut debug.show_widget_hits, "show_widget_hits");
            ui.checkbox(&mut debug.show_interactive_widgets, "show_interactive_widgets");
            ui.checkbox(&mut debug.show_expand_width, "show_expand_width");
            ui.checkbox(&mut debug.show_expand_height, "show_expand_height");
            ui.checkbox(&mut debug.show_unaligned, "show_unaligned");
            ui.checkbox(&mut debug.debug_on_hover, "debug_on_hover");
            }
            #[cfg(not(debug_assertions))]
            ui.label("egui debug options: debug builds only");
        });
        egui::Window::new("egui inspection").open(&mut self.open_inspection).show(ctx, |ui| ctx.inspection_ui(ui));
        egui::Window::new("egui memory").open(&mut self.open_memory).show(ctx, |ui| ctx.memory_ui(ui));
        egui::Window::new("egui textures").open(&mut self.open_textures).show(ctx, |ui| ctx.texture_ui(ui));
        #[cfg(debug_assertions)]
        ctx.global_style_mut(|s| s.debug = debug);
    }
}

fn graph(ui: &mut egui::Ui, samples: &VecDeque<f32>, _label: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(300.0, 60.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.0, Color32::from_black_alpha(160));
    let top = samples.iter().copied().fold(16.0, f32::max);
    let pts: Vec<Pos2> = samples
        .iter()
        .enumerate()
        .map(|(i, v)| Pos2::new(rect.left() + rect.width() * i as f32 / HISTORY as f32, rect.bottom() - rect.height() * (v / top).min(1.0)))
        .collect();
    ui.painter().add(egui::Shape::line(pts, Stroke::new(1.0, Color32::LIGHT_GREEN)));
    let y16 = rect.bottom() - rect.height() * 16.0 / top;
    ui.painter().hline(Rect::from_min_size(rect.min, rect.size()).x_range(), y16, Stroke::new(1.0, Color32::from_rgb(200, 60, 60)));
}
