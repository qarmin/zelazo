//! What a view asks for once, when a node shows: the keyboard focus, a selected text.

use std::{
    collections::BTreeSet,
    sync::{Mutex, atomic::Ordering},
};

use zelazo_ir::NodeKey;

use super::ViewCx;

/// Nodes a view asks something for once, when they show.
#[derive(Default)]
pub(super) struct OnShow {
    /// What the last finished build asked.
    last: BTreeSet<NodeKey>,
    /// What the build under way asked so far, in order.
    asked: Vec<NodeKey>,
}

impl OnShow {
    fn ask(&mut self, key: &str) {
        let key = NodeKey::new(key);
        if !self.asked.contains(&key) {
            self.asked.push(key);
        }
    }

    /// The nodes the build just done asked for that the build before did not; the next builds compare with this one.
    fn end(&mut self) -> Vec<NodeKey> {
        let asked = std::mem::take(&mut self.asked);
        let shown = asked.iter().filter(|key| !self.last.contains(*key)).cloned().collect();
        self.last = asked.into_iter().collect();
        shown
    }
}

fn ask_on_show(asked: &Mutex<OnShow>, key: &str) {
    asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner).ask(key);
}

fn end_on_show(asked: &Mutex<OnShow>) -> Vec<NodeKey> {
    asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner).end()
}

impl ViewCx {
    /// Moves the keyboard focus to the node with this key on the first build that asks for it, as an HTML
    /// `autofocus` or a dialog that focuses its first field: the field of a dialog that opens, the selected date of a
    /// calendar. The ring shows, unless a button is down just then. A build that stops asking forgets the key, so the next one that asks moves the focus again.
    pub fn focus_on_show(&self, key: &str) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        ask_on_show(&self.focus_on_show, key);
    }

    /// Selects the whole text of the field with this key on the first build that asks for it, so typing replaces it:
    /// a name edited in place, a number opened for typing. It does not move the focus (`focus_on_show` does).
    pub fn select_on_show(&self, key: &str) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        ask_on_show(&self.select_on_show, key);
    }

    /// Puts the caret of the field with this key after its text on the first build that asks for it: the application
    /// replaced the text (a suggestion was taken) and typing goes on behind it.
    pub fn caret_to_end_on_show(&self, key: &str) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        ask_on_show(&self.caret_end_on_show, key);
    }

    /// The first node the build just done asked to focus that the build before did not ask.
    pub(crate) fn end_focus_on_show(&self) -> Option<NodeKey> {
        end_on_show(&self.focus_on_show).into_iter().next()
    }

    /// The fields the build just done asked to select that the build before did not ask.
    pub(crate) fn end_select_on_show(&self) -> Vec<NodeKey> {
        end_on_show(&self.select_on_show)
    }

    /// The fields the build just done asked to put the caret at the end of that the build before did not ask.
    pub(crate) fn end_caret_to_end_on_show(&self) -> Vec<NodeKey> {
        end_on_show(&self.caret_end_on_show)
    }
}
