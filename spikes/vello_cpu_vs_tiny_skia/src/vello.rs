use std::{collections::HashMap, sync::Arc};

use vello_cpu::{
    Image, ImageSource, Level, Mask, Pixmap, RasterizerSettings, RenderContext, RenderMode, RenderSettings, Resources,
    TargetInit,
    color::{AlphaColor, Srgb, palette::css::WHITE},
    kurbo::{Affine, BezPath, Join, Rect as KRect, Stroke},
    peniko::{Fill, Gradient, ImageQuality, ImageSampler},
};

use crate::{
    prim::{
        Backend, Fixtures, IMAGE_SCALE, Prim, RADIUS, ROTATION_DEG, SHADOW_ALPHA, SHADOW_SIGMA, image_cells,
        shadow_boxes,
    },
    shapes::{Cmd, DAMAGE, HEIGHT, Rect, WIDTH, color, inset_centerline, ring, rrect},
    skia::gradient_tiles,
};

pub struct Vello {
    label: String,
    fixtures: Fixtures,
    ctx: RenderContext,
    patch_ctx: RenderContext,
    resources: Resources,
    frame: Pixmap,
    glyph_paths: [HashMap<u32, BezPath>; 2],
    image: Arc<Pixmap>,
    soft_mask: Mask,
}

pub fn bez(commands: &[Cmd]) -> BezPath {
    let mut path = BezPath::new();
    let p = |x: f32, y: f32| (f64::from(x), f64::from(y));
    for command in commands {
        match *command {
            Cmd::Move(x, y) => path.move_to(p(x, y)),
            Cmd::Line(x, y) => path.line_to(p(x, y)),
            Cmd::Quad(a, b, x, y) => path.quad_to(p(a, b), p(x, y)),
            Cmd::Cubic(a, b, c, d, x, y) => path.curve_to(p(a, b), p(c, d), p(x, y)),
            Cmd::Close => path.close_path(),
        }
    }
    path
}

fn solid([r, g, b, a]: [u8; 4]) -> AlphaColor<Srgb> {
    AlphaColor::from_rgba8(r, g, b, a)
}

fn krect(r: Rect) -> KRect {
    KRect::new(
        f64::from(r.x),
        f64::from(r.y),
        f64::from(r.x + r.w),
        f64::from(r.y + r.h),
    )
}

fn stops() -> [(f32, AlphaColor<Srgb>); 3] {
    [
        (0.0, solid([220, 40, 40, 255])),
        (0.5, solid([240, 220, 60, 255])),
        (1.0, solid([40, 60, 220, 255])),
    ]
}

fn affine(a: f32, b: f32, c: f32, d: f32, e: f32, f: f32) -> Affine {
    Affine::new([a, b, c, d, e, f].map(f64::from))
}

impl Vello {
    pub fn new(label: &str, settings: RenderSettings) -> Self {
        let fixtures = Fixtures::new();
        let build = |text: &crate::shapes::Text| text.outlines.iter().map(|(id, cmds)| (*id, bez(cmds))).collect();
        let glyph_paths = [build(&fixtures.small), build(&fixtures.large)];
        let mut image = Pixmap::new(fixtures.image.width, fixtures.image.height);
        image.data_as_u8_slice_mut().copy_from_slice(&fixtures.image.data);
        image.recompute_may_have_transparency();
        let mut alpha = Pixmap::new(WIDTH, HEIGHT);
        for (pixel, a) in alpha.data_mut().iter_mut().zip(&fixtures.mask) {
            pixel.a = *a;
        }
        Self {
            label: label.to_string(),
            ctx: RenderContext::new_with(WIDTH, HEIGHT, settings),
            patch_ctx: RenderContext::new_with(DAMAGE.w as u16, DAMAGE.h as u16, settings),
            resources: Resources::new(),
            frame: Pixmap::new(WIDTH, HEIGHT),
            soft_mask: Mask::new_alpha(&alpha),
            image: Arc::new(image),
            glyph_paths,
            fixtures,
        }
    }

    fn render(&mut self) {
        self.ctx.flush();
        let init = rasterizer();
        self.ctx.render_with(&mut self.frame, &mut self.resources, init);
    }

    fn fill_cells(&mut self) {
        for (i, cell) in self.fixtures.cells.iter().enumerate() {
            self.ctx.set_paint(solid(color(i, 200)));
            self.ctx.fill_path(&bez(&rrect(*cell, RADIUS)));
        }
    }

    fn rings(&mut self, border: f32) {
        self.ctx.set_fill_rule(Fill::EvenOdd);
        for (i, cell) in self.fixtures.cells.iter().enumerate() {
            self.ctx.set_paint(solid(color(i, 255)));
            self.ctx.fill_path(&bez(&ring(*cell, RADIUS, border)));
        }
    }

    fn strokes(&mut self, border: f32) {
        self.ctx
            .set_stroke(Stroke::new(f64::from(border)).with_join(Join::Miter));
        for (i, cell) in self.fixtures.cells.iter().enumerate() {
            self.ctx.set_paint(solid(color(i, 255)));
            self.ctx.stroke_path(&bez(&inset_centerline(*cell, RADIUS, border)));
        }
    }

    fn glyphs(&mut self, large: bool) {
        let text = if large {
            &self.fixtures.large
        } else {
            &self.fixtures.small
        };
        self.ctx.set_paint(solid([20, 20, 30, 255]));
        for g in &text.glyphs {
            self.ctx
                .set_transform(Affine::translate((f64::from(g.x), f64::from(g.y))));
            self.ctx.fill_path(&self.glyph_paths[usize::from(large)][&g.id]);
        }
    }

    fn gradient(&mut self, prim: Prim) {
        for tile in gradient_tiles() {
            let (cx, cy) = (tile.x + tile.w / 2.0, tile.y + tile.h / 2.0);
            let gradient = match prim {
                Prim::GradLinear => Gradient::new_linear((tile.x, tile.y), (tile.x + tile.w, tile.y + tile.h)),
                Prim::GradRadial => Gradient::new_radial((cx, cy), tile.h / 2.0),
                _ => Gradient::new_sweep((cx, cy), 0.0, std::f32::consts::TAU),
            };
            self.ctx.set_paint(gradient.with_stops(stops()));
            self.ctx.fill_rect(&krect(tile));
        }
    }

    fn images(&mut self, quality: ImageQuality, rotated: bool) {
        let image = Image {
            image: ImageSource::Pixmap(self.image.clone()),
            sampler: ImageSampler {
                quality,
                ..ImageSampler::default()
            },
        };
        let (sin, cos) = ROTATION_DEG.to_radians().sin_cos();
        let (w, h) = (f64::from(self.image.width()), f64::from(self.image.height()));
        for (x, y) in image_cells() {
            let s = IMAGE_SCALE;
            let t = if rotated {
                affine(s * cos, s * sin, -s * sin, s * cos, x + 40.0, y)
            } else {
                affine(s, 0.0, 0.0, s, x, y)
            };
            self.ctx.set_paint(image.clone());
            self.ctx.set_transform(t);
            self.ctx.fill_rect(&KRect::new(0.0, 0.0, w, h));
        }
    }

    fn scene(&mut self, patch: bool, origin: (f32, f32), cull: Option<Rect>) {
        let ctx = if patch { &mut self.patch_ctx } else { &mut self.ctx };
        let base = Affine::translate((-f64::from(origin.0), -f64::from(origin.1)));
        for (i, cell) in self.fixtures.cells.iter().enumerate() {
            if cull.is_some_and(|c| !c.intersects(cell)) {
                continue;
            }
            ctx.set_transform(base);
            ctx.set_fill_rule(Fill::NonZero);
            ctx.set_paint(solid(color(i, 90)));
            ctx.fill_path(&bez(&rrect(*cell, RADIUS)));
            ctx.set_fill_rule(Fill::EvenOdd);
            ctx.set_paint(solid(color(i, 255)));
            ctx.fill_path(&bez(&ring(*cell, RADIUS, 1.0)));
        }
        ctx.set_fill_rule(Fill::NonZero);
        ctx.set_paint(solid([20, 20, 30, 200]));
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
            ctx.set_transform(base * Affine::translate((f64::from(g.x), f64::from(g.y))));
            ctx.fill_path(&self.glyph_paths[0][&g.id]);
        }
    }

    fn damage(&mut self) {
        self.patch_ctx.reset();
        self.scene(true, (DAMAGE.x, DAMAGE.y), Some(DAMAGE));
        self.patch_ctx.flush();
        let mut patch = Pixmap::new(DAMAGE.w as u16, DAMAGE.h as u16);
        let init = rasterizer();
        self.patch_ctx.render_with(&mut patch, &mut self.resources, init);
        let stride = usize::from(WIDTH) * 4;
        let row_bytes = DAMAGE.w as usize * 4;
        let src = patch.data_as_u8_slice();
        let frame = self.frame.data_as_u8_slice_mut();
        for row in 0..DAMAGE.h as usize {
            let dst = (DAMAGE.y as usize + row) * stride + DAMAGE.x as usize * 4;
            frame[dst..dst + row_bytes].copy_from_slice(&src[row * row_bytes..(row + 1) * row_bytes]);
        }
    }
}

impl Backend for Vello {
    fn name(&self) -> String {
        self.label.clone()
    }

    fn prepare(&mut self, prim: Prim) {
        if prim == Prim::SceneDamage {
            self.draw(Prim::SceneFull);
            let stride = usize::from(WIDTH) * 4;
            for row in 0..DAMAGE.h as usize {
                let at = (DAMAGE.y as usize + row) * stride + DAMAGE.x as usize * 4;
                self.frame.data_as_u8_slice_mut()[at..at + DAMAGE.w as usize * 4].fill(0);
            }
        }
    }

    fn draw(&mut self, prim: Prim) -> bool {
        if prim == Prim::SceneDamage {
            self.damage();
            return true;
        }
        self.ctx.reset();
        match prim {
            Prim::RrectFill => self.fill_cells(),
            Prim::Border1Ring => self.rings(1.0),
            Prim::Border2Ring => self.rings(2.0),
            Prim::Border1Stroke => self.strokes(1.0),
            Prim::Border2Stroke => self.strokes(2.0),
            Prim::RectAxis => {
                for (i, cell) in self.fixtures.cells.iter().enumerate() {
                    self.ctx.set_paint(solid(color(i, 200)));
                    self.ctx.fill_rect(&krect(*cell));
                }
            }
            Prim::RectRotated => {
                for (i, cell) in self.fixtures.cells.iter().enumerate() {
                    let (cx, cy) = (f64::from(cell.x + cell.w / 2.0), f64::from(cell.y + cell.h / 2.0));
                    self.ctx
                        .set_transform(Affine::rotate_about(f64::from(ROTATION_DEG).to_radians(), (cx, cy)));
                    self.ctx.set_paint(solid(color(i, 200)));
                    self.ctx.fill_rect(&krect(*cell));
                }
            }
            Prim::GlyphsSmall => self.glyphs(false),
            Prim::GlyphsLarge => self.glyphs(true),
            Prim::ClipPath => {
                let clip = Rect {
                    x: 40.5,
                    y: 30.2,
                    w: 560.3,
                    h: 330.7,
                };
                self.ctx.push_clip_path(&bez(&rrect(clip, 60.0)));
                self.fill_cells();
                self.ctx.pop_clip();
            }
            Prim::ClipMask => {
                self.ctx.set_mask(self.soft_mask.clone());
                self.fill_cells();
            }
            Prim::GradLinear | Prim::GradRadial | Prim::GradConic => self.gradient(prim),
            Prim::ImageBilinear => self.images(ImageQuality::Medium, false),
            Prim::ImageNearest => self.images(ImageQuality::Low, false),
            Prim::ImageRotated => self.images(ImageQuality::Medium, true),
            Prim::Shadow => {
                self.ctx.set_paint(solid([0, 0, 0, SHADOW_ALPHA]));
                for b in shadow_boxes() {
                    self.ctx.fill_blurred_rounded_rect(&krect(b), RADIUS, SHADOW_SIGMA);
                }
            }
            Prim::SceneFull => self.scene(false, (0.0, 0.0), None),
            Prim::SceneDamage => unreachable!("handled above"),
        }
        self.render();
        true
    }

    fn pixels(&self) -> &[u8] {
        self.frame.data_as_u8_slice()
    }
}

pub fn settings(level: Level, threads: u16) -> RenderSettings {
    RenderSettings {
        level,
        num_threads: threads,
    }
}

fn rasterizer() -> RasterizerSettings {
    let quality = std::env::var("VELLO_MODE").is_ok_and(|mode| mode == "quality");
    RasterizerSettings {
        render_mode: if quality {
            RenderMode::OptimizeQuality
        } else {
            RenderMode::OptimizeSpeed
        },
        target_init: TargetInit::Clear(WHITE),
        ..RasterizerSettings::default()
    }
}
