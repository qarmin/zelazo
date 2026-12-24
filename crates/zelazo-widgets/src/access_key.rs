//! The letters of a menu bar and its menus, which open or pick from the keyboard.

use zelazo_app::{Key, Modifiers};
use zelazo_behavior::same_letter;

/// The letter `key` asks for inside an open menu, where no modifier is needed.
pub(crate) fn plain_letter(key: Key, modifiers: Modifiers) -> Option<char> {
    match key {
        Key::Char(letter) if !(modifiers.ctrl || modifiers.alt || modifiers.meta) => Some(letter),
        _ => None,
    }
}

/// The letter `key` asks for anywhere in the window: with Alt and nothing else.
pub(crate) fn alt_letter(key: Key, modifiers: Modifiers) -> Option<char> {
    match key {
        Key::Char(letter) if modifiers == Modifiers::ALT => Some(letter),
        _ => None,
    }
}

/// The first of `access_keys` that is `letter`, whatever its case.
pub(crate) fn position_of(access_keys: &[Option<char>], letter: char) -> Option<usize> {
    access_keys
        .iter()
        .position(|access| access.is_some_and(|access| same_letter(access, letter)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_is_found_whatever_its_case_and_only_with_the_right_modifiers() {
        let keys = [None, Some('F'), Some('ł')];
        assert_eq!(position_of(&keys, 'f'), Some(1));
        assert_eq!(position_of(&keys, 'Ł'), Some(2));
        assert_eq!(position_of(&keys, 'x'), None);
        assert_eq!(alt_letter(Key::Char('f'), Modifiers::ALT), Some('f'));
        assert_eq!(alt_letter(Key::Char('f'), Modifiers::NONE), None);
        assert_eq!(plain_letter(Key::Char('f'), Modifiers::SHIFT), Some('f'));
        assert_eq!(plain_letter(Key::Char('f'), Modifiers::CTRL), None);
    }
}
