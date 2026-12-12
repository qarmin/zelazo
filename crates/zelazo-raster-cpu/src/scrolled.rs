//! A scrolled frame: the pixels of what moved by whole pixels are moved, and only what that cannot give is painted.

use rustc_hash::FxHashMap;
use tiny_skia::{Path, Pixmap};
use zelazo_ir::{Diagnostics, NodeKey};
use zelazo_layout::Rect;
use zelazo_scene::{Assets, Command, DisplayList, MAX_REGIONS, Op, Part, Radii, Scroll, coalesce};
use zelazo_text::glyph_origin;
use zelazo_theme::Color as ThemeColor;

use crate::bounds::pixel_aligned;
use crate::clip::{fully_covered, is_whole, needs_no_mask};
use crate::frame::Frame;
use crate::renderer::{CpuRenderer, RenderStats, movable, shows};
use crate::shapes::{ring_corners, rounded_corners};

/// Steps of a pixel in the fixed point tiny-skia's anti-aliased edges start from: four samples, six fraction bits.
const GRID: f32 = 256.0;

/// The pixels to move and what is still to paint inside them.
struct Plan {
    target: Rect,
    dx: i32,
    dy: i32,
    damage: Vec<Rect>,
}

impl CpuRenderer {
    /// As [`CpuRenderer::repaint`], `frame` showing `previous`: with a `scroll` the pixels of the commands that moved
    /// by it are moved first, where that gives the very pixels painting them again would.
    pub fn repaint_scrolled(
        &mut self,
        frame: &mut Frame,
        (previous, list): (&DisplayList, &DisplayList),
        (regions, scroll): (&[Rect], Option<Scroll>),
        background: ThemeColor,
        assets: &dyn Assets,
    ) -> (Diagnostics, RenderStats) {
        let size = (frame.width(), frame.height());
        let plan = scroll.and_then(|scroll| self.plan(previous, list, scroll, size));
        let Some(plan) = plan else {
            return self.repaint(frame, list, regions, background, assets);
        };
        move_pixels(frame.pixmap_mut(), plan.target, (plan.dx, plan.dy));
        let mut rest: Vec<Rect> = plan
            .damage
            .into_iter()
            .filter_map(|region| pixel_aligned(region, size.0, size.1))
            .collect();
        for region in regions
            .iter()
            .filter_map(|region| pixel_aligned(*region, size.0, size.1))
        {
            outside(region, plan.target, &mut rest);
        }
        let rest = if rest.is_empty() {
            rest
        } else {
            coalesce(rest, MAX_REGIONS)
        };
        self.repaint(frame, list, &rest, background, assets)
    }

    /// Where the pixels can move and what of them must be painted again: a pixel of the target is right after the
    /// move when every command that paints it now painted the pixel it comes from, moved by the scroll, and draws
    /// the same pixels there, or stays in its place and paints both pixels alike.
    fn plan(&mut self, previous: &DisplayList, list: &DisplayList, scroll: Scroll, size: (u32, u32)) -> Option<Plan> {
        let has_backdrop = |list: &DisplayList| list.commands.iter().any(|c| matches!(c.op, Op::Backdrop { .. }));
        if has_backdrop(previous) || has_backdrop(list) {
            return None;
        }
        let (dx, dy) = (scroll.dx as f32, scroll.dy as f32);
        let surface = Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
        let area = scroll.area.intersect(surface.intersect(surface.translated(dx, dy))?)?;
        let target = fully_covered(area, size.0, size.1)?;
        let before: FxHashMap<(&NodeKey, Part), usize> = previous
            .commands
            .iter()
            .enumerate()
            .map(|(index, command)| ((&command.key, command.part), index))
            .collect();
        let mut accounted = vec![false; previous.commands.len()];
        let mut damage = Vec::new();
        let mut found = Diagnostics::default();
        for command in &list.commands {
            let Some(bounds) = command.bounds() else {
                continue;
            };
            let Some(touched) = bounds.intersect(target) else {
                continue;
            };
            let earlier = before
                .get(&(&command.key, command.part))
                .and_then(|&index| Some((index, previous.commands.get(index)?)));
            let Some((index, earlier)) = earlier else {
                damage.push(touched);
                continue;
            };
            if earlier.hash == command.hash {
                let wrong = steady_damage(command, bounds, (dx, dy), size)
                    .unwrap_or_else(|| vec![bounds, bounds.translated(dx, dy)]);
                damage.extend(wrong.into_iter().filter_map(|part| part.intersect(target)));
            } else if !self.follows(earlier, command, (dx, dy), size, &mut found) {
                damage.push(touched);
                continue;
            }
            if let Some(seen) = accounted.get_mut(index) {
                *seen = true;
            }
        }
        for (command, _) in previous.commands.iter().zip(&accounted).filter(|(_, seen)| !**seen) {
            if let Some(touched) = command
                .bounds()
                .and_then(|bounds| bounds.translated(dx, dy).intersect(target))
            {
                damage.push(touched);
            }
        }
        Some(Plan {
            target,
            dx: scroll.dx,
            dy: scroll.dy,
            damage,
        })
    }

    /// Whether `after` is `before` moved by `(dx, dy)` and paints the pixels of the target as `before` painted those
    /// they come from: drawn whole inside its clip at both places, so the clip changes none of its pixels, a fill or
    /// border whose path moved exactly, or a text whose every glyph is blended from coverage kept for its fraction
    /// of a pixel.
    #[expect(clippy::float_cmp, reason = "a move by exactly whole pixels is looked for")]
    fn follows(
        &mut self,
        before: &Command,
        after: &Command,
        (dx, dy): (f32, f32),
        size: (u32, u32),
        found: &mut Diagnostics,
    ) -> bool {
        let moved = |from: Rect, to: Rect| from.translated(dx, dy) == to;
        // A clip with round corners is drawn as a mask, which a copy of moved pixels does not follow.
        if !before.clip_radii.is_square() || !after.clip_radii.is_square() {
            return false;
        }
        match (&before.op, &after.op) {
            (
                Op::Fill { rect, radii, color },
                Op::Fill {
                    rect: to,
                    radii: radii_to,
                    color: color_to,
                },
            ) => {
                let plain = radii.is_square() && is_whole(*rect);
                radii == radii_to
                    && color == color_to
                    && moved(*rect, *to)
                    && unmasked(before.clip, *rect, size)
                    && unmasked(after.clip, *to, size)
                    && (plain
                        || paths_moved(
                            (rounded_corners(*rect, *radii), rounded_corners(*to, *radii)),
                            (dx, dy),
                            size,
                        ))
            }
            (
                Op::Stroke {
                    rect,
                    radii,
                    width,
                    color,
                },
                Op::Stroke {
                    rect: to,
                    radii: radii_to,
                    width: width_to,
                    color: color_to,
                },
            ) => {
                radii == radii_to
                    && width == width_to
                    && color == color_to
                    && moved(*rect, *to)
                    && unmasked(before.clip, *rect, size)
                    && unmasked(after.clip, *to, size)
                    && paths_moved(
                        (ring_corners(*rect, *radii, *width), ring_corners(*to, *radii, *width)),
                        (dx, dy),
                        size,
                    )
            }
            (
                Op::Text {
                    rect,
                    wrap,
                    text,
                    typography,
                    placement,
                    color,
                    spans,
                    raster,
                    decoration,
                    ink,
                },
                Op::Text {
                    rect: to,
                    wrap: wrap_to,
                    text: text_to,
                    typography: typography_to,
                    placement: placement_to,
                    color: color_to,
                    spans: spans_to,
                    raster: raster_to,
                    decoration: decoration_to,
                    ink: ink_to,
                },
            ) => {
                let alike = wrap == wrap_to
                    && text == text_to
                    && typography == typography_to
                    && placement == placement_to
                    && color == color_to
                    && spans == spans_to
                    && raster == raster_to
                    && ink == ink_to
                    && decoration.is_none()
                    && decoration_to.is_none();
                let (Some(clip_from), Some(clip_to)) = (before.bounds(), after.bounds()) else {
                    return false;
                };
                alike && moved(*rect, *to) && {
                    let shaped = self
                        .text
                        .with(|engine| engine.shape_placed(text, typography, (to.width, to.height, *wrap), *placement));
                    let (inside_from, inside_to) = (
                        fully_covered(clip_from, size.0, size.1),
                        fully_covered(clip_to, size.0, size.1),
                    );
                    shaped.runs.iter().all(|run| {
                        run.glyphs.iter().all(|glyph| {
                            let key = (glyph.id, run.font_size, raster.hinting);
                            let Some(outline) = self.outlines.get(&run.face, key, found) else {
                                return true;
                            };
                            let bounds = outline.path.bounds();
                            let from = glyph_origin(rect.x + glyph.x, rect.y + glyph.y, raster.position);
                            let at = glyph_origin(to.x + glyph.x, to.y + glyph.y, raster.position);
                            let inked = |(x, y): (f32, f32)| {
                                Rect::new(bounds.x() + x, bounds.y() + y, bounds.width(), bounds.height())
                            };
                            let shown = (
                                shows(inked(from), Some(clip_from), size),
                                shows(inked(at), Some(clip_to), size),
                            );
                            match shown {
                                (false, false) => true,
                                (true, true) => {
                                    at == (from.0 + dx, from.1 + dy)
                                        && needs_no_mask(inside_from, inked(from))
                                        && needs_no_mask(inside_to, inked(at))
                                        && movable(outline.grain, bounds, from, size)
                                        && movable(outline.grain, bounds, at, size)
                                }
                                _ => false,
                            }
                        })
                    })
                }
            }
            _ => false,
        }
    }
}

/// Whether a shape within `bounds` under `clip` is drawn without a mask.
fn unmasked(clip: Option<Rect>, bounds: Rect, (width, height): (u32, u32)) -> bool {
    clip.is_none_or(|clip| needs_no_mask(fully_covered(clip, width, height), bounds))
}

/// Whether tiny-skia scans the same coverage for `after` as for `before`, moved by `(dx, dy)`: both a pixel inside
/// the surface, every point of `after` that of `before` moved by exactly that many 1/256 pixels of its anti-aliasing
/// grid, where its edges start from the points truncated, and all after is integer arithmetic on them.
fn paths_moved(
    (before, after): (Option<Path>, Option<Path>),
    (dx, dy): (f32, f32),
    (width, height): (u32, u32),
) -> bool {
    let (Some(before), Some(after)) = (before, after) else {
        return false;
    };
    let inside = |bounds: tiny_skia::Rect| {
        bounds.left() >= 1.0
            && bounds.top() >= 1.0
            && bounds.right() + 1.0 <= width as f32
            && bounds.bottom() + 1.0 <= height as f32
    };
    let grid = |value: f32| (value * GRID) as i64;
    let (by_x, by_y) = ((dx * GRID) as i64, (dy * GRID) as i64);
    inside(before.bounds())
        && inside(after.bounds())
        && before.verbs() == after.verbs()
        && before.points().len() == after.points().len()
        && (before.points().iter().zip(after.points()))
            .all(|(point, moved)| grid(moved.x) - grid(point.x) == by_x && grid(moved.y) - grid(point.y) == by_y)
}

/// What a command drawn at the same place in both frames leaves wrong after the move, around its pixel-aligned
/// `bounds` at both places. A moved pixel is right for it only where the command paints that pixel and the one it
/// comes from alike: both whole pixels of a fill away from its round corners, or both deep inside a border, which it
/// leaves alone. Everything else it paints, or painted where a pixel comes from, is painted again. `None` when that
/// is not known.
fn steady_damage(command: &Command, bounds: Rect, (dx, dy): (f32, f32), size: (u32, u32)) -> Option<Vec<Rect>> {
    if !command.clip_radii.is_square() {
        return None;
    }
    let bounds = pixel_aligned(bounds, size.0, size.1)?;
    let (even, radii, rect) = match command.op {
        Op::Fill { rect, radii, .. } => {
            let painted = match command.clip {
                Some(clip) => rect.intersect(clip),
                None => Some(rect),
            };
            (
                painted.and_then(|painted| fully_covered(painted, size.0, size.1)),
                radii,
                rect,
            )
        }
        Op::Stroke { rect, radii, width, .. } => {
            let inset = width / 2.0 + radii.array().into_iter().fold(0.0, f32::max) + 1.0;
            let hole = Rect::new(
                rect.x + inset,
                rect.y + inset,
                rect.width - 2.0 * inset,
                rect.height - 2.0 * inset,
            );
            let hole = (hole.width > 0.0 && hole.height > 0.0).then_some(hole);
            (
                hole.and_then(|hole| fully_covered(hole, size.0, size.1)),
                Radii::ZERO,
                rect,
            )
        }
        _ => return None,
    };
    let moved = bounds.translated(dx, dy);
    let mut wrong = Vec::new();
    // A straight side is the same in every row along a move down or up (in every column along one sideways), so
    // across such a move the whole width (height) of the bounds is alike; along it only where both ends are even.
    let alike = even.and_then(|even| {
        let both = even.intersect(even.translated(dx, dy))?;
        Some(match (dx == 0.0, dy == 0.0) {
            (true, _) => Rect::new(bounds.x, both.y, bounds.width, both.height),
            (_, true) => Rect::new(both.x, bounds.y, both.width, bounds.height),
            _ => both,
        })
    });
    match alike {
        Some(alike) => {
            outside(bounds, alike, &mut wrong);
            outside(moved, alike, &mut wrong);
        }
        None => wrong.extend([bounds, moved]),
    }
    let radius = radii.array().into_iter().fold(0.0, f32::max);
    if radius > 0.0 {
        let side = radius + 2.0;
        let (left, top) = (rect.x - 1.0, rect.y - 1.0);
        let (right, bottom) = (rect.right() + 1.0 - side, rect.bottom() + 1.0 - side);
        let corners = [(left, top), (right, top), (left, bottom), (right, bottom)]
            .into_iter()
            .filter_map(|(x, y)| pixel_aligned(Rect::new(x, y, side, side), size.0, size.1));
        for corner in corners {
            wrong.extend([corner, corner.translated(dx, dy)]);
        }
    }
    Some(wrong)
}

/// The parts of `region` outside `cut`, both of whole pixels.
fn outside(region: Rect, cut: Rect, into: &mut Vec<Rect>) {
    let Some(shared) = region.intersect(cut) else {
        into.push(region);
        return;
    };
    let (rows, columns) = bands(region, shared);
    into.extend(rows.into_iter().chain(columns).flatten());
}

/// The bands of `region` above and below `inner` (whole rows), and those left and right of it.
fn bands(region: Rect, inner: Rect) -> ([Option<Rect>; 2], [Option<Rect>; 2]) {
    let band = |rect: Rect| (!rect.is_empty()).then_some(rect);
    let rows = [
        band(Rect::new(region.x, region.y, region.width, inner.y - region.y)),
        band(Rect::new(
            region.x,
            inner.bottom(),
            region.width,
            region.bottom() - inner.bottom(),
        )),
    ];
    let columns = [
        band(Rect::new(region.x, inner.y, inner.x - region.x, inner.height)),
        band(Rect::new(
            inner.right(),
            inner.y,
            region.right() - inner.right(),
            inner.height,
        )),
    ];
    (rows, columns)
}

/// Moves the pixels that end in `target`, of whole pixels inside the pixmap, by `(dx, dy)`.
fn move_pixels(pixmap: &mut Pixmap, target: Rect, (dx, dy): (i32, i32)) {
    let stride = pixmap.width() as usize * 4;
    let data = pixmap.data_mut();
    let (left, top) = (target.x as usize, target.y as usize);
    let (width, height) = (target.width as usize * 4, target.height as usize);
    let Some(from_left) = left.checked_add_signed(-(dx as isize)) else {
        return;
    };
    let mut move_row = |row: usize| {
        let Some(from_row) = (top + row).checked_add_signed(-(dy as isize)) else {
            return;
        };
        let (from, to) = (from_row * stride + from_left * 4, (top + row) * stride + left * 4);
        if from.max(to) + width <= data.len() {
            data.copy_within(from..from + width, to);
        }
    };
    // Down, the rows below are written first, so a row is read before it is written over.
    if dy > 0 {
        (0..height).rev().for_each(&mut move_row);
    } else {
        (0..height).for_each(move_row);
    }
}

#[cfg(test)]
#[path = "scrolled_tests.rs"]
mod tests;
