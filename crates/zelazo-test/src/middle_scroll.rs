//! Scrolling by the middle button as on Windows: a press marks a place, and the box under it scrolls towards the pointer,
//! faster the further the pointer is from the mark. A button held that long scrolls until it is let go; a click
//! scrolls until the next press, a key, the wheel, or the pointer leaves the window.

use zelazo_ir::NodeKey;
use zelazo_layout::{Point, Rect};
use zelazo_scene::{Command, DisplayList, Op, Part, Radii};
use zelazo_theme::Color;

use crate::{cause::Reason, clock::FRAME_MS, error::HarnessError, harness::HarnessCore};

/// How far from the mark, in units of layout, the pointer scrolls nothing, and a hand that shakes has only clicked.
const REST: f32 = 15.0;
/// Pixels a second at `SPEED * distance ^ CURVE`: 200 at 100 units from the mark, 900 at 200 (the curve of Chromium).
const SPEED: f32 = 0.008;
const CURVE: f32 = 2.2;
/// The longest step, so that a window that stood still for a moment does not jump.
const MAX_STEP_MS: u64 = 50;

const MARK_KEY: &str = "zelazo-middle-scroll";
const MARK_RADIUS: f32 = 14.0;
const MARK_BORDER: f32 = 1.0;
const DOT_RADIUS: f32 = 2.0;
/// From the middle of the mark to the tip of an arrow, and to its base.
const ARROW_TIP: f32 = 10.0;
const ARROW_BASE: f32 = 6.0;
const ARROW_HALF_WIDTH: f32 = 4.0;

/// A box that scrolls towards the pointer.
#[derive(Clone, Debug)]
pub(crate) struct MiddleScroll {
    key: NodeKey,
    mark: Point,
    pointer: Point,
    /// The button that began it is down.
    held: bool,
    /// Since when, or since the last step, the pointer is away from the mark.
    last_ms: Option<u64>,
}

impl MiddleScroll {
    fn speed(&self) -> (f32, f32) {
        (along(self.pointer.x - self.mark.x), along(self.pointer.y - self.mark.y))
    }
}

/// Pixels a second for a pointer this far from the mark on one axis.
fn along(away: f32) -> f32 {
    if away.abs() < REST {
        0.0
    } else {
        (SPEED * away.abs().powf(CURVE)).copysign(away)
    }
}

/// Whether a box at `at` of `max` can go on this way.
fn has_way(speed: f32, at: f64, max: f64) -> bool {
    (speed < 0.0 && at > 0.0) || (speed > 0.0 && at < max)
}

impl HarnessCore {
    /// A press of the middle button scrolls the box under it where no node and no text field takes that press; off by
    /// default, and in a window as `WindowOptions::middle_scroll` says.
    pub fn set_middle_scrolls(&mut self, on: bool) {
        self.middle_scrolls = on;
        if !on {
            self.end_middle_scroll();
        }
    }

    /// The box that scrolls towards the pointer since a press of the middle button.
    pub fn middle_scrolling(&self) -> Option<&NodeKey> {
        self.middle_scroll.as_ref().map(|scroll| &scroll.key)
    }

    /// The middle button that began it is still down.
    pub fn middle_scroll_held(&self) -> bool {
        self.middle_scroll.as_ref().is_some_and(|scroll| scroll.held)
    }

    /// The innermost box under `point` that has somewhere to scroll begins to follow the pointer.
    pub(crate) fn start_middle_scroll(&mut self, point: Point) {
        if !self.middle_scrolls || self.tracker.pressed().is_some() || self.held_button.is_some() {
            return;
        }
        let Some(layout) = self.hit_layout() else {
            return;
        };
        let scrolls = layout.hit_chain(point).into_iter().find(|placed| {
            let range = placed.scroll_range();
            range.width > 0.0 || range.height > 0.0
        });
        let Some(key) = scrolls.map(|placed| placed.key.clone()) else {
            return;
        };
        self.ground(&key);
        self.pointer = Some(point);
        self.middle_scroll = Some(MiddleScroll {
            key,
            mark: point,
            pointer: point,
            held: true,
            last_ms: None,
        });
        self.dirty.add(Reason::Pointer);
    }

    /// Whether something scrolled towards the pointer until now.
    pub(crate) fn end_middle_scroll(&mut self) -> bool {
        let Some(ended) = self.middle_scroll.take() else {
            return false;
        };
        let (x, y) = ended.speed();
        // Pages come to rest on one of them.
        self.rest_after_wheel(&ended.key, (f64::from(x), f64::from(y)));
        self.dirty.add(Reason::Pointer);
        true
    }

    /// The middle button went up: a press that went away from its mark is over, a click scrolls on.
    pub(crate) fn release_middle_scroll(&mut self, point: Option<Point>) -> Result<(), HarnessError> {
        if let Some(point) = point {
            self.middle_scroll_to(point);
        }
        let Some(scroll) = self.middle_scroll.as_mut().filter(|scroll| scroll.held) else {
            return Ok(());
        };
        scroll.held = false;
        if scroll.speed() == (0.0, 0.0) {
            return Ok(());
        }
        self.end_middle_scroll();
        self.hover_where_it_is()
    }

    /// What came under the pointer meanwhile is hovered now.
    pub(crate) fn hover_where_it_is(&mut self) -> Result<(), HarnessError> {
        match self.pointer.take() {
            Some(point) => self.hover((point.x, point.y)),
            None => Ok(()),
        }
    }

    /// The pointer moved; whether it steers a box, and nothing under it is hovered or told.
    pub(crate) fn middle_scroll_to(&mut self, point: Point) -> bool {
        let now = self.runtime.clock().now_ms();
        let Some(scroll) = &mut self.middle_scroll else {
            return false;
        };
        // A window repeats the place of a resting pointer.
        if scroll.pointer == point {
            return true;
        }
        scroll.pointer = point;
        scroll.last_ms = match scroll.speed() {
            (0.0, 0.0) => None,
            _ => scroll.last_ms.or(Some(now)),
        };
        self.pointer = Some(point);
        true
    }

    pub(crate) fn next_middle_scroll_ms(&self) -> Option<u64> {
        Some(self.middle_scroll.as_ref()?.last_ms? + FRAME_MS)
    }

    /// Scrolls by what the clock went since the last step.
    pub(crate) fn scroll_by_middle(&mut self) -> Result<(), HarnessError> {
        let now = self.runtime.clock().now_ms();
        let Some(scroll) = &mut self.middle_scroll else {
            return Ok(());
        };
        let Some(last) = scroll.last_ms.filter(|last| *last < now) else {
            return Ok(());
        };
        scroll.last_ms = Some(now);
        let elapsed = (now - last).min(MAX_STEP_MS) as f32 / 1000.0;
        let (key, (dx, dy)) = (scroll.key.clone(), scroll.speed());
        let range = self
            .hit_layout()
            .and_then(|layout| layout.get(&key))
            .map(zelazo_layout::NodeLayout::scroll_range);
        let Some(range) = range.filter(|_| self.runtime.node().find(&key).is_some()) else {
            self.end_middle_scroll();
            return Ok(());
        };
        let by = (dx * elapsed, dy * elapsed);
        if self.scroll_if_moves(&key, by, (range.width, range.height))?.is_some() {
            self.note_slide(&key);
        } else if let Some(scroll) = &mut self.middle_scroll {
            // At its end: no more frames, until the pointer moves or the content grows.
            scroll.last_ms = None;
        }
        Ok(())
    }

    /// Draws the mark over everything, in the list's physical pixels: a disc with an arrow for each way the box scrolls.
    pub(crate) fn draw_middle_scroll(&mut self, list: &mut DisplayList, layout: &zelazo_layout::Layout) {
        let Some(scroll) = &self.middle_scroll else {
            return;
        };
        let Some(placed) = layout.get(&scroll.key) else {
            self.middle_scroll = None;
            return;
        };
        let range = placed.scroll_range();
        let at = self.runtime.ui().scroll.get(&scroll.key).copied().unwrap_or_default();
        let (dx, dy) = scroll.speed();
        if scroll.last_ms.is_none() && (has_way(dx, at.x, range.width) || has_way(dy, at.y, range.height)) {
            let now = self.runtime.clock().now_ms();
            if let Some(scroll) = &mut self.middle_scroll {
                scroll.last_ms = Some(now);
            }
        }
        let mark = self
            .middle_scroll
            .as_ref()
            .map_or_else(Point::default, |scroll| scroll.mark);
        let theme = self.runtime.theme();
        let color = |name: &str, or: Color| theme.color.get(name).copied().unwrap_or(or);
        let (surface, ink) = (
            color("surface", Color::rgb(0, 0, 0)),
            color("on_surface", Color::rgb(255, 255, 255)),
        );
        let scale = self.scale;
        let disc = |radius: f32| {
            let rect = Rect::new(
                (mark.x - radius) * scale,
                (mark.y - radius) * scale,
                2.0 * radius * scale,
                2.0 * radius * scale,
            );
            (rect, Radii::all(radius * scale))
        };
        let mut draw = |part: Part, op: Op| {
            let command = Command::new(NodeKey::from(MARK_KEY), part, None, op);
            list.commands.push(std::sync::Arc::new(command));
        };
        let (rect, radii) = disc(MARK_RADIUS);
        draw(
            Part::Fill,
            Op::Fill {
                rect,
                radii,
                color: surface,
            },
        );
        let width = MARK_BORDER * scale;
        draw(
            Part::Border,
            Op::Stroke {
                rect,
                radii,
                width,
                color: ink,
            },
        );
        let (rect, radii) = disc(DOT_RADIUS);
        draw(
            Part::Content,
            Op::Fill {
                rect,
                radii,
                color: ink,
            },
        );
        let ways = [
            (range.height > 0.0, (0.0, -1.0)),
            (range.height > 0.0, (0.0, 1.0)),
            (range.width > 0.0, (-1.0, 0.0)),
            (range.width > 0.0, (1.0, 0.0)),
        ];
        for (_, way) in ways.into_iter().filter(|(scrolls, _)| *scrolls) {
            let (points, rect) = arrow(mark, way, scale);
            draw(
                Part::Content,
                Op::Polygon {
                    rect,
                    points,
                    color: ink,
                },
            );
        }
    }
}

/// A triangle beside the middle of the mark that points `way`, and what holds it.
fn arrow(mark: Point, (x, y): (f32, f32), scale: f32) -> (Vec<[f32; 2]>, Rect) {
    let corner = |along: f32, across: f32| {
        [
            (mark.x + x * along + y * across) * scale,
            (mark.y + y * along + x * across) * scale,
        ]
    };
    let points = [
        corner(ARROW_TIP, 0.0),
        corner(ARROW_BASE, ARROW_HALF_WIDTH),
        corner(ARROW_BASE, -ARROW_HALF_WIDTH),
    ];
    let bounds = points
        .iter()
        .skip(1)
        .fold((points[0], points[0]), |(least, most), &[x, y]| {
            ([least[0].min(x), least[1].min(y)], [most[0].max(x), most[1].max(y)])
        });
    let ([left, top], [right, bottom]) = bounds;
    let rect = Rect::new(left, top, right - left, bottom - top);
    (points.to_vec(), rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_further_from_the_mark_the_faster_and_near_it_not_at_all() {
        assert_eq!((along(0.0), along(14.9), along(-14.9)), (0.0, 0.0, 0.0));
        assert!((along(100.0) - 201.0).abs() < 1.0, "{}", along(100.0));
        assert!((along(-200.0) + 923.0).abs() < 1.0, "{}", along(-200.0));
    }

    #[test]
    fn an_arrow_points_its_way_within_the_disc() {
        let mark = Point { x: 50.0, y: 50.0 };
        let (points, rect) = arrow(mark, (0.0, -1.0), 2.0);
        assert_eq!(points[0], [100.0, 80.0]);
        assert_eq!(rect, Rect::new(92.0, 80.0, 16.0, 8.0));
        assert_eq!(arrow(mark, (1.0, 0.0), 2.0).1, Rect::new(112.0, 92.0, 8.0, 16.0));
    }
}
