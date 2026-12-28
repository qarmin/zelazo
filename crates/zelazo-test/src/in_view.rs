//! Which nodes that want to know (`Element::on_in_view`) are in view in a layout.

use zelazo_ir::{EventKind, Layer, Node, NodeKey, Overflow};
use zelazo_layout::{Layout, Rect};

use crate::{
    cause::{Owed, Reason},
    error::HarnessError,
    harness::HarnessCore,
};

/// How often the nodes in view are told within one frame: what an update does about it may bring others into view
/// (a feed that fills the window page by page). The rest is told after the next frame.
const IN_VIEW_ROUNDS: usize = 8;

impl HarnessCore {
    /// Makes the frame, tells the nodes that came into view in it or went out of it and closes the popups that went out of sight with their anchor, and makes it again for what the
    /// updates changed. Still `dirty` afterwards when that did not come to rest.
    pub(crate) fn render_and_tell(&mut self) -> Result<(), HarnessError> {
        for _ in 0..IN_VIEW_ROUNDS {
            self.dirty.add(Reason::View);
            self.render_frame()?;
            // A listener of `Scroll` told of a reveal has changed the view after this frame was made.
            self.dirty = Owed::default();
            self.dirty
                .add_if(std::mem::take(&mut self.memory.changed_after), Reason::Message);
            if self.memory.telling_seen {
                break;
            }
            let seen = std::mem::take(&mut self.memory.seen);
            let told = self.runtime.tell_in_view(seen);
            self.dirty.add_if(told, Reason::Message);
            self.memory.telling_seen = true;
            let closed = self.close_unseen_popups();
            let typed = self.type_what_was_asked();
            self.memory.telling_seen = false;
            closed?;
            typed?;
            if !self.dirty.any() && self.memory.seen.is_empty() {
                break;
            }
        }
        Ok(())
    }
}

/// Every node of `listening` (by its index in the tree) with whether it is in view.
pub(crate) fn seen_nodes(listening: &[(usize, NodeKey)], sources: &[&Node], layout: &Layout) -> Vec<(NodeKey, bool)> {
    let seen = |(index, key): &(usize, NodeKey)| (key.clone(), is_in_view(*index, sources, layout).unwrap_or(false));
    listening.iter().map(seen).collect()
}

pub(crate) fn listens_for_view(node: &Node) -> bool {
    node.listens.contains(EventKind::InView)
}

/// Whether something of the node is left by the boxes that clip it and the window, each larger by the node's margin on
/// every side. Unlike `NodeLayout::clip` this sees a row of a list that is itself still below the edge of a page.
pub(crate) fn is_in_view(index: usize, sources: &[&Node], layout: &Layout) -> Option<bool> {
    let placed = layout.at(index)?;
    let margin = f32::from(sources.get(index)?.view_margin);
    if !placed.visible {
        return Some(false);
    }
    let (mut across, mut down) = (Span::across(placed.rect), Span::down(placed.rect));
    let mut at = index;
    // A node on a layer of its own is not clipped by what it floats out of.
    while sources.get(at)?.layer == Layer::Base
        && let Some(parent) = layout.at(at)?.parent
    {
        let (around, rect) = (&sources.get(parent)?.layout, layout.at(parent)?.rect);
        if around.overflow_x != Overflow::Visible {
            let Some(left) = across.within(Span::across(rect).grown(margin)) else {
                return Some(false);
            };
            across = left;
        }
        if around.overflow_y != Overflow::Visible {
            let Some(left) = down.within(Span::down(rect).grown(margin)) else {
                return Some(false);
            };
            down = left;
        }
        at = parent;
    }
    let window = layout.at(0)?.rect;
    let across = across.within(Span::across(window).grown(margin));
    Some(across.is_some() && down.within(Span::down(window).grown(margin)).is_some())
}

/// A stretch of one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    start: f32,
    end: f32,
}

impl Span {
    fn across(rect: Rect) -> Self {
        Self {
            start: rect.x,
            end: rect.x + rect.width,
        }
    }

    fn down(rect: Rect) -> Self {
        Self {
            start: rect.y,
            end: rect.y + rect.height,
        }
    }

    fn grown(self, margin: f32) -> Self {
        Self {
            start: self.start - margin,
            end: self.end + margin,
        }
    }

    /// What `around` leaves of it. An empty stretch is left whole where it lies in `around` or on its edge.
    fn within(self, around: Self) -> Option<Self> {
        let left = Self {
            start: self.start.max(around.start),
            end: self.end.min(around.end),
        };
        let was_empty = self.start >= self.end;
        (left.start < left.end || (was_empty && left.start <= left.end)).then_some(left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn span(start: f32, end: f32) -> Span {
        Span { start, end }
    }

    #[test]
    fn a_stretch_is_left_where_it_overlaps_and_an_empty_one_also_on_the_edge() {
        let window = span(0.0, 100.0);
        assert_eq!(span(90.0, 120.0).within(window), Some(span(90.0, 100.0)));
        assert_eq!(span(100.0, 120.0).within(window), None);
        assert_eq!(span(100.0, 100.0).within(window), Some(span(100.0, 100.0)));
        assert_eq!(span(101.0, 101.0).within(window), None);
        assert_eq!(span(101.0, 101.0).within(window.grown(1.0)), Some(span(101.0, 101.0)));
        assert_eq!(
            span(10.0, 20.0).within(span(15.0, 15.0)),
            None,
            "a closed box shows nothing"
        );
    }
}
