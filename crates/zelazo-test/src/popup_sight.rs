//! A popup whose anchor is scrolled out of sight is hidden with it, while the application still has it open and maybe
//! the focus in it. It is told of a press outside it, so it closes and the focus goes back to where it was.

use zelazo_app::EventData;
use zelazo_ir::{Display, EventKind, Node, NodeKey, Placement};
use zelazo_layout::Layout;

use crate::{error::HarnessError, harness::HarnessCore};

pub(crate) fn is_anchored(node: &Node) -> bool {
    matches!(node.placement, Placement::Anchored(_))
}

/// The anchored nodes of the last frame that were in sight in it, and those that went out of it since they were told.
#[derive(Default)]
pub(crate) struct PopupSight {
    shown: Vec<NodeKey>,
    left: Vec<NodeKey>,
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
                self.left.push(key.clone());
            }
        }
    }
}

impl HarnessCore {
    /// Tells what closes each popup that lost sight of its anchor.
    pub(crate) fn close_unseen_popups(&mut self) -> Result<(), HarnessError> {
        let left = std::mem::take(&mut self.memory.popups.left);
        for popup in left {
            let lineage = self.runtime.node().lineage(&popup);
            let closes = |node: &&&Node| node.listens.contains(EventKind::PressOutside);
            let Some(closing) = lineage.iter().rev().find(closes).map(|node| node.key.clone()) else {
                continue;
            };
            self.tell(&closing, &EventData::PressOutside)?;
        }
        Ok(())
    }
}
