use crate::harness::Harness;
use gpui::{AnyView, App, Context, IntoElement, ObjectFit, Render, RenderImage, Window, div, img, prelude::*, px, rgb};
use image::{Frame, RgbaImage};
use std::sync::Arc;
use std::time::Instant;

struct Tile {
    seq: u64,
    image: Option<Arc<RenderImage>>,
    shown: u64,
}

pub struct Video {
    h: Harness,
    tiles: Vec<Tile>,
    started: Instant,
}

pub fn build(h: &Harness, _w: &mut Window, cx: &mut App) -> AnyView {
    let tiles = h.streams.iter().map(|_| Tile { seq: 0, image: None, shown: 0 }).collect();
    cx.new(|_| Video { h: h.clone(), tiles, started: Instant::now() }).into()
}

fn to_render_image(rgba: &[u8], w: u32, h: u32) -> Arc<RenderImage> {
    let mut bgra = rgba.to_vec();
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let buf = RgbaImage::from_raw(w, h, bgra).expect("frame size");
    Arc::new(RenderImage::new([Frame::new(buf)]))
}

impl Render for Video {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.h.begin("video");
        let (w, h) = (self.h.args.width, self.h.args.height);
        for (i, (tile, stream)) in self.tiles.iter_mut().zip(self.h.streams.iter()).enumerate() {
            let (seq, pixels) = stream.latest();
            if seq != tile.seq {
                tile.seq = seq;
                let new = to_render_image(&pixels, w, h);
                if let Some(old) = tile.image.replace(new) {
                    let _ = window.drop_image(old);
                }
                tile.shown += 1;
                self.h.rec.borrow_mut().presented(i);
            }
        }
        let n = self.tiles.len().max(1);
        let cols = (n as f64).sqrt().ceil() as usize;
        let rows = n.div_ceil(cols);
        let secs = self.started.elapsed().as_secs_f64().max(0.001);
        let mut grid = div().size_full().flex().flex_col().bg(rgb(0x101010));
        for r in 0..rows {
            let mut row = div().flex().flex_row().flex_1().min_h_0();
            for c in 0..cols {
                let i = r * cols + c;
                let mut tile = div().relative().flex_1().min_w_0().overflow_hidden();
                if let Some(t) = self.tiles.get(i) {
                    if let Some(image) = &t.image {
                        tile = tile.child(img(image.clone()).size_full().object_fit(ObjectFit::Fill));
                    }
                    tile = tile.child(
                        div()
                            .absolute()
                            .top(px(4.0))
                            .left(px(4.0))
                            .px_2()
                            .bg(rgb(0x000000))
                            .text_color(rgb(0x00ff00))
                            .child(format!("#{i} {:.1} fps", t.shown as f64 / secs)),
                    );
                }
                row = row.child(tile);
            }
            grid = grid.child(row);
        }
        window.request_animation_frame();
        grid.children(self.h.debug_overlay(window)).child(self.h.end_marker())
    }
}
