//! The keys a Mac edits text with, read as the ones the fields and editors know. The shell of a Mac reports Command as
//! `ctrl` and Control as `meta` (`Modifiers`), so copy, undo and the shortcuts of the application need nothing here.

use zelazo_app::{AnyMsg, Key, Modifiers};
use zelazo_ir::Role;

use crate::{HarnessError, harness::HarnessCore, input::KeyOutcome, turning::mirrored};

/// What a key pressed in a text field means: Command goes to the ends, Option by words, Control with a letter moves and
/// deletes as in Emacs, which every text field of macOS takes.
fn editing_key(key: Key, held: Modifiers) -> (Key, Modifiers) {
    let plain = Modifiers {
        shift: held.shift,
        ..Modifiers::NONE
    };
    let by_word = Modifiers { ctrl: true, ..plain };
    let (command, option, control) = (
        held.ctrl && !held.alt && !held.meta,
        held.alt && !held.ctrl && !held.meta,
        held.meta && !held.ctrl && !held.alt,
    );
    match key {
        Key::Left if command => (Key::Home, plain),
        Key::Right if command => (Key::End, plain),
        Key::Up if command => (Key::Home, by_word),
        Key::Down if command => (Key::End, by_word),
        Key::Backspace | Key::Delete if command => (key, Modifiers::CTRL_SHIFT),
        Key::Left | Key::Right | Key::Backspace | Key::Delete if option => (key, by_word),
        Key::Char('a') if control => (Key::Home, plain),
        Key::Char('e') if control => (Key::End, plain),
        Key::Char('b') if control => (Key::Left, plain),
        Key::Char('f') if control => (Key::Right, plain),
        Key::Char('p') if control => (Key::Up, plain),
        Key::Char('n') if control => (Key::Down, plain),
        Key::Char('h') if control => (Key::Backspace, Modifiers::NONE),
        Key::Char('d') if control => (Key::Delete, Modifiers::NONE),
        Key::Char('k') if control => (Key::Delete, Modifiers::CTRL_SHIFT),
        _ => (key, held),
    }
}

impl HarnessCore {
    /// Reads the keys as on a Mac: what Command, Option and Control do in a text field there. Off by default, whatever
    /// system a test runs on.
    pub fn set_apple_keys(&mut self, on: bool) {
        self.apple_keys = on;
    }

    pub fn press_key(&mut self, key: Key, modifiers: Modifiers) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        self.ensure_shown()?;
        self.held_modifiers = modifiers;
        let (read, with) = self.read_key(key, modifiers);
        let outcome = self.press_read_key(read, with);
        self.key_presses.pressed_as(read, key);
        outcome
    }

    fn read_key(&self, key: Key, modifiers: Modifiers) -> (Key, Modifiers) {
        if !self.apple_keys {
            return (key, modifiers);
        }
        // Command+Tab is the system's, so the tabs of a window turn with Control there.
        if key == Key::Tab && modifiers.meta {
            let ctrl = Modifiers {
                ctrl: true,
                meta: false,
                ..modifiers
            };
            return (key, ctrl);
        }
        match self.focused_role() {
            Some(Role::TextInput | Role::TextArea | Role::SelectableText) => {
                let (read, with) = editing_key(key, modifiers);
                // Command and an arrow go to that edge, Control with B and F back and forward in the text.
                let turns = read != key && matches!(key, Key::Left | Key::Right | Key::Char('b' | 'f'));
                if turns && self.focused_runs_from_right() {
                    (mirrored(read), with)
                } else {
                    (read, with)
                }
            }
            _ => (key, modifiers),
        }
    }
}
