//! A drag past the end of a box that scrolls elastically (`Pan::ElasticScroll`): the scroll offset stops at the end,
//! and the content is drawn pulled on by half of what the finger went past it; let go, it springs back on the
//! application's clock. Only the drawing moves, so layout, the scroll bar, `scroll_info` and the `Scroll` events
//! keep the offset at the end.

use std::collections::HashSet;

use zelazo_behavior::Spring;
use zelazo_ir::{Node, NodeKey, Pan};
use zelazo_layout::{Drawn, Layout, NodeLayout, Rect};
use zelazo_scene::DisplayList;

use crate::{cause::Reason, error::HarnessError, harness::HarnessCore};

/// How often a spring moves, on the application's clock.
const FRAME_MS: u64 = 16;

/// How far the content of `key` is pulled past its end, per axis: positive past the far end (the content drawn
/// moved up or left), negative past the start.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Overshoot {
    key: NodeKey,
    /// How far the finger went past the end; the content follows by half.
    pull: (f32, f32),
    /// Springing back since a moment of the clock: from where it was then, at what speed (units per second).
    spring: Option<Springs>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Springs {
    start_ms: u64,
    /// When the next frame of it is due.
    next_ms: u64,
    x: Spring,
    y: Spring,
}

impl Springs {
    fn new(start_ms: u64, from: (f32, f32), speed: (f32, f32)) -> Self {
        let axis = |from: f32, speed: f32| Spring::new(f64::from(from), f64::from(speed), start_ms);
        Self {
            start_ms,
            next_ms: start_ms,
            x: axis(from.0, speed.0),
            y: axis(from.1, speed.1),
        }
    }

    fn at(self, now_ms: u64) -> (f32, f32) {
        (self.x.at(now_ms) as f32, self.y.at(now_ms) as f32)
    }

    fn at_rest(self, now_ms: u64) -> bool {
        self.x.settled(now_ms) && self.y.settled(now_ms)
    }
}

impl Overshoot {
    pub(crate) fn key(&self) -> &NodeKey {
        &self.key
    }

    /// How far the content is drawn past its end at `now_ms`, in units of layout.
    fn shown(&self, now_ms: u64) -> (f32, f32) {
        match self.spring {
            None => (self.pull.0 / 2.0, self.pull.1 / 2.0),
            Some(spring) => spring.at(now_ms),
        }
    }
}

/// Whether the box asked to be pulled past its ends.
pub(crate) fn is_elastic(root: &Node, placed: &NodeLayout) -> bool {
    matches!(
        root.at_idx(placed.path.idx()).map(|node| &node.pan),
        Some(Pan::ElasticScroll { .. })
    )
}

impl HarnessCore {
    /// A drag by `(dx, dy)` of content (positive scrolls on): the innermost elastic one of `boxes` takes
    /// what it can scroll along an axis it scrolls on, and what goes past its end pulls it; returns that box and the
    /// part of the drag left for the boxes around it.
    pub(crate) fn elastic_drag(
        &mut self,
        boxes: &[NodeKey],
        (dx, dy): (f32, f32),
    ) -> Result<(Option<NodeKey>, (f32, f32)), HarnessError> {
        let found = self.hit_layout().and_then(|layout| {
            let root = self.runtime.node();
            boxes
                .iter()
                .filter_map(|key| layout.get(key))
                .find(|placed| is_elastic(root, placed))
                .map(|placed| (placed.key.clone(), placed.scroll_range()))
        });
        let Some((key, range)) = found else {
            return Ok((None, (dx, dy)));
        };
        if range.width <= 0.0 && range.height <= 0.0 {
            return Ok((None, (dx, dy)));
        }
        let now = self.runtime.clock().now_ms();
        let mut pull = match &self.overshoot {
            Some(overshoot) if overshoot.key == key => {
                let (x, y) = overshoot.shown(now);
                (x * 2.0, y * 2.0)
            }
            _ => (0.0, 0.0),
        };
        let current = self.runtime.ui().scroll.get(&key).copied().unwrap_or_default();
        let axis = |position: f64, pull: &mut f32, delta: f32, max: f32| -> (f64, f32) {
            if max <= 0.0 {
                return (position, delta);
            }
            // Going back first takes up the pull, then scrolls.
            let mut delta = delta;
            if *pull != 0.0 && pull.signum() != delta.signum() {
                let taken = if delta.abs() >= pull.abs() { -*pull } else { delta };
                *pull += taken;
                delta -= taken;
            }
            let target = position + f64::from(delta);
            let kept = target.clamp(0.0, f64::from(max));
            *pull += (target - kept) as f32;
            (kept, 0.0)
        };
        let (x, left_x) = axis(current.x, &mut pull.0, dx, range.width);
        let (y, left_y) = axis(current.y, &mut pull.1, dy, range.height);
        if (x - current.x).abs() > f64::EPSILON || (y - current.y).abs() > f64::EPSILON {
            self.scroll_to(&key, x, y)?;
        }
        let overshoot = Overshoot {
            key: key.clone(),
            pull,
            spring: None,
        };
        if self.overshoot.as_ref() != Some(&overshoot) {
            self.overshoot = (pull != (0.0, 0.0)).then_some(overshoot);
            self.dirty.add(Reason::Scroll);
        }
        Ok((Some(key), (left_x, left_y)))
    }

    /// The finger let go: content pulled past an end springs back. True when it was pulled.
    pub(crate) fn let_go_of_overshoot(&mut self) -> bool {
        let now = self.runtime.clock().now_ms();
        let Some(overshoot) = self.overshoot.as_mut().filter(|overshoot| overshoot.spring.is_none()) else {
            return false;
        };
        let pulled = overshoot.shown(now);
        overshoot.spring = Some(Springs::new(now, pulled, (0.0, 0.0)));
        self.dirty.add(Reason::Scroll);
        true
    }

    /// A glide ran into an end of `key` at `speed` (units of the scroll offset per second) at `start_ms`: the content
    /// goes on past it and springs back.
    pub(crate) fn bounce(&mut self, key: NodeKey, speed: (f32, f32), start_ms: u64) {
        self.overshoot = Some(Overshoot {
            key,
            pull: (0.0, 0.0),
            spring: Some(Springs::new(start_ms, (0.0, 0.0), speed)),
        });
        self.dirty.add(Reason::Scroll);
    }

    /// When the spring wants its next frame, on the application's clock.
    pub(crate) fn next_overshoot_ms(&self) -> Option<u64> {
        Some(self.overshoot.as_ref()?.spring?.next_ms)
    }

    /// Draws the content of the pulled box where the pull puts it, in the list's physical pixels.
    pub(crate) fn draw_overshoot(&mut self, list: &mut DisplayList, layout: &Layout) {
        let now = self.runtime.clock().now_ms();
        if self
            .overshoot
            .as_ref()
            .is_some_and(|overshoot| overshoot.spring.is_some_and(|spring| spring.at_rest(now)))
        {
            self.overshoot = None;
        }
        let Some(overshoot) = &mut self.overshoot else {
            return;
        };
        if let Some(spring) = &mut overshoot.spring {
            let since = now.saturating_sub(spring.start_ms);
            spring.next_ms = spring.start_ms + since - since % FRAME_MS + FRAME_MS;
        }
        let Some(scroller) = layout.get(&overshoot.key) else {
            self.overshoot = None;
            return;
        };
        let (subtree, clip_above) = subtree(layout, scroller);
        let keys: HashSet<NodeKey> = subtree.iter().map(|placed| placed.key.clone()).collect();
        let scale = self.scale;
        let (x, y) = overshoot.shown(now);
        let clip_above =
            clip_above.map(|clip| Rect::new(clip.x * scale, clip.y * scale, clip.width * scale, clip.height * scale));
        zelazo_scene::shift_commands(list, &keys, (-x * scale, -y * scale), clip_above);
    }

    /// The nodes of the pulled box's content where they are drawn, on top of where transforms draw them: the pointer
    /// finds a row where the pull puts it.
    pub(crate) fn drawn_with_overshoot(&self, layout: &Layout, drawn: &mut Vec<(usize, Drawn)>) {
        let Some(overshoot) = &self.overshoot else {
            return;
        };
        let Some(scroller) = layout.get(&overshoot.key) else {
            return;
        };
        let (x, y) = overshoot.shown(self.runtime.clock().now_ms());
        let (subtree, clip_above) = subtree(layout, scroller);
        for placed in subtree {
            let found = drawn.iter_mut().find(|(index, _)| *index == placed.index);
            match found {
                Some((_, moved)) => {
                    moved.x -= x;
                    moved.y -= y;
                    moved.clip_above = clip_above;
                }
                None => drawn.push((
                    placed.index,
                    Drawn {
                        scale: 1.0,
                        angle: 0.0,
                        x: -x,
                        y: -y,
                        clip_above,
                    },
                )),
            }
        }
    }
}

/// The nodes inside `scroller`, and the clip it holds them in.
fn subtree<'a>(layout: &'a Layout, scroller: &NodeLayout) -> (Vec<&'a NodeLayout>, Option<Rect>) {
    let within = scroller.path.idx();
    let inside: Vec<&NodeLayout> = layout
        .nodes()
        .iter()
        .filter(|placed| placed.index != scroller.index && placed.path.idx().starts_with(within))
        .collect();
    let clip = inside
        .iter()
        .find(|placed| placed.parent == Some(scroller.index))
        .and_then(|placed| placed.clip);
    (inside, clip)
}
