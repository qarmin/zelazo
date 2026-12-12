//! CPU-only egui: egui::Context -> tessellate -> hdrshot-egui-backend (port of egui_software_backend) into a pixel buffer, no GPU, no window.
use egui::{Color32, ColorImage, Context, RawInput, Rect, TextureOptions, pos2, vec2};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use spike_common::frames::FrameRing;
use std::time::Instant;

const W: usize = 1600;
const H: usize = 900;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let video = args.get(1).is_some_and(|a| a == "video");
    let streams: usize = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(1);
    let (rw, rh) = if args.get(3).is_some_and(|a| a == "4k") { (3840, 2160) } else { (1920, 1080) };
    let ctx = Context::default();
    let ring = FrameRing::generate(rw as u32, rh as u32);
    let mut tex: Vec<Option<egui::TextureHandle>> = (0..streams).map(|_| None).collect();
    let mut render = EguiSoftwareRender::new(ColorFieldOrder::Rgba);
    let mut buf = vec![[0u8; 4]; W * H];
    let mut state = (true, 30.0f32, String::from("hello"));
    let mut t_run = Vec::new();
    let mut t_tess = Vec::new();
    let mut t_rast = Vec::new();
    let frames = if video { 40 } else { 120 };
    for n in 0..frames {
        let mut input = RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(W as f32, H as f32))), time: Some(n as f64 / 30.0), ..Default::default() };
        input.viewport_id = egui::ViewportId::ROOT;
        let t0 = Instant::now();
        let out = ctx.run_ui(input, |ui| {
            if video {
                let cols = (streams as f64).sqrt().ceil() as usize;
                let rows = streams.div_ceil(cols);
                let (cw, ch) = (W as f32 / cols as f32, H as f32 / rows as f32);
                for i in 0..streams {
                    let img = ColorImage::from_rgba_unmultiplied([rw, rh], &ring.frames[(n + i) % 8]);
                    let h = tex[i].get_or_insert_with(|| ctx.load_texture(format!("v{i}"), img.clone(), TextureOptions::LINEAR));
                    h.set(img, TextureOptions::LINEAR);
                    let cell = Rect::from_min_size(pos2((i % cols) as f32 * cw, (i / cols) as f32 * ch), vec2(cw, ch));
                    ui.painter().image(h.id(), cell, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
            } else {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.heading("software rasterised egui");
                    ui.checkbox(&mut state.0, "checkbox");
                    ui.add(egui::Slider::new(&mut state.1, 0.0..=100.0));
                    ui.text_edit_singleline(&mut state.2);
                    ui.add(egui::ProgressBar::new(0.4).text("40%"));
                    for i in 0..20 {
                        ui.horizontal(|ui| {
                            let _ = ui.button(format!("button {i}"));
                            ui.label(format!("row {i} some text"));
                        });
                    }
                });
            }
        });
        let t1 = Instant::now();
        let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        let t2 = Instant::now();
        let mut bref = BufferMutRef::new(&mut buf, W, H);
        render.render(&mut bref, &prims, &out.textures_delta, out.pixels_per_point);
        let t3 = Instant::now();
        t_run.push((t1 - t0).as_secs_f64() * 1e3);
        t_tess.push((t2 - t1).as_secs_f64() * 1e3);
        t_rast.push((t3 - t2).as_secs_f64() * 1e3);
    }
    let mean = |v: &[f64]| v[10..].iter().sum::<f64>() / (v.len() - 10) as f64;
    println!("video={video} streams={streams} {rw}x{rh} frames={frames} (first 10 skipped) run_ui {:.2} ms, tessellate {:.2} ms, rasterize {:.2} ms; first rasterize {:.1} ms", mean(&t_run), mean(&t_tess), mean(&t_rast), t_rast[0]);
    let bytes: Vec<u8> = buf.iter().flatten().copied().collect();
    image::RgbaImage::from_raw(W as u32, H as u32, bytes).unwrap().save(format!("../../../results/egui-soft{}.png", if video { "-video" } else { "" })).unwrap();
    let _ = Color32::BLACK;
}
