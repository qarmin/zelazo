use zelazo_app::{Key, Modifiers};

const KEY_ESC: u32 = 1;
const KEY_BACKSPACE: u32 = 14;
const KEY_TAB: u32 = 15;
const KEY_ENTER: u32 = 28;
const KEY_LEFT_CTRL: u32 = 29;
const KEY_LEFT_SHIFT: u32 = 42;
const KEY_RIGHT_SHIFT: u32 = 54;
const KEY_LEFT_ALT: u32 = 56;
const KEY_SPACE: u32 = 57;
const KEY_F1: u32 = 59;
const KEY_F10: u32 = 68;
const KEY_F11: u32 = 87;
const KEY_F12: u32 = 88;
const KEY_RIGHT_CTRL: u32 = 97;
const KEY_PRINT: u32 = 99;
const KEY_RIGHT_ALT: u32 = 100;
const KEY_HOME: u32 = 102;
const KEY_UP: u32 = 103;
const KEY_PAGE_UP: u32 = 104;
const KEY_LEFT: u32 = 105;
const KEY_RIGHT: u32 = 106;
const KEY_END: u32 = 107;
const KEY_DOWN: u32 = 108;
const KEY_PAGE_DOWN: u32 = 109;
const KEY_INSERT: u32 = 110;
const KEY_DELETE: u32 = 111;
const KEY_LEFT_META: u32 = 125;
const KEY_RIGHT_META: u32 = 126;
/// `KEY_COMPOSE`, what the Menu key of a PC keyboard sends.
const KEY_MENU: u32 = 127;

/// Runs of consecutive evdev codes that type a character on a US layout: first code, plain and shifted characters.
const TYPING_ROWS: [(u32, &str, &str); 4] = [
    (2, "1234567890-=", "!@#$%^&*()_+"),
    (16, "qwertyuiop[]", "QWERTYUIOP{}"),
    (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
    (43, "\\zxcvbnm,./", "|ZXCVBNM<>?"),
];

/// Which modifier an evdev key code is, and the state after it went down or up.
pub fn modifier_change(code: u32, down: bool, mut modifiers: Modifiers) -> Option<Modifiers> {
    match code {
        KEY_LEFT_SHIFT | KEY_RIGHT_SHIFT => modifiers.shift = down,
        KEY_LEFT_CTRL | KEY_RIGHT_CTRL => modifiers.ctrl = down,
        KEY_LEFT_ALT | KEY_RIGHT_ALT => modifiers.alt = down,
        KEY_LEFT_META | KEY_RIGHT_META => modifiers.meta = down,
        _ => return None,
    }
    Some(modifiers)
}

fn named(code: u32) -> Option<Key> {
    Some(match code {
        KEY_ESC => Key::Escape,
        KEY_BACKSPACE => Key::Backspace,
        KEY_TAB => Key::Tab,
        KEY_ENTER => Key::Enter,
        KEY_SPACE => Key::Space,
        KEY_F1..=KEY_F10 => Key::F((code - KEY_F1 + 1) as u8),
        KEY_F11 => Key::F(11),
        KEY_F12 => Key::F(12),
        KEY_PRINT => Key::PrintScreen,
        KEY_MENU => Key::ContextMenu,
        KEY_HOME => Key::Home,
        KEY_UP => Key::Up,
        KEY_PAGE_UP => Key::PageUp,
        KEY_LEFT => Key::Left,
        KEY_RIGHT => Key::Right,
        KEY_END => Key::End,
        KEY_DOWN => Key::Down,
        KEY_PAGE_DOWN => Key::PageDown,
        KEY_INSERT => Key::Insert,
        KEY_DELETE => Key::Delete,
        _ => return None,
    })
}

fn typed(code: u32, shift: bool) -> Option<char> {
    TYPING_ROWS.iter().find_map(|&(first, plain, shifted)| {
        let index = code.checked_sub(first)? as usize;
        let row = if shift { shifted } else { plain };
        row.chars().nth(index)
    })
}

/// The framework key of an evdev key press: a chord is named by its plain character, as the widgets expect.
pub fn translate(code: u32, modifiers: Modifiers) -> Option<Key> {
    if let Some(key) = named(code) {
        return Some(key);
    }
    let chord = modifiers.ctrl != modifiers.alt || modifiers.meta;
    let character = typed(code, modifiers.shift && !chord)?;
    Some(Key::Char(match character {
        '=' if chord => '+',
        '_' if chord => '-',
        other if chord => other.to_ascii_lowercase(),
        other => other,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_symbols_follow_shift() {
        assert_eq!(translate(30, Modifiers::NONE), Some(Key::Char('a')));
        let shift = Modifiers {
            shift: true,
            ..Modifiers::NONE
        };
        assert_eq!(translate(30, shift), Some(Key::Char('A')));
        assert_eq!(translate(2, shift), Some(Key::Char('!')));
    }

    #[test]
    fn a_chord_is_named_by_the_lowercase_letter() {
        let ctrl = Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::NONE
        };
        assert_eq!(translate(46, ctrl), Some(Key::Char('c')));
        assert_eq!(translate(13, ctrl), Some(Key::Char('+')));
    }

    #[test]
    fn named_keys_and_function_keys() {
        assert_eq!(translate(KEY_ENTER, Modifiers::NONE), Some(Key::Enter));
        assert_eq!(translate(KEY_F1 + 2, Modifiers::NONE), Some(Key::F(3)));
        assert_eq!(translate(KEY_F12, Modifiers::NONE), Some(Key::F(12)));
        assert_eq!(translate(KEY_MENU, Modifiers::NONE), Some(Key::ContextMenu));
        assert_eq!(translate(0, Modifiers::NONE), None);
    }

    #[test]
    fn modifiers_are_tracked() {
        let after = modifier_change(KEY_LEFT_CTRL, true, Modifiers::NONE).unwrap();
        assert!(after.ctrl);
        assert!(modifier_change(KEY_SPACE, true, after).is_none());
    }
}
