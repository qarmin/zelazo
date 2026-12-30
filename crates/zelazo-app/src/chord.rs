//! A key with its modifiers written the way menus show it (`Ctrl+Shift+N`, `Alt+Left`, `F5`, `Ctrl+,`), for
//! shortcuts an application reads from a settings file and shows next to its menu entries.

use std::{fmt, str::FromStr};

use crate::{Key, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyChord {
    pub key: Key,
    pub modifiers: Modifiers,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ChordError {
    #[error("no key in {0:?}")]
    NoKey(String),
    #[error("unknown key {0:?}")]
    UnknownKey(String),
    #[error("unknown modifier {0:?}")]
    UnknownModifier(String),
}

/// Named keys and the words they are written with; `Char` and `F` are spelled out separately.
const NAMED: [(Key, &str); 17] = [
    (Key::Tab, "Tab"),
    (Key::Enter, "Enter"),
    (Key::Space, "Space"),
    (Key::Escape, "Escape"),
    (Key::Up, "Up"),
    (Key::Down, "Down"),
    (Key::Left, "Left"),
    (Key::Right, "Right"),
    (Key::Home, "Home"),
    (Key::End, "End"),
    (Key::PageUp, "PageUp"),
    (Key::PageDown, "PageDown"),
    (Key::Backspace, "Backspace"),
    (Key::Delete, "Delete"),
    (Key::Insert, "Insert"),
    (Key::PrintScreen, "PrintScreen"),
    (Key::ContextMenu, "ContextMenu"),
];
/// Other spellings accepted when reading.
const ALIASES: [(Key, &str); 4] = [
    (Key::Escape, "Esc"),
    (Key::Delete, "Del"),
    (Key::Enter, "Return"),
    (Key::Insert, "Ins"),
];
const HIGHEST_F: u8 = 24;

impl KeyChord {
    pub fn new(key: Key, modifiers: Modifiers) -> Self {
        Self { key, modifiers }
    }
}

fn parse_key(word: &str) -> Option<Key> {
    let mut chars = word.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(Key::Char(c.to_ascii_lowercase()));
    }
    if let Some(n) = word
        .strip_prefix(['F', 'f'])
        .and_then(|n| n.parse::<u8>().ok())
        .filter(|n| (1..=HIGHEST_F).contains(n))
    {
        return Some(Key::F(n));
    }
    NAMED
        .iter()
        .chain(ALIASES.iter())
        .find(|(_, name)| name.eq_ignore_ascii_case(word))
        .map(|(key, _)| *key)
}

impl FromStr for KeyChord {
    type Err = ChordError;

    /// Words joined by `+`, modifiers first in any order (`Ctrl`/`Control`, `Shift`, `Alt`, `Super`/`Meta`), the key
    /// last; a single character is case-insensitive and `+` itself is written as the last word (`Ctrl++`).
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        let (mods, key) = match text.strip_suffix("++") {
            Some(rest) => (rest, "+"),
            None if text == "+" => ("", "+"),
            None => text.rsplit_once('+').unwrap_or(("", text)),
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(ChordError::NoKey(text.to_owned()));
        }
        let mut modifiers = Modifiers::NONE;
        for word in mods.split('+').map(str::trim).filter(|w| !w.is_empty()) {
            match word.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => modifiers.ctrl = true,
                "shift" => modifiers.shift = true,
                "alt" => modifiers.alt = true,
                "super" | "meta" | "logo" => modifiers.meta = true,
                _ => return Err(ChordError::UnknownModifier(word.to_owned())),
            }
        }
        let key = parse_key(key).ok_or_else(|| ChordError::UnknownKey(key.to_owned()))?;
        Ok(Self { key, modifiers })
    }
}

impl fmt::Display for KeyChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.modifiers;
        for (on, name) in [(m.ctrl, "Ctrl"), (m.shift, "Shift"), (m.alt, "Alt"), (m.meta, "Super")] {
            if on {
                write!(f, "{name}+")?;
            }
        }
        match self.key {
            Key::Char(c) => write!(f, "{}", c.to_ascii_uppercase()),
            Key::F(n) => write!(f, "F{n}"),
            named => {
                let name = NAMED
                    .iter()
                    .find(|(key, _)| *key == named)
                    .map_or("?", |(_, name)| name);
                f.write_str(name)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(text: &str) -> KeyChord {
        text.parse().unwrap()
    }

    #[test]
    fn chords_read_and_write_the_way_menus_show_them() {
        let ctrl_shift = Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::NONE
        };
        assert_eq!(chord("Ctrl+Shift+N"), KeyChord::new(Key::Char('n'), ctrl_shift));
        assert_eq!(chord("shift + ctrl + n"), chord("Ctrl+Shift+N"));
        assert_eq!(chord("F5"), KeyChord::new(Key::F(5), Modifiers::NONE));
        assert!(chord("Alt+Left").modifiers.alt);
        assert_eq!(chord("Ctrl+,").key, Key::Char(','));
        assert_eq!(chord("Ctrl++").key, Key::Char('+'));
        assert_eq!(chord("+"), KeyChord::new(Key::Char('+'), Modifiers::NONE));
        assert_eq!(chord("esc").key, Key::Escape);
        assert_eq!(chord("Super+Del").key, Key::Delete);
        for text in [
            "Ctrl+Shift+N",
            "F5",
            "Alt+Left",
            "Ctrl+,",
            "Ctrl++",
            "Super+Delete",
            "PageDown",
            "ContextMenu",
        ] {
            assert_eq!(chord(text).to_string(), text);
        }
        assert_eq!(chord("ctrl+del").to_string(), "Ctrl+Delete");
    }

    #[test]
    fn unknown_words_are_errors() {
        assert_eq!("Ctrl+".parse::<KeyChord>(), Err(ChordError::NoKey("Ctrl+".into())));
        assert_eq!(
            "Hyper+N".parse::<KeyChord>(),
            Err(ChordError::UnknownModifier("Hyper".into()))
        );
        assert_eq!(
            "Ctrl+Nope".parse::<KeyChord>(),
            Err(ChordError::UnknownKey("Nope".into()))
        );
        assert_eq!("F25".parse::<KeyChord>(), Err(ChordError::UnknownKey("F25".into())));
    }
}
