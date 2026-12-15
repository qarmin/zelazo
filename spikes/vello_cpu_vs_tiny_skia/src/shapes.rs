use std::collections::HashMap;

use skrifa::{
    FontRef, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
};

pub const WIDTH: u16 = 640;
pub const HEIGHT: u16 = 400;
const KAPPA: f32 = 0.552_284_8;
const FONT: &[u8] = include_bytes!("../../../crates/zelazo-text/fonts/NotoSans-Regular.ttf");
const SAMPLE: &str = "The quick brown fox jumps over the lazy dog 0123456789";

#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }
}

pub fn rrect(rect: Rect, radius: f32) -> Vec<Cmd> {
    let r = radius.min(rect.w / 2.0).min(rect.h / 2.0);
    let k = r * KAPPA;
    let (x0, y0, x1, y1) = (rect.x, rect.y, rect.x + rect.w, rect.y + rect.h);
    vec![
        Cmd::Move(x0 + r, y0),
        Cmd::Line(x1 - r, y0),
        Cmd::Cubic(x1 - r + k, y0, x1, y0 + r - k, x1, y0 + r),
        Cmd::Line(x1, y1 - r),
        Cmd::Cubic(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1),
        Cmd::Line(x0 + r, y1),
        Cmd::Cubic(x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r),
        Cmd::Line(x0, y0 + r),
        Cmd::Cubic(x0, y0 + r - k, x0 + r - k, y0, x0 + r, y0),
        Cmd::Close,
    ]
}

pub fn ring(rect: Rect, radius: f32, border: f32) -> Vec<Cmd> {
    let mut path = rrect(rect, radius);
    let inner = Rect {
        x: rect.x + border,
        y: rect.y + border,
        w: rect.w - 2.0 * border,
        h: rect.h - 2.0 * border,
    };
    path.extend(rrect(inner, (radius - border).max(0.0)));
    path
}

pub fn inset_centerline(rect: Rect, radius: f32, border: f32) -> Vec<Cmd> {
    let half = border / 2.0;
    let line = Rect {
        x: rect.x + half,
        y: rect.y + half,
        w: rect.w - border,
        h: rect.h - border,
    };
    rrect(line, (radius - half).max(0.0))
}

pub fn cell(col: u16, row: u16) -> Rect {
    let jitter = |n: u16, m: f32| (n as f32 * 0.37 + m).fract();
    Rect {
        x: f32::from(col) * 64.0 + 3.3 + jitter(col + row, 0.1) * 2.0,
        y: f32::from(row) * 64.0 + 2.7 + jitter(row * 3 + col, 0.5) * 2.0,
        w: 52.4,
        h: 41.6,
    }
}

pub const COLS: u16 = 10;
pub const ROWS: u16 = 6;

pub fn cells() -> Vec<Rect> {
    (0..ROWS)
        .flat_map(|row| (0..COLS).map(move |col| cell(col, row)))
        .collect()
}

pub fn color(index: usize, alpha: u8) -> [u8; 4] {
    const PALETTE: [[u8; 3]; 6] = [
        [220, 60, 50],
        [40, 120, 200],
        [60, 170, 90],
        [230, 170, 30],
        [140, 80, 190],
        [30, 30, 30],
    ];
    let [r, g, b] = PALETTE[index % PALETTE.len()];
    [r, g, b, alpha]
}

struct Pen(Vec<Cmd>);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push(Cmd::Move(x, -y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push(Cmd::Line(x, -y));
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.push(Cmd::Quad(cx0, -cy0, x, -y));
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.push(Cmd::Cubic(cx0, -cy0, cx1, -cy1, x, -y));
    }
    fn close(&mut self) {
        self.0.push(Cmd::Close);
    }
}

pub struct PlacedGlyph {
    pub id: u32,
    pub x: f32,
    pub y: f32,
}

pub struct Text {
    pub outlines: HashMap<u32, Vec<Cmd>>,
    pub glyphs: Vec<PlacedGlyph>,
}

pub fn layout_text(size: f32, line_height: f32, lines: u16, left: f32, top: f32) -> Text {
    let font = FontRef::new(FONT).expect("bundled font parses");
    let charmap = font.charmap();
    let metrics = font.glyph_metrics(Size::new(size), LocationRef::default());
    let outlines_source = font.outline_glyphs();
    let mut outlines = HashMap::new();
    let mut glyphs = Vec::new();
    for line in 0..lines {
        let mut x = left;
        let y = top + f32::from(line) * line_height;
        for ch in SAMPLE.chars() {
            let Some(id) = charmap.map(ch) else { continue };
            let advance = metrics.advance_width(id).unwrap_or(0.0);
            if let Some(outline) = outlines_source.get(id) {
                let mut pen = Pen(Vec::new());
                if outline
                    .draw(
                        DrawSettings::unhinted(Size::new(size), LocationRef::default()),
                        &mut pen,
                    )
                    .is_ok()
                    && !pen.0.is_empty()
                {
                    outlines.entry(id.to_u32()).or_insert(pen.0);
                    glyphs.push(PlacedGlyph { id: id.to_u32(), x, y });
                }
            }
            x += advance;
        }
    }
    Text { outlines, glyphs }
}

pub fn small_text() -> Text {
    layout_text(13.0, 17.0, 22, 6.5, 16.0)
}

pub fn large_text() -> Text {
    layout_text(64.0, 90.0, 4, 8.25, 70.0)
}

pub struct Rgba {
    pub width: u16,
    pub height: u16,
    pub data: Vec<u8>,
}

pub fn test_image() -> Rgba {
    let (width, height) = (64u16, 64u16);
    let mut data = Vec::with_capacity(usize::from(width) * usize::from(height) * 4);
    for y in 0..height {
        for x in 0..width {
            let checker = ((x / 8 + y / 8) % 2) as u8;
            let a = 255 - (x * 2).min(120) as u8 * checker / 2;
            let px = [(x * 4) as u8, (y * 4) as u8, 128 + 100 * checker, a];
            data.extend(premultiply(px));
        }
    }
    Rgba { width, height, data }
}

fn premultiply([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let mul = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
    [mul(r), mul(g), mul(b), a]
}

pub fn soft_mask_pixels() -> Vec<u8> {
    let (w, h) = (f32::from(WIDTH), f32::from(HEIGHT));
    let mut data = Vec::with_capacity(usize::from(WIDTH) * usize::from(HEIGHT));
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let dx = (f32::from(x) - w / 2.0) / (w / 2.0);
            let dy = (f32::from(y) - h / 2.0) / (h / 2.0);
            let d = (dx * dx + dy * dy).sqrt();
            data.push(((1.3 - d).clamp(0.0, 1.0) * 255.0) as u8);
        }
    }
    data
}

pub const DAMAGE: Rect = Rect {
    x: 196.0,
    y: 100.0,
    w: 96.0,
    h: 48.0,
};
