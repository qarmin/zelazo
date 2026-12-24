//! Which nodes were told that they are in view (`Element::on_in_view`), and telling them of a change.

use std::collections::BTreeSet;

use zelazo_ir::{EventKind, NodeKey};

use super::{App, Runtime, pump::Delivered};
use crate::{event::EventData, log::Source};

/// The nodes of a window that were told they are in view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ToldInView {
    keys: BTreeSet<NodeKey>,
    /// The log that was replayed holds what these nodes said, so the next frame only notes which they are.
    replayed: bool,
}

impl ToldInView {
    /// Every node whose answer changed, with the new one. One that left the tree is forgotten without a word.
    fn changes(&mut self, seen: Vec<(NodeKey, bool)>) -> Vec<(NodeKey, bool)> {
        let told = std::mem::take(self);
        let mut changed = Vec::new();
        for (key, in_view) in seen {
            if in_view {
                self.keys.insert(key.clone());
            }
            if in_view != told.keys.contains(&key) && !told.replayed {
                changed.push((key, in_view));
            }
        }
        changed
    }
}

impl<A: App> Runtime<A> {
    /// Tells the nodes that listen for it whether they are in view now, those of them for which that is news; `seen`
    /// has every listening node of the frame that was just made. Returns whether an update may have changed the view.
    pub fn tell_in_view(&mut self, seen: Vec<(NodeKey, bool)>) -> bool {
        let mut delivered = Delivered::default();
        for (key, in_view) in self.ui.in_view.changes(seen) {
            let event = EventKind::InView;
            let handler = self.built.handlers.get(&(key.clone(), event));
            let Some(msg) = handler.and_then(|handler| handler.call(&EventData::InView(in_view))) else {
                continue;
            };
            // The view is built once for all of them: a page that opens tells every picture on it.
            let theme = self.update_only(msg, Source::Event { key, event });
            delivered.add(theme, self.kept_view);
        }
        self.show_delivered(delivered)
    }

    /// The nodes in view after a replay are taken for told, in every window.
    pub(super) fn note_replayed_views(&mut self) {
        self.ui.in_view.replayed = true;
        for surface in &mut self.windows.others {
            surface.ui_mut().in_view.replayed = true;
        }
    }
}
