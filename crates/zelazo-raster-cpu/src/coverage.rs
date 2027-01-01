//! Coverage of paths as 8-bit alpha, computed by the same rasterizer the CPU renderer draws with, so that what the GPU
//! renderers draw from it (glyph atlases, big glyphs) matches the CPU picture.

use vello_cpu::{
    color::palette::css::WHITE,
    kurbo::{BezPath, Rect as KRect},
    peniko::Fill,
};
use zelazo_text::PathCommand;

use crate::{canvas::Canvas, level::SimdLevel, pixel::new_pixmap};

/// A glyph outline, ready to be rasterized.
#[derive(Clone, Debug)]
pub struct RasterPath {
    pub(crate) path: BezPath,
    bounds: KRect,
}

impl RasterPath {
    /// `None` for an outline without any segment.
    pub fn from_commands(commands: &[PathCommand]) -> Option<Self> {
        let mut path = BezPath::new();
        let point = |x: f32, y: f32| (f64::from(x), f64::from(y));
        for command in commands {
            match *command {
                PathCommand::MoveTo(x, y) => path.move_to(point(x, y)),
                PathCommand::LineTo(x, y) => path.line_to(point(x, y)),
                PathCommand::QuadTo(cx, cy, x, y) => path.quad_to(point(cx, cy), point(x, y)),
                PathCommand::CurveTo(c1x, c1y, c2x, c2y, x, y) => {
                    path.curve_to(point(c1x, c1y), point(c2x, c2y), point(x, y));
                }
                PathCommand::Close => path.close_path(),
            }
        }
        (!path.elements().is_empty()).then(|| Self {
            bounds: path.control_box(),
            path,
        })
    }

    /// The memory it takes.
    pub(crate) fn bytes(&self) -> usize {
        size_of::<Self>() + size_of_val(self.path.elements())
    }

    /// Left, top, right and bottom of the box around the outline's points.
    pub fn bounds(&self) -> [f32; 4] {
        [self.bounds.x0, self.bounds.y0, self.bounds.x1, self.bounds.y1].map(|edge| edge as f32)
    }
}

/// Rasterizes outlines into 8-bit coverage; keeps its buffers between calls.
pub struct CoverageRaster {
    canvas: Canvas,
}

impl Default for CoverageRaster {
    fn default() -> Self {
        Self::new()
    }
}

impl CoverageRaster {
    pub fn new() -> Self {
        Self {
            canvas: Canvas::new(SimdLevel::default().level()),
        }
    }

    /// The coverage of `parts` (each outline moved by its offset, all filled non-zero into one shape) over
    /// `width` x `height` pixels, row by row; `None` for a size a render context cannot have.
    pub fn render(&mut self, size: (u32, u32), parts: &[(&RasterPath, (f32, f32))]) -> Option<Vec<u8>> {
        self.rasterize(size, |canvas| {
            for (outline, offset) in parts {
                canvas.fill_path_at(&outline.path, *offset, WHITE, Fill::NonZero);
            }
        })
    }

    pub(crate) fn render_path(&mut self, size: (u32, u32), path: &BezPath) -> Option<Vec<u8>> {
        self.rasterize(size, |canvas| canvas.fill_path(path, WHITE, Fill::NonZero))
    }

    fn rasterize(&mut self, (width, height): (u32, u32), record: impl FnOnce(&mut Canvas)) -> Option<Vec<u8>> {
        let mut target = new_pixmap(width, height)?;
        self.canvas.begin_surface((width, height));
        record(&mut self.canvas);
        self.canvas.flush(&mut target);
        Some(
            target
                .data_as_u8_slice()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| pixel[3])
                .collect(),
        )
    }
}
