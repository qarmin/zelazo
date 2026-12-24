//! What scrolling brings into sight and takes out of it, which is no appearing and no going: such a part is drawn, or
//! left out, at once, where one that comes or goes fades.

use std::collections::HashMap;

use zelazo_ir::NodeKey;
use zelazo_layout::{Layout, NodeLayout, Rect};

use crate::op::Command;

/// Pixels a clip in the list may lie outside the scaled box it comes from.
const ROUNDING: f32 = 1.0;

/// Where a scrolling node stood in the last frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stand {
    /// How far it was scrolled from where its first child shows, so that a reversed row that got longer was not
    /// scrolled by it, nor a list by what kept its rows where they were.
    offset: (f64, f64),
    /// Where its content began in the window: moved by a scroll and with the box.
    origin: (f64, f64),
}

impl Stand {
    fn of(node: &NodeLayout, unseen: f64) -> Self {
        let offset = (
            node.scroll.width - f64::from(node.lead.width),
            node.scroll.height - f64::from(node.lead.height) - unseen,
        );
        Self {
            offset,
            origin: (f64::from(node.rect.x) - offset.0, f64::from(node.rect.y) - offset.1),
        }
    }
}

/// Where every scrolling node stood in the last frame.
#[derive(Debug, Default)]
pub(crate) struct Offsets(HashMap<NodeKey, Stand>);

impl Offsets {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The boxes scrolled or moved since the last call. `scale` is what the places of the list are multiplied by,
    /// `unseen` says how far a node was scrolled down only so that its content stays where it is.
    pub(crate) fn follow<'a>(
        &mut self,
        layout: &'a Layout,
        scale: f32,
        unseen: &dyn Fn(&NodeKey) -> f64,
    ) -> Scrolled<'a> {
        let before = std::mem::take(&mut self.0);
        let mut nodes = Vec::new();
        for node in layout.scrolling() {
            let stand = Stand::of(node, unseen(&node.key));
            if let Some(before) = before.get(&node.key).filter(|before| **before != stand) {
                nodes.push(Shift {
                    index: node.index,
                    scrolled: before.offset != stand.offset,
                    by: (
                        (stand.origin.0 - before.origin.0) as f32,
                        (stand.origin.1 - before.origin.1) as f32,
                    ),
                });
            }
            self.0.insert(node.key.clone(), stand);
        }
        Scrolled { layout, scale, nodes }
    }
}

/// A scrolling box whose content is elsewhere in the window than in the last frame.
struct Shift {
    index: usize,
    /// By a scroll, not only with the box.
    scrolled: bool,
    by: (f32, f32),
}

/// The boxes scrolled or moved since the last frame.
pub(crate) struct Scrolled<'a> {
    layout: &'a Layout,
    scale: f32,
    nodes: Vec<Shift>,
}

impl Scrolled<'_> {
    fn shift(&self, node: &NodeLayout) -> Option<&Shift> {
        self.nodes.iter().find(|shift| shift.index == node.index)
    }

    /// A part of `key`, not drawn before, is in a box that was scrolled.
    pub(crate) fn brought(&self, key: &NodeKey) -> bool {
        self.nodes.iter().any(|shift| shift.scrolled)
            && std::iter::successors(self.layout.get(key), |node| self.above(node))
                .any(|node| self.shift(node).is_some_and(|shift| shift.scrolled))
    }

    /// How far `key` went in the list since the last frame with the content of the scrolling box it is in.
    pub(crate) fn moved(&self, key: &NodeKey) -> (f32, f32) {
        if self.nodes.is_empty() {
            return (0.0, 0.0);
        }
        let node = self.layout.get(key);
        let around = std::iter::successors(node.and_then(|node| self.above(node)), |node| self.above(node))
            .find(|node| node.scrolls.width || node.scrolls.height);
        around
            .and_then(|node| self.shift(node))
            .map_or((0.0, 0.0), |shift| (shift.by.0 * self.scale, shift.by.1 * self.scale))
    }

    fn above(&self, node: &NodeLayout) -> Option<&NodeLayout> {
        node.parent.and_then(|parent| self.layout.at(parent))
    }

    /// `gone`, drawn in the last frame and not in this one, is out of sight now or was clipped by a box that was
    /// scrolled (a row of a virtual list, no longer in the tree).
    pub(crate) fn took(&self, gone: &Command) -> bool {
        let hidden = |node: &NodeLayout| node.visible && node.visible_rect().is_none();
        self.layout.get(&gone.key).is_some_and(hidden)
            || gone.clip.is_some_and(|clip| {
                let scrolled = self.nodes.iter().filter(|shift| shift.scrolled);
                let mut boxes = scrolled.filter_map(|shift| self.layout.at(shift.index));
                boxes.any(|node| self.clips_to(node, clip))
            })
    }

    /// Whether what `clip` was the clip of may have been in the scrolling `node`: it lies in the box on the axes that
    /// scroll and over it on the other, on which the box need not clip.
    fn clips_to(&self, node: &NodeLayout, clip: Rect) -> bool {
        let (rect, scale) = (node.rect, self.scale);
        let along = |scrolls: bool, (start, end): (f32, f32), (clip_start, clip_end): (f32, f32)| {
            let (start, end) = (start * scale, end * scale);
            if scrolls {
                clip_start >= start - ROUNDING && clip_end <= end + ROUNDING
            } else {
                clip_start < end && clip_end > start
            }
        };
        along(node.scrolls.width, (rect.x, rect.right()), (clip.x, clip.right()))
            && along(node.scrolls.height, (rect.y, rect.bottom()), (clip.y, clip.bottom()))
    }
}
