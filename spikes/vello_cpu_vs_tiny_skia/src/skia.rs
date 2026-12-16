use std::collections::HashMap;

use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LinearGradient, Mask, MaskType, Paint, Path, PathBuilder,
    Pixmap, PixmapPaint, Point, RadialGradient, SpreadMode, Stroke, Transform,
};

use crate::{
    blur,
    prim::{
        Backend, Fixtures, IMAGE_SCALE, Prim, RADIUS, ROTATION_DEG, SHADOW_ALPHA, SHADOW_SIGMA, image_cells,
        shadow_boxes,
    },
    shapes::{Cmd, DAMAGE, HEIGHT, Rect, WIDTH, color, inset_centerline, ring, rrect},
};

pub struct Skia {
    fixtures: Fixtures,
    frame: Pixmap,
    glyph_paths: [HashMap<u32, Path>; 2],
    image: Pixmap,
    soft_mask: Mask,
}

pub fn path(commands: &[Cmd]) -> Path {
    let mut builder = PathBuilder::new();
    for command in commands {
        match *command {
            Cmd::Move(x, y) => builder.move_to(x, y),
            Cmd::Line(x, y) => builder.line_to(x, y),
            Cmd::Quad(a, b, x, y) => builder.quad_to(a, b, x, y),
            Cmd::Cubic(a, b, c, d, x, y) => builder.cubic_to(a, b, c, d, x, y),
            Cmd::Close => builder.close(),
        }
    }
    builder.finish().expect("test paths are valid")
}

fn solid([r, g, b, a]: [u8; 4]) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, a);
    paint.anti_alias = true;
    paint.force_hq_pipeline = true;
    paint
}

fn rect(r: Rect) -> tiny_skia::Rect {
    tiny_skia::Rect::from_xywh(r.x, r.y, r.w, r.h).expect("test rects are valid")
}

fn stops() -> Vec<GradientStop> {
    vec![
        GradientStop::new(0.0, Color::from_rgba8(220, 40, 40, 255)),
        GradientStop::new(0.5, Color::from_rgba8(240, 220, 60, 255)),
        GradientStop::new(1.0, Color::from_rgba8(40, 60, 220, 255)),
    ]
}

pub fn gradient_tiles() -> [Rect; 4] {
    [
        Rect {
            x: 6.0,
            y: 6.0,
            w: 308.0,
            h: 190.0,
        },
        Rect {
            x: 326.0,
            y: 6.0,
            w: 308.0,
            h: 190.0,
        },
        Rect {
            x: 6.0,
            y: 204.0,
            w: 308.0,
            h: 190.0,
        },
        Rect {
            x: 326.0,
            y: 204.0,
            w: 308.0,
            h: 190.0,
        },
    ]
}

impl Skia {
    pub fn new() -> Self {
        let fixtures = Fixtures::new();
        let build = |text: &crate::shapes::Text| text.outlines.iter().map(|(id, cmds)| (*id, path(cmds))).collect();
        let glyph_paths = [build(&fixtures.small), build(&fixtures.large)];
        let mut image = Pixmap::new(u32::from(fixtures.image.width), u32::from(fixtures.image.height)).expect("size");
        image.data_mut().copy_from_slice(&fixtures.image.data);
        let mut alpha = Pixmap::new(u32::from(WIDTH), u32::from(HEIGHT)).expect("size");
        for (pixel, a) in alpha.pixels_mut().iter_mut().zip(&fixtures.mask) {
            *pixel = tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, *a).expect("valid");
        }
        let soft_mask = Mask::from_pixmap(alpha.as_ref(), MaskType::Alpha);
        let frame = Pixmap::new(u32::from(WIDTH), u32::from(HEIGHT)).expect("size");
        Self {
            fixtures,
            frame,
            glyph_paths,
            image,
            soft_mask,
        }
    }

    fn clear(&mut self) {
        self.frame.fill(Color::WHITE);
    }

    fn fill_cells(&mut self, mask: Option<&Mask>) {
        for (i, cell) in self.fixtures.cells.iter().enumerate() {
            let p = path(&rrect(*cell, RADIUS));
            self.frame.fill_path(
                &p,
                &solid(color(i, 200)),
                FillRule::Winding,
                Transform::identity(),
                mask,
            );
        }
    }

    fn rings(&mut self, border: f32) {
        for (i, cell) in self.fixtures.cells.iter().enumerate() {
            let p = path(&ring(*cell, RADIUS, border));
            self.frame.fill_path(
                &p,
                &solid(color(i, 255)),
                FillRule::EvenOdd,
                Transform::identity(),
                None,
            );
        }
    }

    fn strokes(&mut self, border: f32) {
        let stroke = Stroke {
            width: border,
            ..Stroke::default()
        };
        for (i, cell) in self.fixtures.cells.iter().enumerate() {
            let p = path(&inset_centerline(*cell, RADIUS, border));
            self.frame
                .stroke_path(&p, &solid(color(i, 255)), &stroke, Transform::identity(), None);
        }
    }

    fn glyphs(&mut self, large: bool) {
        let text = if large {
            &self.fixtures.large
        } else {
            &self.fixtures.small
        };
        let paint = solid([20, 20, 30, 255]);
        for g in &text.glyphs {
            self.frame.fill_path(
                &self.glyph_paths[usize::from(large)][&g.id],
                &paint,
                FillRule::Winding,
                Transform::from_translate(g.x, g.y),
                None,
            );
        }
    }

    fn gradient(&mut self, prim: Prim) -> bool {
        for tile in gradient_tiles() {
            let shader = match prim {
                Prim::GradLinear => LinearGradient::new(
                    Point::from_xy(tile.x, tile.y),
                    Point::from_xy(tile.x + tile.w, tile.y + tile.h),
                    stops(),
                    SpreadMode::Pad,
                    Transform::identity(),
                ),
                Prim::GradRadial => {
                    let c = Point::from_xy(tile.x + tile.w / 2.0, tile.y + tile.h / 2.0);
                    RadialGradient::new(c, 0.0, c, tile.h / 2.0, stops(), SpreadMode::Pad, Transform::identity())
                }
                _ => return false,
            };
            let Some(shader) = shader else { return false };
            let paint = Paint {
                shader,
                anti_alias: true,
                force_hq_pipeline: true,
                ..Paint::default()
            };
            self.frame.fill_rect(rect(tile), &paint, Transform::identity(), None);
        }
        true
    }

    fn images(&mut self, quality: FilterQuality, rotated: bool) {
        let paint = PixmapPaint {
            opacity: 1.0,
            blend_mode: BlendMode::SourceOver,
            quality,
        };
        let (sin, cos) = ROTATION_DEG.to_radians().sin_cos();
        for (x, y) in image_cells() {
            let s = IMAGE_SCALE;
            let t = if rotated {
                Transform::from_row(s * cos, s * sin, -s * sin, s * cos, x + 40.0, y)
            } else {
                Transform::from_row(s, 0.0, 0.0, s, x, y)
            };
            self.frame.draw_pixmap(0, 0, self.image.as_ref(), &paint, t, None);
        }
    }

    fn shadows(&mut self) {
        let pad = (SHADOW_SIGMA * 3.0).ceil() as i32;
        for b in shadow_boxes() {
            let (ox, oy) = (b.x.floor() as i32 - pad, b.y.floor() as i32 - pad);
            let (w, h) = (
                b.w.ceil() as u32 + 2 * pad as u32 + 1,
                b.h.ceil() as u32 + 2 * pad as u32 + 1,
            );
            let mut layer = Pixmap::new(w, h).expect("size");
            let shifted = Rect {
                x: b.x - ox as f32,
                y: b.y - oy as f32,
                w: b.w,
                h: b.h,
            };
            layer.fill_path(
                &path(&rrect(shifted, RADIUS)),
                &solid([0, 0, 0, 255]),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
            let mut alpha: Vec<u8> = layer.pixels().iter().map(|p| p.alpha()).collect();
            blur::gaussian(&mut alpha, w as usize, h as usize, SHADOW_SIGMA);
            for (pixel, a) in layer.pixels_mut().iter_mut().zip(&alpha) {
                let scaled = ((u16::from(*a) * u16::from(SHADOW_ALPHA) + 127) / 255) as u8;
                *pixel = tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, scaled).expect("valid");
            }
            self.frame.draw_pixmap(
                ox,
                oy,
                layer.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }

    fn scene(&self, target: &mut Pixmap, origin: (f32, f32), cull: Option<Rect>) {
        let t = Transform::from_translate(-origin.0, -origin.1);
        for (i, cell) in self.fixtures.cells.iter().enumerate() {
            if cull.is_some_and(|c| !c.intersects(cell)) {
                continue;
            }
            target.fill_path(
                &path(&rrect(*cell, RADIUS)),
                &solid(color(i, 90)),
                FillRule::Winding,
                t,
                None,
            );
            target.fill_path(
                &path(&ring(*cell, RADIUS, 1.0)),
                &solid(color(i, 255)),
                FillRule::EvenOdd,
                t,
                None,
            );
        }
        let paint = solid([20, 20, 30, 200]);
        for g in &self.fixtures.small.glyphs {
            let bounds = Rect {
                x: g.x - 2.0,
                y: g.y - 14.0,
                w: 20.0,
                h: 18.0,
            };
            if cull.is_some_and(|c| !c.intersects(&bounds)) {
                continue;
            }
            target.fill_path(
                &self.glyph_paths[0][&g.id],
                &paint,
                FillRule::Winding,
                t.pre_translate(g.x, g.y),
                None,
            );
        }
    }

    fn damage(&mut self) {
        let mut patch = Pixmap::new(DAMAGE.w as u32, DAMAGE.h as u32).expect("size");
        patch.fill(Color::WHITE);
        self.scene(&mut patch, (DAMAGE.x, DAMAGE.y), Some(DAMAGE));
        let stride = usize::from(WIDTH) * 4;
        let row_bytes = DAMAGE.w as usize * 4;
        let frame = self.frame.data_mut();
        for row in 0..DAMAGE.h as usize {
            let dst = (DAMAGE.y as usize + row) * stride + DAMAGE.x as usize * 4;
            frame[dst..dst + row_bytes].copy_from_slice(&patch.data()[row * row_bytes..(row + 1) * row_bytes]);
        }
    }
}

impl Backend for Skia {
    fn name(&self) -> String {
        "tiny-skia 0.12".into()
    }

    fn prepare(&mut self, prim: Prim) {
        if prim == Prim::SceneDamage {
            self.draw(Prim::SceneFull);
            let stride = usize::from(WIDTH) * 4;
            for row in 0..DAMAGE.h as usize {
                let at = (DAMAGE.y as usize + row) * stride + DAMAGE.x as usize * 4;
                self.frame.data_mut()[at..at + DAMAGE.w as usize * 4].fill(0);
            }
        }
    }

    fn draw(&mut self, prim: Prim) -> bool {
        if prim != Prim::SceneDamage {
            self.clear();
        }
        match prim {
            Prim::RrectFill => self.fill_cells(None),
            Prim::Border1Ring => self.rings(1.0),
            Prim::Border2Ring => self.rings(2.0),
            Prim::Border1Stroke => self.strokes(1.0),
            Prim::Border2Stroke => self.strokes(2.0),
            Prim::RectAxis => {
                for (i, cell) in self.fixtures.cells.iter().enumerate() {
                    self.frame
                        .fill_rect(rect(*cell), &solid(color(i, 200)), Transform::identity(), None);
                }
            }
            Prim::RectRotated => {
                for (i, cell) in self.fixtures.cells.iter().enumerate() {
                    let t = Transform::from_rotate_at(ROTATION_DEG, cell.x + cell.w / 2.0, cell.y + cell.h / 2.0);
                    self.frame.fill_rect(rect(*cell), &solid(color(i, 200)), t, None);
                }
            }
            Prim::GlyphsSmall => self.glyphs(false),
            Prim::GlyphsLarge => self.glyphs(true),
            Prim::ClipPath => {
                let mut mask = Mask::new(u32::from(WIDTH), u32::from(HEIGHT)).expect("size");
                let clip = Rect {
                    x: 40.5,
                    y: 30.2,
                    w: 560.3,
                    h: 330.7,
                };
                mask.fill_path(
                    &path(&rrect(clip, 60.0)),
                    FillRule::Winding,
                    true,
                    Transform::identity(),
                );
                self.fill_cells(Some(&mask));
            }
            Prim::ClipMask => {
                let mask = self.soft_mask.clone();
                self.fill_cells(Some(&mask));
            }
            Prim::GradLinear | Prim::GradRadial | Prim::GradConic => return self.gradient(prim),
            Prim::ImageBilinear => self.images(FilterQuality::Bilinear, false),
            Prim::ImageNearest => self.images(FilterQuality::Nearest, false),
            Prim::ImageRotated => self.images(FilterQuality::Bilinear, true),
            Prim::Shadow => self.shadows(),
            Prim::SceneFull => {
                let mut frame = std::mem::replace(&mut self.frame, Pixmap::new(1, 1).expect("size"));
                self.scene(&mut frame, (0.0, 0.0), None);
                self.frame = frame;
            }
            Prim::SceneDamage => self.damage(),
        }
        true
    }

    fn pixels(&self) -> &[u8] {
        self.frame.data()
    }
}
