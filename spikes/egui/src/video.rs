use crate::{Cx, Scene};
use eframe::egui::{self, Color32, ColorImage, Rect, TextureHandle, TextureId, TextureOptions, pos2, vec2};
use eframe::egui_wgpu::RenderState;
use eframe::wgpu;
use spike_common::frames::{FrameRing, StreamHandle};
use spike_common::Args;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
enum Upload {
    Set,
    SetNaive,
    Native,
}

enum Tex {
    Egui(TextureHandle),
    Native { texture: wgpu::Texture, id: TextureId },
}

struct Tile {
    stream: StreamHandle,
    seq: u64,
    shown: u64,
    tex: Option<Tex>,
}

pub struct Video {
    tiles: Vec<Tile>,
    ring: Arc<FrameRing>,
    upload: Upload,
    started: Option<f64>,
}

impl Video {
    pub fn new(args: &Args) -> Self {
        let ring = FrameRing::generate(args.width, args.height);
        let upload = match std::env::var("SPIKE_EGUI_VIDEO").as_deref() {
            Ok("native") => Upload::Native,
            Ok("naive") => Upload::SetNaive,
            _ => Upload::Set,
        };
        let tiles = (0..args.streams).map(|i| Tile { stream: StreamHandle::spawn(ring.clone(), args.fps, i), seq: 0, shown: 0, tex: None }).collect();
        Self { tiles, ring, upload, started: None }
    }
}

fn to_color_image(ring: &FrameRing, bytes: &[u8], naive: bool) -> ColorImage {
    let size = [ring.width as usize, ring.height as usize];
    if naive {
        ColorImage::from_rgba_unmultiplied(size, bytes)
    } else {
        let mut pixels = vec![Color32::BLACK; size[0] * size[1]];
        let dst: &mut [u8] = bytemuck_cast(&mut pixels);
        dst.copy_from_slice(bytes);
        ColorImage::new(size, pixels)
    }
}

fn bytemuck_cast(p: &mut [Color32]) -> &mut [u8] {
    // Color32 is repr(C) [u8; 4]
    unsafe { std::slice::from_raw_parts_mut(p.as_mut_ptr().cast::<u8>(), std::mem::size_of_val(p)) }
}

fn make_native(rs: &RenderState, w: u32, h: u32) -> Tex {
    let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("video"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let id = rs.renderer.write().register_native_texture(&rs.device, &view, wgpu::FilterMode::Linear);
    Tex::Native { texture, id }
}

impl Scene for Video {
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Cx) {
        let started = *self.started.get_or_insert(cx.t);
        cx.done = cx.t - started >= cx.args.duration.as_secs_f64();
        let ctx = ui.ctx().clone();
        let n = self.tiles.len();
        let cols = (n as f64).sqrt().ceil() as usize;
        let rows = n.div_ceil(cols);
        let full = ui.max_rect();
        let (cw, ch) = (full.width() / cols as f32, full.height() / rows as f32);
        let elapsed = (cx.t - started).max(0.001);
        let ring = self.ring.clone();
        let native_ok = cx.wgpu.is_some();
        cx.rec.note("upload_path", match (self.upload, native_ok) {
            (Upload::Native, true) => "persistent wgpu texture + queue.write_texture + register_native_texture (no ImageDelta)",
            (Upload::SetNaive, _) => "TextureHandle::set, ColorImage::from_rgba_unmultiplied (2 copies in app)",
            _ => "TextureHandle::set, one memcpy into Vec<Color32>; renderer re-uploads (wgpu: new GPU texture per full update)",
        });
        for (i, tile) in self.tiles.iter_mut().enumerate() {
            let cell = Rect::from_min_size(full.min + vec2((i % cols) as f32 * cw, (i / cols) as f32 * ch), vec2(cw, ch));
            let (seq, bytes) = tile.stream.latest();
            if seq != tile.seq || tile.tex.is_none() {
                tile.seq = seq;
                match (self.upload, cx.wgpu) {
                    (Upload::Native, Some(rs)) => {
                        let Some(Tex::Native { texture, .. }) = &tile.tex else {
                            tile.tex = Some(make_native(rs, ring.width, ring.height));
                            continue_upload(rs, tile, &ring, &bytes);
                            cx.rec.presented(i);
                            tile.shown += 1;
                            paint(ui, tile, cell, i, elapsed);
                            continue;
                        };
                        write(rs, texture, &ring, &bytes);
                    }
                    _ => {
                        let img = to_color_image(&ring, &bytes, self.upload == Upload::SetNaive);
                        match &mut tile.tex {
                            Some(Tex::Egui(h)) => h.set(img, TextureOptions::LINEAR),
                            _ => tile.tex = Some(Tex::Egui(ctx.load_texture(format!("stream{i}"), img, TextureOptions::LINEAR))),
                        }
                    }
                }
                cx.rec.presented(i);
                tile.shown += 1;
            }
            paint(ui, tile, cell, i, elapsed);
        }
        ctx.request_repaint_after(Duration::from_secs_f64(1.0 / (cx.args.fps as f64 * 3.0)));
    }

    fn produced(&self) -> Vec<u64> {
        self.tiles.iter().map(|t| t.stream.produced()).collect()
    }
}

fn continue_upload(rs: &RenderState, tile: &Tile, ring: &FrameRing, bytes: &[u8]) {
    if let Some(Tex::Native { texture, .. }) = &tile.tex {
        write(rs, texture, ring, bytes);
    }
}

fn write(rs: &RenderState, texture: &wgpu::Texture, ring: &FrameRing, bytes: &[u8]) {
    rs.queue.write_texture(
        texture.as_image_copy(),
        bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * ring.width), rows_per_image: Some(ring.height) },
        wgpu::Extent3d { width: ring.width, height: ring.height, depth_or_array_layers: 1 },
    );
}

fn paint(ui: &egui::Ui, tile: &Tile, cell: Rect, i: usize, elapsed: f64) {
    let id = match &tile.tex {
        Some(Tex::Egui(h)) => h.id(),
        Some(Tex::Native { id, .. }) => *id,
        None => return,
    };
    let rect = cell.shrink(2.0);
    let painter = ui.painter();
    painter.image(id, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    painter.text(rect.left_top() + vec2(6.0, 4.0), egui::Align2::LEFT_TOP, format!("#{i} {:.1} fps seq {}", tile.shown as f64 / elapsed, tile.seq), egui::FontId::monospace(16.0), Color32::YELLOW);
}
