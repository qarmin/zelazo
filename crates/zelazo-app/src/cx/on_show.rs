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
    last: BTreeSet<Ask>,
    /// What the build under way asked so far, in order.
    asked: Vec<Ask>,
}

/// The node, and which request for it this is; 0 where a view asks only once.
type Ask = (NodeKey, u64);

impl OnShow {
    fn ask(&mut self, key: &str, request: u64) {
        let ask = (NodeKey::new(key), request);
        if !self.asked.contains(&ask) {
            self.asked.push(ask);
        }
    }

    /// The nodes the build just done asked for that the build before did not; the next builds compare with this one.
    fn end(&mut self) -> Vec<NodeKey> {
        let asked = std::mem::take(&mut self.asked);
        let new = asked.iter().filter(|ask| !self.last.contains(*ask));
        let shown = new.map(|(key, _)| key.clone()).collect();
        self.last = asked.into_iter().collect();
        shown
    }
}

fn ask_on_show(asked: &Mutex<OnShow>, key: &str, request: u64) {
    let mut asked = asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    asked.ask(key, request);
}

fn end_on_show(asked: &Mutex<OnShow>) -> Vec<NodeKey> {
    asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner).end()
}

impl ViewCx {
    /// Moves the keyboard focus to the node with this key on the first build that asks for it, as an HTML
    /// `autofocus` or a dialog that focuses its first field: the field of a dialog that opens, the selected date of a
    /// calendar. The ring shows, unless a button is down just then. A build that stops asking forgets the key, so the next one that asks moves the focus again.
    pub fn focus_on_show(&self, key: &str) {
        self.focus_on_request(key, 0);
    }

    /// [`ViewCx::focus_on_show`] that moves the focus again whenever `request` is another number, while the node stays:
    /// Ctrl+F with the search bar open already.
    pub fn focus_on_request(&self, key: &str, request: u64) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        ask_on_show(&self.focus_on_show, key, request);
    }

    /// Selects the whole text of the field with this key on the first build that asks for it, so typing replaces it:
    /// a name edited in place, a number opened for typing. It does not move the focus (`focus_on_show` does).
    pub fn select_on_show(&self, key: &str) {
        self.select_on_request(key, 0);
    }

    /// [`ViewCx::select_on_show`] that selects the text again whenever `request` is another number.
    pub fn select_on_request(&self, key: &str, request: u64) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        ask_on_show(&self.select_on_show, key, request);
    }

    /// Puts the caret of the field with this key after its text on the first build that asks for it: the application
    /// replaced the text (a suggestion was taken) and typing goes on behind it.
    pub fn caret_to_end_on_show(&self, key: &str) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        ask_on_show(&self.caret_end_on_show, key, 0);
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
