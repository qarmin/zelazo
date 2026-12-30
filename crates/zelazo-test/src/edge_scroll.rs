//! A drag held near the edge of the box it started in, or past it, scrolls that box: a row carried to a place that is
//! not in view (`Element::drag_scrolls_at_edges`), text selected past what is shown.

use zelazo_ir::{EventKind, Node, NodeKey, Overflow, Role};
use zelazo_layout::{Point, Rect};

use crate::{clock::FRAME_MS, error::HarnessError, harness::HarnessCore};

/// How far inside the edge the scrolling starts, slowest there.
const EDGE: f32 = 24.0;
/// Of a low box the edges take no more than this part each, so there is a middle that rests.
const EDGE_PART: f32 = 0.25;
/// Pixels a second for each pixel past the start of the edge.
const SPEED: f32 = 10.0;
const MAX_SPEED: f32 = 1500.0;
/// The longest step, so that a window that stood still for a moment does not jump.
const MAX_STEP_MS: u64 = 50;

/// A drag that scrolls the box under it, and when it last did.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EdgeScroll {
    last_ms: u64,
}

impl HarnessCore {
    /// After a step of a drag from `pressed`: scrolls from now on while the pointer is at an edge.
    pub(crate) fn watch_edges(&mut self, pressed: &NodeKey) {
        let Some(point) = self.pointer else {
            return;
        };
        if self.edge_target(pressed, point).is_none() {
            self.edge_scroll = None;
        } else if self.edge_scroll.is_none() {
            self.edge_scroll = Some(EdgeScroll {
                last_ms: self.runtime.clock().now_ms(),
            });
        }
    }

    pub(crate) fn next_edge_ms(&self) -> Option<u64> {
        self.edge_scroll.map(|edge| edge.last_ms + FRAME_MS)
    }

    /// Scrolls by what the clock went since the last step, and tells the dragged node where the pointer is in it now.
    pub(crate) fn scroll_at_edge(&mut self) -> Result<(), HarnessError> {
        let now = self.runtime.clock().now_ms();
        let Some(edge) = self.edge_scroll.as_mut().filter(|edge| edge.last_ms < now) else {
            return Ok(());
        };
        let elapsed = (now - edge.last_ms).min(MAX_STEP_MS) as f32 / 1000.0;
        edge.last_ms = now;
        let target = self
            .tracker
            .pressed()
            .cloned()
            .zip(self.pointer)
            .and_then(|(pressed, point)| Some((point, self.edge_target(&pressed, point)?)));
        let Some((point, target)) = target else {
            self.edge_scroll = None;
            return Ok(());
        };
        self.note_slide(&target.key);
        let from = self.runtime.ui().scroll.get(&target.key).copied().unwrap_or_default();
        let (dx, dy) = target.speed;
        let to = |from: f64, speed: f32, max: f32| (from + f64::from(speed * elapsed)).clamp(0.0, f64::from(max));
        let (x, y) = (to(from.x, dx, target.max.0), to(from.y, dy, target.max.1));
        self.scroll_to(&target.key, x, y)?;
        self.drag_to(point.x, point.y)?;
        Ok(())
    }

    /// The wheel moved a box during a drag that may scroll it: the dragged node is told where the pointer is in it now,
    /// and what is carried is over another node.
    pub(crate) fn repeat_drag(&mut self) -> Result<(), HarnessError> {
        let Some(point) = self.pointer.filter(|_| self.dragged) else {
            return Ok(());
        };
        let pressed = self.tracker.pressed().and_then(|key| self.runtime.node().find(key));
        if pressed.is_some_and(|node| node.listens.contains(EventKind::DragScroll)) {
            self.drag_to(point.x, point.y)?;
        } else if self.carrying() {
            self.carry_move(point)?;
        }
        Ok(())
    }

    /// The innermost box around the pressed node, or that node itself, that can scroll the way the pointer pulls it; for
    /// a node none of them scrolls, the box inside it: a list wrapped in what hears a rubber band. What is dragged in a
    /// table beside its rows, a header, scrolls the rows sideways; the table itself dragged from its rows, by a rubber
    /// band, every way.
    ///
    /// What is carried pulls the boxes around what takes it under the pointer first, and the ones it came from only while
    /// the pointer is over them or straight past an edge of theirs: elsewhere they would scroll unseen.
    fn edge_target(&self, pressed: &NodeKey, point: Point) -> Option<Target> {
        let over = self.carried_over().map_or_else(Vec::new, |over| self.lineage(over));
        if let Some(target) = over.iter().rev().find_map(|node| self.pulled(node, point)) {
            return Some(target);
        }
        let root = self.runtime.node();
        let mut lineage = self.lineage(pressed);
        if lineage.is_empty() && self.carry_scrolls() {
            let left = self.press_chain.iter().find(|key| root.find(key).is_some())?;
            lineage = self.lineage(left);
        }
        let node = lineage.last()?;
        if self.is_carried(pressed) && !node.listens.contains(EventKind::DragScroll) && !self.carry_scrolls() {
            return None;
        }
        let layout = self.hit_layout()?;
        let pulled = |node: &Node| self.pulled(node, point);
        let table = lineage.iter().rev().find(|node| node.role == Role::Table);
        if let Some(rows) = table.and_then(|table| table.children.iter().find(|child| scrolls_sideways(child)))
            && lineage.iter().all(|node| node.key != rows.key)
        {
            let began = self.press_start.as_ref()?.at;
            if node.role == Role::Table && layout.get(&rows.key).is_some_and(|rows| rows.rect.contains(began)) {
                return pulled(rows);
            }
            let gone = point.x - began.x;
            return pulled(rows)
                .map(|target| Target {
                    speed: (target.speed.0, 0.0),
                    ..target
                })
                .filter(|target| target.speed.0 * gone > 0.0);
        }
        let around = lineage.iter().rev().find_map(|node| pulled(node));
        around.or_else(|| {
            let mut inside = None;
            node.visit_indexed(|node, _| {
                if inside.is_none() {
                    inside = pulled(node);
                }
            });
            inside
        })
    }

    /// How the pointer at `point` pulls this box, if it can scroll that way.
    fn pulled(&self, node: &Node, point: Point) -> Option<Target> {
        let layout = self.hit_layout()?;
        let placed = layout.get(&node.key)?;
        let range = placed.scroll_range();
        if range.width <= 0.0 && range.height <= 0.0 {
            return None;
        }
        let point = layout.drawn(placed.index).map_or(point, |drawn| drawn.back(point));
        let at = self.runtime.ui().scroll.get(&node.key).copied().unwrap_or_default();
        let (mut dx, mut dy) = pull(placed.rect, point);
        if self.carrying() {
            let rect = placed.rect;
            if point.y < rect.y || point.y > rect.bottom() {
                dx = 0.0;
            }
            if point.x < rect.x || point.x > rect.right() {
                dy = 0.0;
            }
        }
        let speed = (able(dx, at.x, range.width), able(dy, at.y, range.height));
        (speed != (0.0, 0.0)).then(|| Target {
            key: node.key.clone(),
            speed,
            max: (range.width, range.height),
        })
    }
}

fn scrolls_sideways(node: &Node) -> bool {
    matches!(node.layout.overflow_x, Overflow::Scroll | Overflow::ScrollHidden)
}

struct Target {
    key: NodeKey,
    /// Pixels a second.
    speed: (f32, f32),
    max: (f32, f32),
}

/// The speed that is left where the box is at its end that way.
fn able(speed: f32, at: f64, max: f32) -> f32 {
    let room = if speed < 0.0 { at > 0.0 } else { at < f64::from(max) };
    if room { speed } else { 0.0 }
}

/// How fast a pointer at `point` pulls a box, on each axis.
fn pull(rect: Rect, point: Point) -> (f32, f32) {
    let along = |at: f32, start: f32, length: f32| {
        let edge = EDGE.min(length * EDGE_PART);
        let before = start + edge - at;
        let after = at - (start + length - edge);
        let past = if before > 0.0 { -before } else { after.max(0.0) };
        (past * SPEED).clamp(-MAX_SPEED, MAX_SPEED)
    };
    (along(point.x, rect.x, rect.width), along(point.y, rect.y, rect.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_further_past_the_edge_the_faster_up_to_a_limit() {
        let rect = Rect::new(10.0, 100.0, 200.0, 300.0);
        let at = |y: f32| pull(rect, Point { x: 100.0, y }).1;
        assert_eq!(at(250.0), 0.0);
        assert_eq!((at(114.0), at(386.0)), (-100.0, 100.0));
        assert_eq!((at(90.0), at(410.0)), (-340.0, 340.0));
        assert_eq!((at(-900.0), at(9000.0)), (-MAX_SPEED, MAX_SPEED));
    }

    #[test]
    fn a_low_box_keeps_a_middle_that_rests() {
        let rect = Rect::new(0.0, 0.0, 200.0, 40.0);
        assert_eq!(pull(rect, Point { x: 100.0, y: 20.0 }), (0.0, 0.0));
        assert_eq!(pull(rect, Point { x: 100.0, y: 35.0 }).1, 50.0);
    }

    #[test]
    fn a_box_at_its_end_is_not_pulled_further() {
        assert_eq!((able(5.0, 100.0, 100.0), able(-5.0, 0.0, 100.0)), (0.0, 0.0));
        assert_eq!((able(5.0, 99.0, 100.0), able(-5.0, 1.0, 100.0)), (5.0, -5.0));
    }
}
