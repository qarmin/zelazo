use crate::layout::Rect;
use tiny_skia::{Paint, PathBuilder, Pixmap, Transform};

pub struct Node {
    pub name: String,
    pub rect: Rect,
    pub color: [u8; 4],
    pub radius: f32,
    pub visible: bool,
}

/// Retained scene in z-order (last = topmost) plus the damage accumulated since the last repaint.
pub struct Scene {
    pub nodes: Vec<Node>,
    pub dirty: Vec<Rect>,
    pub hovered: Option<usize>,
}

const BG: [u8; 4] = [0x20, 0x23, 0x2a, 255];

impl Scene {
    pub fn demo(w: u32, h: u32) -> Self {
        let mut nodes = Vec::new();
        let mut add = |name: &str, r: (u32, u32, u32, u32), color: [u8; 4], radius: f32| {
            nodes.push(Node { name: name.into(), rect: Rect::new(r.0, r.1, r.2, r.3), color, radius, visible: true });
        };
        add("window-bg", (0, 0, w, h), BG, 0.0);
        add("sidebar", (0, 0, 260, h), [0x2b, 0x2f, 0x38, 255], 0.0);
        add("toolbar", (260, 0, w - 260, 64), [0x35, 0x3a, 0x45, 255], 0.0);
        for i in 0..6 {
            add(&format!("nav-{i}"), (16, 80 + i * 56, 228, 44), [0x3d, 0x44, 0x52, 255], 8.0);
        }
        add("panel-a", (290, 90, 620, 380), [0x2f, 0x34, 0x3e, 255], 12.0);
        add("panel-b", (940, 90, 620, 380), [0x2f, 0x34, 0x3e, 255], 12.0);
        add("panel-c", (290, 500, 1270, 380), [0x2f, 0x34, 0x3e, 255], 12.0);
        add("btn-ok", (320, 120, 120, 40), [0x2d, 0x7d, 0x46, 255], 8.0);
        add("btn-cancel", (456, 120, 120, 40), [0x8a, 0x3b, 0x3b, 255], 8.0);
        add("checkbox", (320, 190, 28, 28), [0x4a, 0x90, 0xd9, 255], 6.0);
        add("slider-track", (320, 260, 500, 8), [0x55, 0x5c, 0x6b, 255], 4.0);
        add("slider-thumb", (520, 250, 28, 28), [0x4a, 0x90, 0xd9, 255], 14.0);
        add("progress-track", (970, 120, 560, 18), [0x3d, 0x44, 0x52, 255], 9.0);
        add("progress-fill", (970, 120, 40, 18), [0x4a, 0x90, 0xd9, 255], 9.0);
        add("text-input", (970, 170, 400, 40), [0x1b, 0x1d, 0x23, 255], 6.0);
        for i in 0..4 {
            add(&format!("list-row-{i}"), (320, 530 + i * 60, 1210, 48), [0x38, 0x40, 0x50, 255], 6.0);
        }
        add("dialog", (700, 300, 420, 260), [0x44, 0x4b, 0x5a, 255], 14.0);
        add("dialog-ok", (980, 500, 100, 36), [0x2d, 0x7d, 0x46, 255], 8.0);
        add("tooltip", (760, 380, 200, 60), [0xf0, 0xe0, 0x90, 235], 8.0);
        nodes.last_mut().expect("tooltip").visible = false;
        let full = Rect::new(0, 0, w, h);
        Self { nodes, dirty: vec![full], hovered: None }
    }

    pub fn find(&self, name: &str) -> usize {
        self.nodes.iter().position(|n| n.name == name).unwrap_or_else(|| panic!("no node {name}"))
    }

    pub fn damage(&mut self, r: Rect) {
        self.dirty.push(r);
    }

    pub fn set_color(&mut self, i: usize, c: [u8; 4]) {
        if self.nodes[i].color != c {
            self.nodes[i].color = c;
            self.damage(self.nodes[i].rect);
        }
    }

    pub fn set_visible(&mut self, i: usize, v: bool) {
        self.nodes[i].visible = v;
        self.damage(self.nodes[i].rect);
    }

    pub fn move_to(&mut self, i: usize, x: u32, y: u32) {
        self.damage(self.nodes[i].rect);
        self.nodes[i].rect.x = x;
        self.nodes[i].rect.y = y;
        self.damage(self.nodes[i].rect);
    }

    pub fn resize_w(&mut self, i: usize, w: u32) {
        self.damage(self.nodes[i].rect);
        self.nodes[i].rect.w = w;
        self.damage(self.nodes[i].rect);
    }

    /// Nodes under the point, topmost first.
    pub fn hits(&self, x: u32, y: u32) -> Vec<usize> {
        (0..self.nodes.len()).rev().filter(|&i| self.nodes[i].visible && self.nodes[i].rect.contains(x, y)).collect()
    }

    pub fn hover(&mut self, x: u32, y: u32) {
        let top = self.hits(x, y).into_iter().find(|&i| i != 0);
        if top == self.hovered {
            return;
        }
        for (i, f) in [(self.hovered, -1i16), (top, 1)] {
            if let Some(i) = i {
                let c = &mut self.nodes[i].color;
                for ch in &mut c[..3] {
                    *ch = (*ch as i16 + 24 * f).clamp(0, 255) as u8;
                }
                self.damage(self.nodes[i].rect);
            }
        }
        self.hovered = top;
    }

    pub fn hit_dump(&self, x: u32, y: u32) -> String {
        let hits = self.hits(x, y);
        let mut s = format!("hit-test at ({x},{y}): {} nodes under the point, topmost first\n", hits.len());
        for (rank, &i) in hits.iter().enumerate() {
            let n = &self.nodes[i];
            let role = match rank {
                0 => "RECEIVES INPUT".to_string(),
                _ => format!("covered by {}", self.nodes[hits[0]].name),
            };
            s += &format!("  z={i:<2} {:<16} {:>4},{:>4} {:>4}x{:<4} {role}\n", n.name, n.rect.x, n.rect.y, n.rect.w, n.rect.h);
        }
        s
    }

    /// Merges intersecting damage rects until none intersect and drains them.
    pub fn take_damage(&mut self, w: u32, h: u32) -> Vec<Rect> {
        coalesce(std::mem::take(&mut self.dirty), w, h)
    }

    /// Paints `rect` of the scene into a pixmap local to that rect: clipping is the pixmap bounds, cost is proportional to the damaged area.
    pub fn paint(&self, rect: Rect) -> Pixmap {
        let mut pm = Pixmap::new(rect.w, rect.h).expect("non-empty damage");
        let t = Transform::from_translate(-(rect.x as f32), -(rect.y as f32));
        for n in self.nodes.iter().filter(|n| n.visible && n.rect.intersects(&rect)) {
            let mut paint = Paint::default();
            paint.set_color_rgba8(n.color[0], n.color[1], n.color[2], n.color[3]);
            paint.anti_alias = true;
            let r = n.rect;
            let path = rounded_rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, n.radius);
            pm.fill_path(&path, &paint, tiny_skia::FillRule::Winding, t, None);
        }
        pm
    }

    pub fn repaint(&self, rect: Rect, store: &mut [u32], stride: u32) {
        let pm = self.paint(rect);
        for (row, line) in pm.data().chunks_exact(rect.w as usize * 4).enumerate() {
            let o = (rect.y as usize + row) * stride as usize + rect.x as usize;
            for (dst, px) in store[o..o + rect.w as usize].iter_mut().zip(line.chunks_exact(4)) {
                *dst = (px[0] as u32) << 16 | (px[1] as u32) << 8 | px[2] as u32;
            }
        }
    }
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> tiny_skia::Path {
    let r = r.min(w / 2.0).min(h / 2.0);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish().expect("path")
}

pub fn coalesce(mut rects: Vec<Rect>, w: u32, h: u32) -> Vec<Rect> {
    rects.retain(|r| !r.clamp_to(w, h).is_empty());
    let mut i = 0;
    while i < rects.len() {
        let mut merged = false;
        for j in (i + 1..rects.len()).rev() {
            if rects[i].intersects(&rects[j]) {
                rects[i] = rects[i].union(&rects[j]);
                rects.swap_remove(j);
                merged = true;
            }
        }
        if !merged {
            i += 1;
        }
    }
    rects.into_iter().map(|r| r.clamp_to(w, h)).collect()
}
