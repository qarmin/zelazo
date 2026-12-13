use tiny_skia::{Color, FillRule, Mask, Paint, Path, PathBuilder, Pixmap, Transform};
use zelazo_layout::Rect;
use zelazo_scene::Radii;
use zelazo_theme::TextCoverage;

use crate::coverage::{CoverageCache, ShapeKey};

/// Below this many pixels a fill is not worth splitting.
const SPLIT_FILL_AREA: f32 = 4096.0;

/// The clip of the commands being drawn, as a mask, and the whole pixels the mask covers fully. The mask is drawn
/// only where a shape needs it (a list of rows under one clip draws it once per row, not once per window) and its
/// buffer is reused: only the pixels the previous clip touched are cleared.
#[derive(Default)]
pub(crate) struct Clip {
    rect: Option<Rect>,
    /// The box and corners of a clipping node with round corners the mask is also cut to.
    round: Option<(Rect, Radii)>,
    size: (u32, u32),
    inside: Option<Rect>,
    mask: Option<Mask>,
    /// The whole pixels over which the mask is this clip's; zero elsewhere, where it was not needed yet.
    valid: Option<Rect>,
    /// The whole pixels the mask may hold non-zero.
    touched: Option<Rect>,
}

impl Clip {
    /// A clip drawing into the buffer `spare`, all zero, of an earlier clip.
    pub(crate) fn reusing(spare: Option<Mask>) -> Self {
        Self {
            mask: spare,
            ..Self::default()
        }
    }

    /// The mask buffer, all zero again, for the next [`Clip::reusing`].
    pub(crate) fn into_spare(mut self) -> Option<Mask> {
        self.clear();
        self.mask
    }

    /// Returns whether the clip changed.
    #[cfg(test)]
    pub(crate) fn set(&mut self, rect: Option<Rect>, width: u32, height: u32) -> bool {
        self.set_rounded(rect, None, width, height)
    }

    /// `set`, the mask also cut to the rounded box `round` (a menu's clip with round corners).
    pub(crate) fn set_rounded(
        &mut self,
        rect: Option<Rect>,
        round: Option<(Rect, Radii)>,
        width: u32,
        height: u32,
    ) -> bool {
        let round = round.filter(|(_, radii)| !radii.is_square());
        if self.rect == rect && self.round == round && self.size == (width, height) {
            return false;
        }
        self.rect = rect;
        self.round = round;
        self.size = (width, height);
        // Whole pixels fully inside: away from the round corners too, by as far as the largest reaches in.
        let covered = |rect: Rect| match round {
            Some((shape, radii)) => {
                let reach = radii.array().into_iter().fold(0.0, f32::max);
                let core = Rect::new(
                    shape.x + reach,
                    shape.y + reach,
                    shape.width - 2.0 * reach,
                    shape.height - 2.0 * reach,
                );
                rect.intersect(core).and_then(|rect| fully_covered(rect, width, height))
            }
            None => fully_covered(rect, width, height),
        };
        self.inside = rect.and_then(covered);
        self.valid = None;
        true
    }

    pub(crate) fn rect(&self) -> Option<Rect> {
        self.rect
    }

    /// The whole pixels (left, top, right, bottom) outside which the mask is zero.
    pub(crate) fn reach(&self) -> Option<[i32; 4]> {
        self.rect.map(|clip| {
            [
                clip.x.floor(),
                clip.y.floor(),
                clip.right().ceil(),
                clip.bottom().ceil(),
            ]
            .map(|side| side as i32)
        })
    }

    /// The mask over the whole surface.
    #[cfg(test)]
    pub(crate) fn mask(&mut self) -> Option<&Mask> {
        let (width, height) = self.size;
        self.mask_over(Rect::new(0.0, 0.0, width as f32, height as f32))
    }

    /// The mask, right at least over the whole pixels of `area` (cut to the surface): drawn only where this clip's
    /// shapes have needed it so far, grown to the box around that and `area` when one reaches out of it.
    fn mask_over(&mut self, area: Rect) -> Option<&Mask> {
        let rect = self.rect?;
        let (width, height) = self.size;
        if self
            .mask
            .as_ref()
            .is_none_or(|mask| (mask.width(), mask.height()) != self.size)
        {
            self.mask = Mask::new(width, height);
            self.touched = None;
            self.valid = None;
        }
        let surface = Rect::new(0.0, 0.0, width as f32, height as f32);
        let wanted = whole(
            area.x.floor(),
            area.y.floor(),
            area.right().ceil(),
            area.bottom().ceil(),
        )
        .and_then(|wanted| wanted.intersect(surface));
        let target = match (self.valid, wanted) {
            (_, None) => return self.mask.as_ref(),
            (Some(valid), Some(wanted)) if covers(valid, wanted) => return self.mask.as_ref(),
            (Some(valid), Some(wanted)) => {
                let target = bounding(valid, wanted);
                self.set_mask(&[target], 0);
                target
            }
            (None, Some(wanted)) => {
                self.clear();
                wanted
            }
        };
        if let Some(mask) = self.mask.as_mut() {
            let drawn = draw_clip(mask, rect, target);
            if let (Some((shape, radii)), Some(drawn)) = (self.round, drawn) {
                cut_round(mask, drawn, shape, radii);
            }
            self.touched = match (self.touched, drawn) {
                (Some(touched), Some(drawn)) => Some(bounding(touched, drawn)),
                (touched, drawn) => touched.or(drawn),
            };
        }
        self.valid = Some(target);
        self.mask.as_ref()
    }

    fn clear(&mut self) {
        if let Some(touched) = self.touched.take() {
            self.set_mask(&[touched], 0);
        }
    }

    /// `bounds` cut to the clip when the clip has no pixel only partly inside it (a region of whole pixels, the edges
    /// of the surface), so what is copied there needs no mask; `None` when it has or nothing of `bounds` is inside.
    #[expect(clippy::float_cmp, reason = "both are whole numbers of pixels")]
    pub(crate) fn cut_to_whole_pixels(&self, bounds: Rect) -> Option<Rect> {
        let Some(rect) = self.rect else {
            return Some(bounds);
        };
        if self.round.is_some() {
            return None;
        }
        let inside = self.inside?;
        let (width, height) = (self.size.0 as f32, self.size.1 as f32);
        let outer = [
            rect.x.floor().max(0.0),
            rect.y.floor().max(0.0),
            rect.right().ceil().min(width),
            rect.bottom().ceil().min(height),
        ];
        let whole = outer == [inside.x, inside.y, inside.right(), inside.bottom()];
        if whole { bounds.intersect(inside) } else { None }
    }

    /// The mask for a shape that touches only pixels within `bounds`; none when all of them are fully inside the
    /// clip, where the mask would multiply by exactly one, and tiny-skia can then fill opaque spans with a memset.
    pub(crate) fn mask_for(&mut self, bounds: Rect) -> Option<&Mask> {
        if needs_no_mask(self.inside, bounds) {
            None
        } else {
            self.mask_around(bounds)
        }
    }

    /// The mask for a shape within `bounds`, also where the shape is inside the clip: some shapes come out of
    /// tiny-skia a little differently with a mask than without one.
    pub(crate) fn mask_around(&mut self, bounds: Rect) -> Option<&Mask> {
        // Its pixels and two more around: anti-aliasing and blending from cached coverage reach that far.
        self.mask_over(Rect::new(
            bounds.x - 2.0,
            bounds.y - 2.0,
            bounds.width + 4.0,
            bounds.height + 4.0,
        ))
    }

    /// Fills `path`, the rounded rectangle `shape`. Inside the clip it is blended from its cached coverage once it
    /// has come a second time (a control painted again where it was), which costs a fraction of scanning the path.
    /// A large one that needs the mask draws the pixels it covers fully inside the clip without the mask (a memset
    /// when opaque) and the rest, if any, with the mask zeroed over them, from its cached coverage: the same pixels
    /// as the masked fill alone, as the mask multiplies by exactly one there.
    pub(crate) fn fill(
        &mut self,
        pixmap: &mut Pixmap,
        path: &Path,
        (rect, radii): (Rect, Radii),
        color: Color,
        shapes: &mut CoverageCache<ShapeKey>,
    ) {
        let paint = solid(color, true);
        let [top_left, top_right, bottom_right, bottom_left] = radii.array();
        let key = [
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        ];
        let key = key.map(f32::to_bits);
        let radius = radii.array().into_iter().fold(0.0, f32::max);
        let plain = radius <= 0.0 && is_whole(rect);
        if plain && self.mask_for(rect).is_none() {
            // Whole pixels, each covered fully: the same pixels without scanning a path.
            if let Some(whole) = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height) {
                pixmap.fill_rect(whole, &solid(color, false), Transform::identity(), None);
            }
            return;
        }
        let again = !plain && shapes.comes_again(key);
        if self.mask_for(rect).is_none() {
            if again {
                shapes.fill(pixmap, key, path, (0.0, 0.0), (color, TextCoverage::Linear), None);
            } else {
                pixmap.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
            }
            return;
        }
        if rect.width * rect.height < SPLIT_FILL_AREA && !again {
            pixmap.fill_path(
                path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                self.mask.as_ref(),
            );
            return;
        }
        let parts = self.covered_parts(rect, radius);
        let whole = solid(color, false);
        for part in parts.iter().filter(|part| !part.is_empty()) {
            if let Some(part) = tiny_skia::Rect::from_xywh(part.x, part.y, part.width, part.height) {
                pixmap.fill_rect(part, &whole, Transform::identity(), None);
            }
        }
        if radius <= 0.0 && is_whole(rect) && self.inside == self.rect {
            return;
        }
        self.set_mask(&parts, 0);
        let reach = self
            .reach()
            .unwrap_or([0, 0, pixmap.width() as i32, pixmap.height() as i32]);
        // The mask is zero over the middle band, so only what lies around it can change.
        for within in around(reach, parts[0]).into_iter().flatten() {
            shapes.fill_within(
                pixmap,
                (key, path),
                (0.0, 0.0),
                (color, TextCoverage::Linear),
                self.mask.as_ref(),
                Some(within),
            );
        }
        self.set_mask(&parts, 255);
    }

    /// Whole-pixel rectangles inside the clip that a rounded rectangle covers fully: its straight middle band and
    /// the parts of its top and bottom edges between the corners. They never overlap.
    fn covered_parts(&self, rect: Rect, radius: f32) -> [Rect; 3] {
        let none = Rect::new(0.0, 0.0, 0.0, 0.0);
        let Some(inside) = self.inside else {
            return [none; 3];
        };
        let r = radius.max(0.0).min(rect.width / 2.0).min(rect.height / 2.0);
        let (x0, y0, x1, y1) = (rect.x, rect.y, rect.right(), rect.bottom());
        let (top, bottom) = ((y0 + r).ceil(), (y1 - r).floor());
        let parts = [
            whole(x0.ceil(), top, x1.floor(), bottom),
            whole((x0 + r).ceil(), y0.ceil(), (x1 - r).floor(), top.min((y1 - r).floor())),
            whole((x0 + r).ceil(), bottom.max(top), (x1 - r).floor(), y1.floor()),
        ];
        parts.map(|part| part.and_then(|part| part.intersect(inside)).unwrap_or(none))
    }

    /// Sets the mask over `parts` (whole pixels inside the clip) to `value`: zero makes tiny-skia skip them.
    fn set_mask(&mut self, parts: &[Rect], value: u8) {
        let Some(mask) = self.mask.as_mut() else {
            return;
        };
        let width = mask.width() as usize;
        let data = mask.data_mut();
        for part in parts.iter().filter(|part| !part.is_empty()) {
            let (x, w) = (part.x as usize, part.width as usize);
            for y in part.y as usize..part.bottom() as usize {
                if let Some(row) = data.get_mut(y * width + x..y * width + x + w) {
                    row.fill(value);
                }
            }
        }
    }
}

/// A solid paint on tiny-skia's high precision pipeline, the one [`CoverageCache`] blends like.
pub(crate) fn solid(color: Color, anti_alias: bool) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = anti_alias;
    paint.force_hq_pipeline = true;
    paint
}

/// Whether every pixel `bounds` touches is a whole pixel of `inside`, the clip's fully covered pixels.
pub(crate) fn needs_no_mask(inside: Option<Rect>, bounds: Rect) -> bool {
    inside.is_some_and(|inside| {
        bounds.x.floor() >= inside.x
            && bounds.y.floor() >= inside.y
            && bounds.right().ceil() <= inside.right()
            && bounds.bottom().ceil() <= inside.bottom()
    })
}

pub(crate) fn is_whole(rect: Rect) -> bool {
    [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|value| value.fract() == 0.0)
}

fn covers(outer: Rect, inner: Rect) -> bool {
    outer.x <= inner.x && outer.y <= inner.y && outer.right() >= inner.right() && outer.bottom() >= inner.bottom()
}

fn bounding(a: Rect, b: Rect) -> Rect {
    let (left, top) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(
        left,
        top,
        a.right().max(b.right()) - left,
        a.bottom().max(b.bottom()) - top,
    )
}

/// `reach` (left, top, right, bottom) without the whole-pixel `hole`: the parts above and below it and beside it.
pub(crate) fn around(reach: [i32; 4], hole: Rect) -> [Option<[i32; 4]>; 4] {
    let [left, top, right, bottom] = reach;
    if hole.is_empty() {
        return [Some(reach), None, None, None];
    }
    let [hole_left, hole_top, hole_right, hole_bottom] =
        [hole.x, hole.y, hole.right(), hole.bottom()].map(|side| side as i32);
    let (hole_top, hole_bottom) = (hole_top.clamp(top, bottom), hole_bottom.clamp(top, bottom));
    let part = |part: [i32; 4]| (part[0] < part[2] && part[1] < part[3]).then_some(part);
    [
        part([left, top, right, hole_top]),
        part([left, hole_bottom, right, bottom]),
        part([left, hole_top, hole_left.min(right), hole_bottom]),
        part([hole_right.max(left), hole_top, right, hole_bottom]),
    ]
}

fn whole(left: f32, top: f32, right: f32, bottom: f32) -> Option<Rect> {
    (right > left && bottom > top).then(|| Rect::new(left, top, right - left, bottom - top))
}

/// Draws the clip into `mask`, all zero over `within` (whole pixels inside the surface), only over `within`, and
/// returns the whole pixels it touched. A pixel inside `within` gets what drawing the whole clip gives it: the clip
/// cut at whole pixels covers every such pixel as much as the clip does. The cut also keeps the path within the
/// surface: an axis the layout left unbounded would otherwise give tiny-skia a path too large to rasterize, and it
/// would silently produce an empty mask that hides everything under the clip.
fn draw_clip(mask: &mut Mask, rect: Rect, within: Rect) -> Option<Rect> {
    let (width, height) = (mask.width() as f32, mask.height() as f32);
    let visible = rect.intersect(within)?;
    if is_whole(visible) {
        // Every pixel is fully in or fully out: the bytes the antialiased fill gives, without scanning a path.
        let stride = mask.width() as usize;
        let (left, right) = (visible.x as usize, visible.right() as usize);
        for y in visible.y as usize..visible.bottom() as usize {
            if let Some(row) = mask.data_mut().get_mut(y * stride + left..y * stride + right) {
                row.fill(255);
            }
        }
        return Some(visible);
    }
    let path = PathBuilder::from_rect(tiny_skia::Rect::from_xywh(
        visible.x,
        visible.y,
        visible.width,
        visible.height,
    )?);
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
    let left = (visible.x.floor() - 1.0).max(0.0);
    let top = (visible.y.floor() - 1.0).max(0.0);
    let right = (visible.right().ceil() + 1.0).min(width);
    let bottom = (visible.bottom().ceil() + 1.0).min(height);
    whole(left, top, right, bottom)
}

/// Multiplies the mask over `area` (whole pixels) by the coverage of the rounded box `shape`.
///
/// The coverage is always measured over the same pixels, the box (cut to the surface and a pixel around it), whatever
/// `area` is: the rasterizer bends a curve at the edge of its mask, so measuring just `area` gives other pixels near
/// the edge than a full render, which measures more of the box.
fn cut_round(mask: &mut Mask, area: Rect, shape: Rect, radii: Radii) {
    let surface = Rect::new(-1.0, -1.0, mask.width() as f32 + 2.0, mask.height() as f32 + 2.0);
    let Some(canvas) = shape.intersect(surface) else {
        clear_area(mask, area);
        return;
    };
    let (left, top) = (canvas.x.floor(), canvas.y.floor());
    let (right, bottom) = (canvas.right().ceil(), canvas.bottom().ceil());
    let (Some(mut round), Some(path)) = (
        Mask::new((right - left) as u32, (bottom - top) as u32),
        crate::shapes::rounded_corners(shape, radii)
            .and_then(|path| path.transform(Transform::from_translate(-left, -top))),
    ) else {
        return;
    };
    round.fill_path(&path, FillRule::Winding, true, Transform::identity());
    let stride = mask.width() as usize;
    let round_stride = round.width() as usize;
    for y in area.y as usize..area.bottom() as usize {
        for x in area.x as usize..area.right() as usize {
            let covered = (x as f32 - left, y as f32 - top);
            let cut = if covered.0 < 0.0 || covered.1 < 0.0 {
                0
            } else {
                round
                    .data()
                    .get(covered.1 as usize * round_stride + covered.0 as usize)
                    .copied()
                    .filter(|_| covered.0 < (right - left))
                    .unwrap_or(0)
            };
            if let Some(kept) = mask.data_mut().get_mut(y * stride + x) {
                *kept = ((u16::from(*kept) * u16::from(cut) + 127) / 255) as u8;
            }
        }
    }
}

fn clear_area(mask: &mut Mask, area: Rect) {
    let stride = mask.width() as usize;
    for y in area.y as usize..area.bottom() as usize {
        if let Some(row) = mask
            .data_mut()
            .get_mut(y * stride + area.x as usize..y * stride + area.right() as usize)
        {
            row.fill(0);
        }
    }
}

pub(crate) fn fully_covered(rect: Rect, width: u32, height: u32) -> Option<Rect> {
    let left = rect.x.ceil().max(0.0);
    let top = rect.y.ceil().max(0.0);
    let right = rect.right().floor().min(width as f32);
    let bottom = rect.bottom().floor().min(height as f32);
    (right > left && bottom > top).then(|| Rect::new(left, top, right - left, bottom - top))
}

#[cfg(test)]
#[path = "clip_tests.rs"]
mod tests;
