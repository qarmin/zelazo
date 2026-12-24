//! What scrolling brings into sight and takes out of it, which is no appearing and no going: such a part is drawn, or
//! left out, at once, where one that comes or goes fades.

use std::collections::HashMap;

use zelazo_ir::NodeKey;
use zelazo_layout::{Layout, NodeLayout, Rect};

use crate::op::Command;

/// Pixels a clip in the list may lie outside the scaled box it comes from.
const ROUNDING: f32 = 1.0;

/// Where every scrolling node stood in the last frame.
#[derive(Debug, Default)]
pub(crate) struct Offsets(HashMap<NodeKey, (f32, f32)>);

impl Offsets {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The boxes scrolled since the last call. `scale` is what the places of the list are multiplied by.
    pub(crate) fn follow<'a>(&mut self, layout: &'a Layout, scale: f32) -> Scrolled<'a> {
        let before = std::mem::take(&mut self.0);
        let mut scrolled = Vec::new();
        for node in layout.scrolling() {
            // From where its first child shows, so that a reversed row that got longer was not scrolled by it.
            let offset = (
                node.scroll.width - node.lead.width,
                node.scroll.height - node.lead.height,
            );
            if let Some(before) = before.get(&node.key).filter(|before| **before != offset) {
                scrolled.push((node.index, (before.0 - offset.0, before.1 - offset.1)));
            }
            self.0.insert(node.key.clone(), offset);
        }
        Scrolled {
            layout,
            scale,
            nodes: scrolled,
        }
    }
}

/// The boxes scrolled since the last frame.
pub(crate) struct Scrolled<'a> {
    layout: &'a Layout,
    scale: f32,
    /// By index in the layout, with how far their content moved.
    nodes: Vec<(usize, (f32, f32))>,
}

impl Scrolled<'_> {
    /// A part of `key`, not drawn before, is in a box that was scrolled.
    pub(crate) fn brought(&self, key: &NodeKey) -> bool {
        self.around(key).next().is_some()
    }

    /// How far scrolling moved `key` in the list since the last frame.
    pub(crate) fn moved(&self, key: &NodeKey) -> (f32, f32) {
        self.around(key).fold((0.0, 0.0), |(x, y), (dx, dy)| {
            (x + dx * self.scale, y + dy * self.scale)
        })
    }

    /// How far the content of each scrolled box around `key` moved.
    fn around(&self, key: &NodeKey) -> impl Iterator<Item = (f32, f32)> {
        let first = if self.nodes.is_empty() {
            None
        } else {
            self.layout.get(key)
        };
        let up = std::iter::successors(first, |node| node.parent.and_then(|parent| self.layout.at(parent)));
        up.filter_map(|node| self.nodes.iter().find(|(index, _)| *index == node.index))
            .map(|(_, moved)| *moved)
    }

    /// `gone`, drawn in the last frame and not in this one, is out of sight now or was clipped by a box that was
    /// scrolled (a row of a virtual list, no longer in the tree).
    pub(crate) fn took(&self, gone: &Command) -> bool {
        let hidden = |node: &NodeLayout| node.visible && node.visible_rect().is_none();
        self.layout.get(&gone.key).is_some_and(hidden)
            || gone.clip.is_some_and(|clip| {
                let mut boxes = self.nodes.iter().filter_map(|(index, _)| self.layout.at(*index));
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
