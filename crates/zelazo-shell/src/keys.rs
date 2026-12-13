use winit::keyboard::{Key as WinitKey, NamedKey};
use zelazo_app::{Key, Modifiers};

fn named(key: NamedKey) -> Option<Key> {
    Some(match key {
        NamedKey::Tab => Key::Tab,
        NamedKey::Enter => Key::Enter,
        NamedKey::Space => Key::Space,
        NamedKey::Escape => Key::Escape,
        NamedKey::ArrowUp => Key::Up,
        NamedKey::ArrowDown => Key::Down,
        NamedKey::ArrowLeft => Key::Left,
        NamedKey::ArrowRight => Key::Right,
        NamedKey::Home => Key::Home,
        NamedKey::End => Key::End,
        NamedKey::PageUp => Key::PageUp,
        NamedKey::PageDown => Key::PageDown,
        NamedKey::Backspace => Key::Backspace,
        NamedKey::Delete => Key::Delete,
        NamedKey::Insert => Key::Insert,
        NamedKey::PrintScreen => Key::PrintScreen,
        NamedKey::F1 => Key::F(1),
        NamedKey::F2 => Key::F(2),
        NamedKey::F3 => Key::F(3),
        NamedKey::F4 => Key::F(4),
        NamedKey::F5 => Key::F(5),
        NamedKey::F6 => Key::F(6),
        NamedKey::F7 => Key::F(7),
        NamedKey::F8 => Key::F(8),
        NamedKey::F9 => Key::F(9),
        NamedKey::F10 => Key::F(10),
        NamedKey::F11 => Key::F(11),
        NamedKey::F12 => Key::F(12),
        _ => return None,
    })
}

/// Whether a character key with these modifiers is a shortcut. Ctrl and Alt together are `AltGr` on Windows, which
/// types the character.
pub fn is_chord(modifiers: Modifiers) -> bool {
    modifiers.ctrl != modifiers.alt || modifiers.meta
}

/// A chord on the key that types `=` (`+` with Shift on a US layout) or `_` (`-` with Shift) is named by the character
/// a zoom shortcut asks for, so `Ctrl` and plus is `Char('+')` and `Ctrl` and minus `Char('-')` on every layout.
fn chord_symbol(character: char) -> char {
    match character {
        '=' => '+',
        '_' => '-',
        other => other,
    }
}

/// The framework keys of one winit key press. A chord (see `is_chord`) is named by its lowercase letter, as the
/// widgets expect (`Ctrl+C` is `Char('c')` whatever Shift and Caps Lock say), and a plus or minus by `chord_symbol`;
/// anything else that produces text is that text, one key per character.
pub fn translate(key: &WinitKey, text: Option<&str>, chord: bool) -> Vec<Key> {
    match key {
        WinitKey::Named(name) => named(*name).into_iter().collect(),
        WinitKey::Character(characters) if chord => {
            let lower = characters.chars().flat_map(char::to_lowercase);
            lower.map(chord_symbol).map(Key::Char).collect()
        }
        WinitKey::Character(characters) => text
            .unwrap_or(characters.as_str())
            .chars()
            .filter(|character| !character.is_control())
            .map(Key::Char)
            .collect(),
        WinitKey::Unidentified(_) | WinitKey::Dead(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn character(text: &str) -> WinitKey {
        WinitKey::Character(text.into())
    }

    #[test]
    fn named_keys_map_to_their_framework_key_and_unknown_ones_to_nothing() {
        assert_eq!(
            translate(&WinitKey::Named(NamedKey::Enter), Some("\r"), false),
            [Key::Enter]
        );
        assert_eq!(
            translate(&WinitKey::Named(NamedKey::Space), Some(" "), false),
            [Key::Space]
        );
        assert_eq!(
            translate(&WinitKey::Named(NamedKey::ArrowLeft), None, true),
            [Key::Left]
        );
        assert_eq!(translate(&WinitKey::Named(NamedKey::F5), None, false), [Key::F(5)]);
        assert_eq!(
            translate(&WinitKey::Named(NamedKey::PrintScreen), None, false),
            [Key::PrintScreen]
        );
        assert_eq!(translate(&WinitKey::Named(NamedKey::CapsLock), None, false), []);
    }

    #[test]
    fn typed_characters_arrive_as_their_text() {
        assert_eq!(translate(&character("a"), Some("a"), false), [Key::Char('a')]);
        assert_eq!(translate(&character("A"), Some("A"), false), [Key::Char('A')]);
        assert_eq!(translate(&character("ł"), Some("ł"), false), [Key::Char('ł')]);
        assert_eq!(translate(&character("x"), None, false), [Key::Char('x')]);
    }

    #[test]
    fn alt_and_logo_chords_are_shortcuts_and_ctrl_with_alt_is_text() {
        assert!(is_chord(Modifiers::CTRL) && is_chord(Modifiers::ALT) && is_chord(Modifiers::META));
        assert!(!is_chord(Modifiers::NONE) && !is_chord(Modifiers::SHIFT));
        assert!(!is_chord(Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::NONE
        }));
    }

    #[test]
    fn the_plus_and_minus_keys_of_a_chord_are_the_same_whatever_shift_does() {
        for typed in ["=", "+"] {
            assert_eq!(translate(&character(typed), None, true), [Key::Char('+')]);
        }
        for typed in ["-", "_"] {
            assert_eq!(translate(&character(typed), None, true), [Key::Char('-')]);
        }
        assert_eq!(
            translate(&character("="), Some("="), false),
            [Key::Char('=')],
            "typed text is left alone"
        );
    }

    #[test]
    fn a_ctrl_chord_is_its_lowercase_letter() {
        assert_eq!(translate(&character("C"), Some("\u{3}"), true), [Key::Char('c')]);
        assert_eq!(translate(&character("v"), None, true), [Key::Char('v')]);
    }
}
