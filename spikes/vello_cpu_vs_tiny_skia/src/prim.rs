use crate::shapes::{self, Rgba, Text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prim {
    RrectFill,
    Border1Ring,
    Border2Ring,
    Border1Stroke,
    Border2Stroke,
    RectAxis,
    RectRotated,
    GlyphsSmall,
    GlyphsLarge,
    ClipPath,
    ClipMask,
    GradLinear,
    GradRadial,
    GradConic,
    ImageBilinear,
    ImageNearest,
    ImageRotated,
    Shadow,
    SceneFull,
    SceneDamage,
}

impl Prim {
    pub const ALL: [Prim; 20] = [
        Prim::RrectFill,
        Prim::Border1Ring,
        Prim::Border2Ring,
        Prim::Border1Stroke,
        Prim::Border2Stroke,
        Prim::RectAxis,
        Prim::RectRotated,
        Prim::GlyphsSmall,
        Prim::GlyphsLarge,
        Prim::ClipPath,
        Prim::ClipMask,
        Prim::GradLinear,
        Prim::GradRadial,
        Prim::GradConic,
        Prim::ImageBilinear,
        Prim::ImageNearest,
        Prim::ImageRotated,
        Prim::Shadow,
        Prim::SceneFull,
        Prim::SceneDamage,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Prim::RrectFill => "rrect_fill",
            Prim::Border1Ring => "border_1px_ring",
            Prim::Border2Ring => "border_2px_ring",
            Prim::Border1Stroke => "border_1px_stroke",
            Prim::Border2Stroke => "border_2px_stroke",
            Prim::RectAxis => "rect_axis_aligned",
            Prim::RectRotated => "rect_rotated_30deg",
            Prim::GlyphsSmall => "glyphs_13px",
            Prim::GlyphsLarge => "glyphs_64px",
            Prim::ClipPath => "clip_rrect_path",
            Prim::ClipMask => "clip_alpha_mask",
            Prim::GradLinear => "gradient_linear",
            Prim::GradRadial => "gradient_radial",
            Prim::GradConic => "gradient_conic",
            Prim::ImageBilinear => "image_bilinear",
            Prim::ImageNearest => "image_nearest",
            Prim::ImageRotated => "image_rotated_bilinear",
            Prim::Shadow => "shadow_blur",
            Prim::SceneFull => "scene_full_frame",
            Prim::SceneDamage => "scene_damage_96x48",
        }
    }
}

pub struct Fixtures {
    pub cells: Vec<shapes::Rect>,
    pub small: Text,
    pub large: Text,
    pub image: Rgba,
    pub mask: Vec<u8>,
}

impl Fixtures {
    pub fn new() -> Self {
        Self {
            cells: shapes::cells(),
            small: shapes::small_text(),
            large: shapes::large_text(),
            image: shapes::test_image(),
            mask: shapes::soft_mask_pixels(),
        }
    }
}

pub const RADIUS: f32 = 9.0;
pub const ROTATION_DEG: f32 = 30.0;
pub const IMAGE_SCALE: f32 = 1.7;
pub const SHADOW_SIGMA: f32 = 6.0;
pub const SHADOW_ALPHA: u8 = 140;

pub trait Backend {
    fn name(&self) -> String;
    /// Draws the primitive over an opaque white frame; false when the backend lacks it.
    fn draw(&mut self, prim: Prim) -> bool;
    /// Untimed setup: the damage scene needs the full frame with its region blanked.
    fn prepare(&mut self, _prim: Prim) {}
    fn pixels(&self) -> &[u8];
}

pub fn image_cells() -> Vec<(f32, f32)> {
    (0..3u16)
        .flat_map(|row| (0..5u16).map(move |col| (f32::from(col) * 124.0 + 6.4, f32::from(row) * 130.0 + 3.6)))
        .collect()
}

pub fn shadow_boxes() -> Vec<shapes::Rect> {
    (0..4u16)
        .flat_map(|row| {
            (0..3u16).map(move |col| shapes::Rect {
                x: f32::from(col) * 210.0 + 30.3,
                y: f32::from(row) * 98.0 + 22.6,
                w: 150.0,
                h: 56.0,
            })
        })
        .collect()
}
