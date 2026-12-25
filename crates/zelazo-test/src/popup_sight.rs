//! A popup whose anchor is scrolled out of sight is hidden with it, while the application still has it open and maybe
//! the focus in it. It is told of a press outside it, so it closes and the focus goes back to where it was.

use zelazo_app::EventData;
use zelazo_ir::{Display, EventKind, Node, NodeKey, Placement};
use zelazo_layout::Layout;

use crate::{error::HarnessError, harness::HarnessCore, in_view::is_in_view};

pub(crate) fn is_anchored(node: &Node) -> bool {
    matches!(node.placement, Placement::Anchored(_))
}

/// The anchored nodes of the last frame that were in sight in it, and what closes those that went out of it since.
#[derive(Default)]
pub(crate) struct PopupSight {
    shown: Vec<NodeKey>,
    closing: Vec<NodeKey>,
}

impl PopupSight {
    /// Notes what the frame of `layout` shows of `anchored`, the anchored nodes by their index in `sources`.
    pub(crate) fn note(&mut self, anchored: &[(usize, NodeKey)], sources: &[&Node], layout: &Layout) {
        let before = std::mem::take(&mut self.shown);
        for (index, key) in anchored {
            let Some(placed) = layout.at(*index) else { continue };
            if placed.visible {
                self.shown.push(key.clone());
                continue;
            }
            // Hidden by the application or with a popup around it, it has not lost its own anchor.
            let hidden = sources
                .get(*index)
                .is_none_or(|node| node.layout.display == Display::Hidden);
            let around = placed.parent.and_then(|parent| layout.at(parent));
            if !hidden && around.is_some_and(|around| around.visible) && before.contains(key) {
                self.closing.extend(closing(*index, sources, layout));
            }
        }
    }
}

/// What a press outside the popup at `index` tells to close it: the popup or what it is anchored to, or a box around
/// both that went out of sight with them. A box still in sight (a dialog) is there for more than this popup.
fn closing(index: usize, sources: &[&Node], layout: &Layout) -> Option<NodeKey> {
    let anchor = layout.at(index)?.parent;
    let mut at = index;
    loop {
        let node = sources.get(at)?;
        if node.listens.contains(EventKind::PressOutside) {
            let its_own = at == index || Some(at) == anchor || is_in_view(at, sources, layout) == Some(false);
            return its_own.then(|| node.key.clone());
        }
        at = layout.at(at)?.parent?;
    }
}

impl HarnessCore {
    /// Tells what closes each popup that lost sight of its anchor.
    pub(crate) fn close_unseen_popups(&mut self) -> Result<(), HarnessError> {
        let closing = std::mem::take(&mut self.memory.popups.closing);
        self.tell_those_left(closing, &EventData::PressOutside)
    }
}
