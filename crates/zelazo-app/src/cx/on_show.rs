//! What a view asks for once, when a node shows: the keyboard focus, a selected text, a place in sight.

use std::{
    collections::BTreeSet,
    sync::{Mutex, atomic::Ordering},
};

use zelazo_ir::{Node, NodeKey};

use super::ViewCx;

#[derive(Default)]
pub(super) struct Asked {
    focus: Mutex<OnShow>,
    /// The text fields to select.
    select: Mutex<OnShow>,
    /// The text fields to put the caret at the end of.
    caret_end: Mutex<OnShow>,
    reveal: Mutex<OnShow>,
}

/// Nodes a view asks one thing for once, when they show.
#[derive(Default)]
struct OnShow {
    /// What the last finished build asked.
    last: BTreeSet<Ask>,
    /// What the build under way asked so far, in order.
    asked: Vec<Ask>,
}

/// The node, and which request for it this is; 0 where a view asks only once.
type Ask = (NodeKey, u64);

impl OnShow {
    fn ask(&mut self, key: NodeKey, request: u64) {
        let ask = (key, request);
        if !self.asked.contains(&ask) {
            self.asked.push(ask);
        }
    }

    /// The nodes the build just done asked for that the build before did not; the next builds compare with this one.
    /// A request for a node that is not in the view waits for the build that has it.
    fn end(&mut self, view: &Node) -> Vec<NodeKey> {
        let mut shown = Vec::new();
        let mut kept = BTreeSet::new();
        for ask in std::mem::take(&mut self.asked) {
            if !self.last.contains(&ask) {
                if view.find(&ask.0).is_none() {
                    continue;
                }
                shown.push(ask.0.clone());
            }
            kept.insert(ask);
        }
        self.last = kept;
        shown
    }
}

fn ask_on_show(asked: &Mutex<OnShow>, key: NodeKey, request: u64) {
    let mut asked = asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    asked.ask(key, request);
}

fn end_on_show(asked: &Mutex<OnShow>, view: &Node) -> Vec<NodeKey> {
    asked
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .end(view)
}

impl ViewCx {
    /// Moves the keyboard focus to the node with this key on the first build that asks for it and has it, as an HTML
    /// `autofocus` or a dialog that focuses its first field: the field of a dialog that opens, the selected date of a
    /// calendar. The ring shows, unless a button is down just then. A build that stops asking forgets the key, so the next one that asks moves the focus again.
    pub fn focus_on_show(&self, key: &str) {
        self.focus_on_request(key, 0);
    }

    /// [`ViewCx::focus_on_show`] that moves the focus again whenever `request` is another number, while the node stays:
    /// Ctrl+F with the search bar open already.
    pub fn focus_on_request(&self, key: &str, request: u64) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        ask_on_show(&self.asked.focus, self.key(key), request);
    }

    /// Selects the whole text of the field with this key on the first build that asks for it, so typing replaces it:
    /// a name edited in place, a number opened for typing. It does not move the focus (`focus_on_show` does).
    pub fn select_on_show(&self, key: &str) {
        self.select_on_request(key, 0);
    }

    /// [`ViewCx::select_on_show`] that selects the text again whenever `request` is another number.
    pub fn select_on_request(&self, key: &str, request: u64) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        ask_on_show(&self.asked.select, self.key(key), request);
    }

    /// Puts the caret of the field with this key after its text on the first build that asks for it: the application
    /// replaced the text (a suggestion was taken) and typing goes on behind it.
    pub fn caret_to_end_on_show(&self, key: &str) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        ask_on_show(&self.asked.caret_end, self.key(key), 0);
    }

    /// Scrolls the nearest node around the one with this key that has [`crate::Element::reveals_focus`], as far as
    /// that says, on the first build that asks for it: the selected tab of a row, whoever selected it. Further
    /// scrolling nodes around stay where they are, so a widget down a page does not pull the page to itself. Until a
    /// build stops asking, the place is the user's to scroll.
    pub fn reveal_on_show(&self, key: &str) {
        self.reveal_on_request(key, 0);
    }

    /// [`ViewCx::reveal_on_show`] that scrolls to the node again whenever `request` is another number: the selected tab
    /// was moved along its row.
    pub fn reveal_on_request(&self, key: &str, request: u64) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        ask_on_show(&self.asked.reveal, self.key(key), request);
    }

    /// The first node the build just done asked to focus that the build before did not ask.
    pub(crate) fn end_focus_on_show(&self, view: &Node) -> Option<NodeKey> {
        end_on_show(&self.asked.focus, view).into_iter().next()
    }

    /// The fields the build just done asked to select that the build before did not ask.
    pub(crate) fn end_select_on_show(&self, view: &Node) -> Vec<NodeKey> {
        end_on_show(&self.asked.select, view)
    }

    /// The fields the build just done asked to put the caret at the end of that the build before did not ask.
    pub(crate) fn end_caret_to_end_on_show(&self, view: &Node) -> Vec<NodeKey> {
        end_on_show(&self.asked.caret_end, view)
    }

    /// The nodes the build just done asked to bring into sight that the build before did not ask.
    pub(crate) fn end_reveal_on_show(&self, view: &Node) -> Vec<NodeKey> {
        end_on_show(&self.asked.reveal, view)
    }

    /// Whether the last build still asked to bring this node into sight.
    pub(crate) fn asks_to_reveal(&self, key: &NodeKey) -> bool {
        let asked = self
            .asked
            .reveal
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        asked.last.iter().any(|(asked, _)| asked == key)
    }
}
