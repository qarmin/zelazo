use winit::keyboard::{Key as WinitKey, NamedKey};
use zelazo_app::Key;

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

/// The framework keys of one winit key press. A chord with Ctrl is named by its lowercase letter, as the widgets
/// expect (`Ctrl+C` is `Char('c')` whatever Shift and Caps Lock say); anything else that produces text is that
/// text, one key per character.
pub fn translate(key: &WinitKey, text: Option<&str>, ctrl: bool) -> Vec<Key> {
    match key {
        WinitKey::Named(name) => named(*name).into_iter().collect(),
        WinitKey::Character(characters) if ctrl => {
            characters.chars().flat_map(char::to_lowercase).map(Key::Char).collect()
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
    fn a_ctrl_chord_is_its_lowercase_letter() {
        assert_eq!(translate(&character("C"), Some("\u{3}"), true), [Key::Char('c')]);
        assert_eq!(translate(&character("v"), None, true), [Key::Char('v')]);
    }
}
