//! The pointer on its way from an item into the submenu open beside it (`Anchor::bridge`), straight across the items
//! between them: they are not hovered, so the submenu stays open.

use zelazo_ir::{Node, Placement};
use zelazo_layout::{Point, Rect};

use crate::{HarnessError, harness::HarnessCore};

/// How long the pointer may stay on the way without coming closer before what is under it is hovered.
const WAIT_MS: u64 = 300;
/// How far beside the corners of the submenu the pointer may be heading: a hand draws no straight lines.
const SLACK: f32 = 8.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Crossing {
    /// Where the pointer last was over the item.
    from: Point,
    /// The corners of the submenu that face the item.
    near: [Point; 2],
    /// The least distance from the facing side so far.
    closest: f32,
    due_ms: u64,
}

/// The ends of the side of `submenu` that faces `item`, a little further apart; `None` when they overlap.
fn facing_side(item: Rect, submenu: Rect) -> Option<[Point; 2]> {
    let (top, bottom) = (submenu.y - SLACK, submenu.bottom() + SLACK);
    let (left, right) = (submenu.x - SLACK, submenu.right() + SLACK);
    let upright = |x| [Point { x, y: top }, Point { x, y: bottom }];
    let level = |y| [Point { x: left, y }, Point { x: right, y }];
    if submenu.x >= item.right() {
        Some(upright(submenu.x))
    } else if submenu.right() <= item.x {
        Some(upright(submenu.right()))
    } else if submenu.y >= item.bottom() {
        Some(level(submenu.y))
    } else if submenu.bottom() <= item.y {
        Some(level(submenu.bottom()))
    } else {
        None
    }
}

/// Which side of the line from `a` to `b` the point is on, by the sign.
fn turn(a: Point, b: Point, point: Point) -> f32 {
    (b.x - a.x) * (point.y - a.y) - (b.y - a.y) * (point.x - a.x)
}

impl Crossing {
    fn holds(&self, point: Point) -> bool {
        let [first, second] = self.near;
        let turns = [
            turn(self.from, first, point),
            turn(first, second, point),
            turn(second, self.from, point),
        ];
        turns.iter().all(|&turn| turn >= 0.0) || turns.iter().all(|&turn| turn <= 0.0)
    }

    fn distance(&self, point: Point) -> f32 {
        let [first, second] = self.near;
        let length = (second.x - first.x).hypot(second.y - first.y);
        (turn(first, second, point) / length).abs()
    }
}

impl HarnessCore {
    /// Whether the pointer that came to `point` is on its way into an open submenu, so that the hover stays with the
    /// item it left.
    pub(crate) fn crosses(&mut self, point: Point) -> bool {
        let now = self.runtime.clock().now_ms();
        if self.tracker.pressed().is_some() || self.held_button.is_some() {
            return false;
        }
        let Some(mut crossing) = self.crossing.or_else(|| self.starts_crossing(point)) else {
            return false;
        };
        let distance = crossing.distance(point);
        if distance < crossing.closest {
            crossing.closest = distance;
            crossing.due_ms = now + WAIT_MS;
        }
        let holds = crossing.holds(point) && now < crossing.due_ms;
        self.crossing = holds.then_some(crossing);
        holds
    }

    fn starts_crossing(&self, point: Point) -> Option<Crossing> {
        let from = self.pointer?;
        let layout = self.hit_layout()?;
        let line = self.runtime.node().lineage(self.under.as_ref()?);
        let submenu_of = |node: &Node| {
            let bridged = |child: &&Node| matches!(child.placement, Placement::Anchored(anchor) if anchor.bridge);
            let submenu = node.children.iter().find(bridged)?;
            Some((layout.get(&node.key)?.rect, layout.get(&submenu.key)?.rect))
        };
        let (item, submenu) = line.into_iter().rev().find_map(submenu_of)?;
        if !item.contains(from) || item.contains(point) || submenu.contains(point) {
            return None;
        }
        Some(Crossing {
            from,
            near: facing_side(item, submenu)?,
            closest: f32::INFINITY,
            due_ms: 0,
        })
    }

    pub(crate) fn next_crossing_ms(&self) -> Option<u64> {
        self.crossing.map(|crossing| crossing.due_ms)
    }

    /// Hovers what is under a pointer that stopped on its way.
    pub(crate) fn end_crossing(&mut self) -> Result<(), HarnessError> {
        let now = self.runtime.clock().now_ms();
        if self.crossing.is_none_or(|crossing| now < crossing.due_ms) {
            return Ok(());
        }
        self.crossing = None;
        match self.pointer {
            Some(point) => self.hover((point.x, point.y)),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_leads_to_the_side_that_faces_the_item() {
        let item = Rect::new(100.0, 100.0, 100.0, 20.0);
        let from = Point { x: 150.0, y: 110.0 };
        let on_the_way = |submenu, x, y| {
            let crossing = Crossing {
                from,
                near: facing_side(item, submenu).unwrap(),
                closest: f32::INFINITY,
                due_ms: 0,
            };
            crossing.holds(Point { x, y })
        };
        let right = Rect::new(204.0, 100.0, 80.0, 100.0);
        assert!(on_the_way(right, 180.0, 140.0), "down and to the right");
        assert!(!on_the_way(right, 150.0, 140.0), "straight down");
        assert!(!on_the_way(right, 120.0, 112.0), "away");
        let left = Rect::new(10.0, 100.0, 80.0, 100.0);
        assert!(on_the_way(left, 120.0, 140.0) && !on_the_way(left, 180.0, 140.0));
        let above = Rect::new(100.0, 10.0, 200.0, 80.0);
        assert!(on_the_way(above, 180.0, 95.0) && !on_the_way(above, 180.0, 130.0));
        assert!(facing_side(item, item).is_none());
    }
}
