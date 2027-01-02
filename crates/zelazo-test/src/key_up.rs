//! Key releases: a key let go is heard only by the node that got its press, never by shortcuts.

use zelazo_app::{AnyMsg, EventData, Key, Modifiers};
use zelazo_ir::{EventKind, NodeKey};

use crate::{HarnessError, cause::Reason, harness::HarnessCore};

/// The keys held down and the node each press went to (`None`: nothing had focus and nothing took it).
#[derive(Debug, Default)]
pub(crate) struct KeyPresses(Vec<Press>);

#[derive(Debug)]
struct Press {
    /// The key that went down and comes back up.
    key: Key,
    /// What it was read as (`apple_keys.rs`), and what its node hears.
    read: Key,
    target: Option<NodeKey>,
}

/// A letter may be let go after Shift was, so it comes back in the other case.
fn same_key(pressed: Key, released: Key) -> bool {
    match (pressed, released) {
        (Key::Char(a), Key::Char(b)) => a == b || a.to_lowercase().eq(b.to_lowercase()),
        _ => pressed == released,
    }
}

impl KeyPresses {
    pub(crate) fn press(&mut self, key: Key, target: Option<NodeKey>) {
        self.0.retain(|held| !same_key(held.read, key));
        self.0.push(Press { key, read: key, target });
    }

    /// The press of `read` was the one of `key`.
    pub(crate) fn pressed_as(&mut self, read: Key, key: Key) {
        if let Some(held) = self.0.last_mut().filter(|held| held.read == read) {
            held.key = key;
        }
    }

    fn held(&self) -> Option<Key> {
        self.0.last().map(|held| held.key)
    }

    fn release(&mut self, key: Key) -> Option<(Key, NodeKey)> {
        let at = self.0.iter().position(|held| same_key(held.key, key))?;
        let press = self.0.remove(at);
        // A letter is told as it comes back, in the case it has now.
        let read = if press.read == press.key { key } else { press.read };
        Some((read, press.target?))
    }
}

impl HarnessCore {
    /// The keys held now, as a window reports each change: the next step of a drag and its drop carry them in
    /// `DragMove::held`, so Ctrl pressed or let go while dragging decides what the drop does, and a wheel turned with
    /// Shift goes sideways.
    pub fn set_modifiers(&mut self, modifiers: Modifiers) {
        self.reported_modifiers = modifiers;
        self.held_modifiers = modifiers;
    }

    /// Lets go of every key held: the window lost the keyboard, and their releases go to another one.
    pub fn release_keys(&mut self) -> Result<(), HarnessError> {
        self.end_middle_scroll();
        while let Some(key) = self.key_presses.held() {
            self.release_key(key, Modifiers::NONE)?;
        }
        Ok(())
    }

    /// Lets go of a key: the node that got its press hears it through `Element::on_key_up`, and nothing else does.
    /// `None` when that node does not listen, wants no message for this key or is gone, or the key was not down.
    pub fn release_key(&mut self, key: Key, modifiers: Modifiers) -> Result<Option<AnyMsg>, HarnessError> {
        self.held_modifiers = modifiers;
        let Some((key, target)) = self.key_presses.release(key) else {
            return Ok(None);
        };
        let data = EventData::KeyUp { key, modifiers };
        let wants = self.runtime.answers(&target, EventKind::KeyUp, &data);
        if !wants {
            return Ok(None);
        }
        self.dirty.add(Reason::Keyboard);
        Ok(Some(self.dispatch(&target, &data)?))
    }
}
