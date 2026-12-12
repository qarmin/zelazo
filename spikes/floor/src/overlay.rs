use crate::layout::Rect;

pub const HUD: Rect = Rect { x: 1332, y: 6, w: 262, h: 60 };
const GLYPHS: [[u8; 5]; 11] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
    [0, 0, 0, 0, 2],
];

fn blend(dst: &mut u32, rgb: u32, alpha: u32) {
    let mix = |s: u32, d: u32| (s * alpha + d * (255 - alpha)) / 255;
    let (r, g, b) = (mix(rgb >> 16 & 255, *dst >> 16 & 255), mix(rgb >> 8 & 255, *dst >> 8 & 255), mix(rgb & 255, *dst & 255));
    *dst = r << 16 | g << 8 | b;
}

pub fn fill(buf: &mut [u32], stride: u32, r: Rect, rgb: u32, alpha: u32) {
    for y in r.y..r.bottom() {
        let row = y as usize * stride as usize;
        for p in &mut buf[row + r.x as usize..row + r.right() as usize] {
            blend(p, rgb, alpha);
        }
    }
}

fn border(buf: &mut [u32], stride: u32, r: Rect, rgb: u32) {
    let t = 2.min(r.w / 2).min(r.h / 2);
    for edge in [Rect::new(r.x, r.y, r.w, t), Rect::new(r.x, r.bottom() - t, r.w, t), Rect::new(r.x, r.y, t, r.h), Rect::new(r.right() - t, r.y, t, r.h)] {
        fill(buf, stride, edge, rgb, 255);
    }
}

fn hue(frame: u64) -> u32 {
    const PALETTE: [u32; 6] = [0xff3b30, 0xff9500, 0xffd60a, 0x30d158, 0x0a84ff, 0xbf5af2];
    PALETTE[frame as usize % PALETTE.len()]
}

fn number(buf: &mut [u32], stride: u32, x: u32, y: u32, text: &str) {
    for (i, c) in text.chars().enumerate() {
        let g = GLYPHS[c.to_digit(10).map_or(10, |d| d as usize)];
        for (row, bits) in g.iter().enumerate() {
            for col in 0..3 {
                if bits >> (2 - col) & 1 == 1 {
                    fill(buf, stride, Rect::new(x + (i as u32 * 4 + col) * 3, y + row as u32 * 3, 3, 3), 0xffffff, 255);
                }
            }
        }
    }
}

/// Tints every repainted rect with a per-frame colour and draws the HUD: draw ms, rect count, and a bar per recent frame.
pub fn paint(buf: &mut [u32], stride: u32, frame: u64, repainted: &[Rect], draw_ms: &[f64]) {
    let c = hue(frame);
    for r in repainted {
        fill(buf, stride, *r, c, 70);
        border(buf, stride, *r, c);
    }
    fill(buf, stride, HUD, 0x000000, 210);
    let last = draw_ms.last().copied().unwrap_or(0.0);
    number(buf, stride, HUD.x + 6, HUD.y + 4, &format!("{:.2}", last.min(99.99)));
    number(buf, stride, HUD.x + 150, HUD.y + 4, &repainted.len().min(99).to_string());
    for (i, ms) in draw_ms.iter().rev().take(60).enumerate() {
        let bar = ((ms * 6.0) as u32).clamp(1, 36);
        let color = if *ms > 4.0 { 0xff5030 } else { 0x40d060 };
        fill(buf, stride, Rect::new(HUD.right() - 4 - (i as u32 + 1) * 4, HUD.bottom() - 2 - bar, 3, bar), color, 255);
    }
}
