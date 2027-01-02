//! What the keyboard of a window says beyond the key itself: the layout it is switched to and the modifiers as the system
//! means them.

use winit::keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use zelazo_app::{Key, Modifiers};

use crate::keys;

/// One key going down, as winit tells it.
#[derive(Clone, Copy)]
pub struct Stroke<'a> {
    pub logical: &'a WinitKey,
    pub physical: PhysicalKey,
    /// What it types.
    pub text: Option<&'a str>,
    /// The key as if nothing was held, where winit tells it: Option and a letter of a Mac is another character.
    pub bare: Option<&'a WinitKey>,
}

#[derive(Debug)]
pub struct Keyboard {
    apple: bool,
    /// The last letter typed was of a script other than Latin, so the signs on the keys are of such a layout too.
    other_script: bool,
    /// Keys that went down in another window before this one got the keyboard: their presses were meant for that one.
    held_before: Vec<PhysicalKey>,
    /// What each key held was read as when it went down.
    down: Vec<(PhysicalKey, Vec<Key>)>,
    /// The left button went down with Control on a Mac, which is the secondary click there.
    control_click: bool,
    /// Alt went down alone, and nothing else has happened since.
    alt_alone: bool,
}

impl Keyboard {
    pub fn new(apple: bool) -> Self {
        Self {
            apple,
            other_script: false,
            held_before: Vec::new(),
            down: Vec::new(),
            control_click: false,
            alt_alone: false,
        }
    }

    pub fn of_this_system() -> Self {
        #[cfg(target_family = "wasm")]
        let apple = web_sys::window()
            .and_then(|window| window.navigator().platform().ok())
            .is_some_and(|platform| ["Mac", "iPhone", "iPad"].iter().any(|name| platform.starts_with(name)));
        #[cfg(not(target_family = "wasm"))]
        let apple = zelazo_app::Os::current() == zelazo_app::Os::MacOs;
        Self::new(apple)
    }

    pub fn is_apple(&self) -> bool {
        self.apple
    }

    /// The modifiers held: on a Mac Command is `ctrl`, the one shortcuts are made with, and Control is `meta`.
    pub fn modifiers(&self, held: ModifiersState) -> Modifiers {
        let (ctrl, meta) = if self.apple {
            (held.super_key(), held.control_key())
        } else {
            (held.control_key(), held.super_key())
        };
        Modifiers {
            shift: held.shift_key(),
            ctrl,
            alt: held.alt_key(),
            meta,
        }
    }

    /// Whether a stroke is none of this window: the key was held when it got the keyboard, which winit tells as a
    /// `synthetic` press on X11 and Windows, and repeats or comes up now.
    pub fn is_of_another_window(&mut self, key: PhysicalKey, pressed: bool, synthetic: bool) -> bool {
        if pressed && synthetic {
            self.held_before.push(key);
            return true;
        }
        let before = self.held_before.contains(&key);
        if before && !pressed {
            self.held_before.retain(|held| *held != key);
        }
        before
    }

    /// Hears a key going down or up; whether this ends Alt pressed and let go alone. Alt with Shift or Ctrl held is not
    /// alone: systems switch the layout of the keyboard with them. `repeat`: Windows repeats Alt while it is held.
    pub fn taps_alt(&mut self, key: &WinitKey, pressed: bool, repeat: bool, held: Modifiers) -> bool {
        let alt = *key == WinitKey::Named(NamedKey::Alt) && !self.apple;
        if pressed {
            let others = Modifiers { alt: false, ..held };
            self.alt_alone = alt && others == Modifiers::NONE && (!repeat || self.alt_alone);
            return false;
        }
        std::mem::take(&mut self.alt_alone) && alt
    }

    /// Something other than a key happened: a press, a wheel, the window losing the keyboard or moving.
    pub fn alt_is_used(&mut self) {
        self.alt_alone = false;
    }

    /// Whether the left button going down or up is the secondary one.
    pub fn left_is_secondary(&mut self, pressed: bool, held: Modifiers) -> bool {
        if pressed {
            self.control_click = self.apple && held.meta;
            return self.control_click;
        }
        std::mem::take(&mut self.control_click)
    }

    /// As `read`, and remembers what to let go of.
    pub fn pressed(&mut self, stroke: Stroke<'_>, held: Modifiers, typing: bool) -> (Vec<Key>, Modifiers) {
        let read = self.read(stroke, held, typing);
        self.released(stroke.physical);
        self.down.push((stroke.physical, read.0.clone()));
        read
    }

    /// The framework keys a key going up is the end of: those it was read as when it went down. By now Shift, Ctrl or the
    /// layout may be another, and winit names it by them: `!` for the key that typed `1`.
    pub fn released(&mut self, key: PhysicalKey) -> Vec<Key> {
        let at = self.down.iter().position(|(held, _)| *held == key);
        at.map_or_default(|at| self.down.swap_remove(at).1)
    }

    /// The framework keys of one stroke, and the modifiers they come with. `typing`: a text field has the focus, so
    /// Option with a letter on a Mac is the character it types and not a shortcut.
    fn read(&mut self, stroke: Stroke<'_>, held: Modifiers, typing: bool) -> (Vec<Key>, Modifiers) {
        self.learn(stroke.logical);
        let option_only = self.apple && held.alt && !held.ctrl && !held.meta;
        if option_only && typing && matches!(stroke.logical, WinitKey::Character(_)) {
            let plain = Modifiers { alt: false, ..held };
            return (keys::translate(stroke.logical, stroke.text, false), plain);
        }
        if !self.is_chord(held) {
            return (keys::translate(stroke.logical, stroke.text, false), held);
        }
        let named = match stroke.bare {
            Some(bare) if self.apple && held.alt => bare,
            _ => stroke.logical,
        };
        let latin = self.latin(named, stroke.physical, held.shift);
        let named = latin.as_ref().unwrap_or(named);
        (keys::translate(named, stroke.text, true), held)
    }

    /// Whether a character key with these modifiers is a shortcut. Ctrl and Alt together are `AltGr` on Windows, which
    /// types the character; a Mac has no such pair.
    fn is_chord(&self, held: Modifiers) -> bool {
        if self.apple {
            held.ctrl || held.alt || held.meta
        } else {
            held.ctrl != held.alt || held.meta
        }
    }

    fn learn(&mut self, key: &WinitKey) {
        let WinitKey::Character(text) = key else { return };
        if let Some(letter) = text.chars().find(|character| character.is_alphabetic()) {
            self.other_script = !is_latin(letter);
        }
    }

    /// The key a shortcut is named by on a layout of another script: what is on it on a US keyboard, as GTK, Qt and the
    /// browsers do it, because no shortcut is written in Cyrillic or Greek. `None` leaves the key as it is.
    fn latin(&self, key: &WinitKey, physical: PhysicalKey, shift: bool) -> Option<WinitKey> {
        let (WinitKey::Character(text), PhysicalKey::Code(code)) = (key, physical) else {
            return None;
        };
        let first = text.chars().next()?;
        // Such layouts also put signs where Latin ones have letters and signs of their own: W is ' on a Hebrew one.
        let foreign = !is_latin(first) || (self.other_script && first.is_ascii_punctuation() && !is_digit(code));
        let character = if foreign {
            us_character(code, shift)?
        } else {
            return None;
        };
        Some(WinitKey::Character(character.to_string().into()))
    }
}

fn is_latin(character: char) -> bool {
    matches!(character, '\0'..='\u{24f}' | '\u{1e00}'..='\u{1eff}')
}

fn is_digit(code: KeyCode) -> bool {
    us_character(code, false).is_some_and(|character| character.is_ascii_digit())
}

/// What a key types on a US keyboard, letters always small and digits without Shift.
fn us_character(code: KeyCode, shift: bool) -> Option<char> {
    let (plain, shifted) = match code {
        KeyCode::KeyA => ('a', 'a'),
        KeyCode::KeyB => ('b', 'b'),
        KeyCode::KeyC => ('c', 'c'),
        KeyCode::KeyD => ('d', 'd'),
        KeyCode::KeyE => ('e', 'e'),
        KeyCode::KeyF => ('f', 'f'),
        KeyCode::KeyG => ('g', 'g'),
        KeyCode::KeyH => ('h', 'h'),
        KeyCode::KeyI => ('i', 'i'),
        KeyCode::KeyJ => ('j', 'j'),
        KeyCode::KeyK => ('k', 'k'),
        KeyCode::KeyL => ('l', 'l'),
        KeyCode::KeyM => ('m', 'm'),
        KeyCode::KeyN => ('n', 'n'),
        KeyCode::KeyO => ('o', 'o'),
        KeyCode::KeyP => ('p', 'p'),
        KeyCode::KeyQ => ('q', 'q'),
        KeyCode::KeyR => ('r', 'r'),
        KeyCode::KeyS => ('s', 's'),
        KeyCode::KeyT => ('t', 't'),
        KeyCode::KeyU => ('u', 'u'),
        KeyCode::KeyV => ('v', 'v'),
        KeyCode::KeyW => ('w', 'w'),
        KeyCode::KeyX => ('x', 'x'),
        KeyCode::KeyY => ('y', 'y'),
        KeyCode::KeyZ => ('z', 'z'),
        KeyCode::Digit0 => ('0', '0'),
        KeyCode::Digit1 => ('1', '1'),
        KeyCode::Digit2 => ('2', '2'),
        KeyCode::Digit3 => ('3', '3'),
        KeyCode::Digit4 => ('4', '4'),
        KeyCode::Digit5 => ('5', '5'),
        KeyCode::Digit6 => ('6', '6'),
        KeyCode::Digit7 => ('7', '7'),
        KeyCode::Digit8 => ('8', '8'),
        KeyCode::Digit9 => ('9', '9'),
        KeyCode::Comma => (',', '<'),
        KeyCode::Period => ('.', '>'),
        KeyCode::Slash => ('/', '?'),
        KeyCode::Semicolon => (';', ':'),
        KeyCode::Quote => ('\'', '"'),
        KeyCode::BracketLeft => ('[', '{'),
        KeyCode::BracketRight => (']', '}'),
        KeyCode::Backslash => ('\\', '|'),
        KeyCode::Backquote => ('`', '~'),
        KeyCode::Minus => ('-', '_'),
        KeyCode::Equal => ('=', '+'),
        _ => return None,
    };
    Some(if shift { shifted } else { plain })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL_ALT: Modifiers = Modifiers {
        alt: true,
        ..Modifiers::CTRL
    };

    fn stroke(keyboard: &mut Keyboard, text: &str, code: KeyCode, held: Modifiers) -> Vec<Key> {
        let logical = WinitKey::Character(text.into());
        let stroke = Stroke {
            logical: &logical,
            physical: PhysicalKey::Code(code),
            text: Some(text),
            bare: None,
        };
        keyboard.read(stroke, held, false).0
    }

    #[test]
    fn a_shortcut_on_a_layout_of_another_script_is_the_latin_letter_of_the_key() {
        let cases = [
            ("с", KeyCode::KeyC, 'c'),
            ("С", KeyCode::KeyC, 'c'),
            ("ψ", KeyCode::KeyC, 'c'),
            ("ב", KeyCode::KeyC, 'c'),
            ("لا", KeyCode::KeyB, 'b'),
            ("х", KeyCode::BracketLeft, '['),
            ("۱", KeyCode::Digit1, '1'),
        ];
        for (typed, code, latin) in cases {
            let mut keyboard = Keyboard::new(false);
            assert_eq!(
                stroke(&mut keyboard, typed, code, Modifiers::CTRL),
                [Key::Char(latin)],
                "{typed}"
            );
            let plain = stroke(&mut keyboard, typed, code, Modifiers::NONE);
            assert_eq!(
                plain,
                typed.chars().map(Key::Char).collect::<Vec<_>>(),
                "typed text stays"
            );
        }
    }

    #[test]
    fn a_shortcut_on_a_latin_layout_is_the_letter_printed_on_the_key() {
        let mut keyboard = Keyboard::new(false);
        // Dvorak, German and Polish.
        for (typed, code) in [(',', KeyCode::KeyW), ('ö', KeyCode::Semicolon), ('ł', KeyCode::KeyL)] {
            assert_eq!(
                stroke(&mut keyboard, &typed.to_string(), code, Modifiers::CTRL),
                [Key::Char(typed)]
            );
        }
    }

    #[test]
    fn a_sign_is_read_by_its_place_once_the_layout_typed_a_letter_of_another_script() {
        let mut keyboard = Keyboard::new(false);
        stroke(&mut keyboard, "ש", KeyCode::KeyA, Modifiers::NONE);
        assert_eq!(
            stroke(&mut keyboard, "'", KeyCode::KeyW, Modifiers::CTRL),
            [Key::Char('w')]
        );
        assert_eq!(
            stroke(&mut keyboard, ".", KeyCode::Slash, Modifiers::CTRL),
            [Key::Char('/')]
        );
        let held = Modifiers::CTRL_SHIFT;
        assert_eq!(stroke(&mut keyboard, ",", KeyCode::Slash, held), [Key::Char('?')]);
        assert_eq!(
            stroke(&mut keyboard, "-", KeyCode::Minus, Modifiers::CTRL),
            [Key::Char('-')]
        );
        stroke(&mut keyboard, "a", KeyCode::KeyA, Modifiers::NONE);
        assert_eq!(
            stroke(&mut keyboard, "'", KeyCode::KeyQ, Modifiers::CTRL),
            [Key::Char('\'')]
        );
    }

    #[test]
    fn ctrl_with_alt_is_text_but_not_on_a_mac() {
        let chords = |apple| {
            let keyboard = Keyboard::new(apple);
            [
                Modifiers::CTRL,
                Modifiers::ALT,
                Modifiers::META,
                CTRL_ALT,
                Modifiers::SHIFT,
                Modifiers::NONE,
            ]
            .map(|held| keyboard.is_chord(held))
        };
        assert_eq!(chords(false), [true, true, true, false, false, false]);
        assert_eq!(chords(true), [true, true, true, true, false, false]);
    }

    #[test]
    fn command_is_ctrl_on_a_mac_and_control_is_meta() {
        let held = |apple, state| Keyboard::new(apple).modifiers(state);
        assert_eq!(held(true, ModifiersState::SUPER), Modifiers::CTRL);
        assert_eq!(held(true, ModifiersState::CONTROL), Modifiers::META);
        assert_eq!(held(false, ModifiersState::CONTROL), Modifiers::CTRL);
        assert_eq!(held(false, ModifiersState::SUPER), Modifiers::META);
    }

    #[test]
    fn option_types_in_a_field_of_a_mac_and_is_a_shortcut_elsewhere() {
        let (logical, bare) = (WinitKey::Character("ą".into()), WinitKey::Character("a".into()));
        let stroke = Stroke {
            logical: &logical,
            physical: PhysicalKey::Code(KeyCode::KeyA),
            text: Some("ą"),
            bare: Some(&bare),
        };
        let read = |apple, held, typing| Keyboard::new(apple).read(stroke, held, typing);
        assert_eq!(
            read(true, Modifiers::ALT, true),
            (vec![Key::Char('ą')], Modifiers::NONE)
        );
        assert_eq!(
            read(true, Modifiers::ALT, false),
            (vec![Key::Char('a')], Modifiers::ALT)
        );
        assert_eq!(read(true, CTRL_ALT, true), (vec![Key::Char('a')], CTRL_ALT));
        assert_eq!(
            read(false, Modifiers::ALT, true),
            (vec![Key::Char('ą')], Modifiers::ALT)
        );
    }

    #[test]
    fn a_key_going_up_is_the_one_that_went_down_whatever_is_held_by_then() {
        let mut keyboard = Keyboard::new(false);
        let mut press = |text: &str, code, held| {
            let logical = WinitKey::Character(text.into());
            let stroke = Stroke {
                logical: &logical,
                physical: PhysicalKey::Code(code),
                text: Some(text),
                bare: None,
            };
            keyboard.pressed(stroke, held, false);
        };
        press("1", KeyCode::Digit1, Modifiers::NONE);
        press("с", KeyCode::KeyC, Modifiers::CTRL);
        press("с", KeyCode::KeyC, Modifiers::CTRL);
        let mut up = |code| keyboard.released(PhysicalKey::Code(code));
        assert_eq!(up(KeyCode::KeyC), [Key::Char('c')], "Ctrl was let go first");
        assert_eq!(up(KeyCode::KeyC), [], "once, however often it repeated");
        assert_eq!(up(KeyCode::Digit1), [Key::Char('1')], "Shift went down meanwhile");
    }

    #[test]
    fn a_key_held_since_before_the_focus_is_heard_once_it_was_let_go() {
        let mut keyboard = Keyboard::new(false);
        let (enter, other) = (PhysicalKey::Code(KeyCode::Enter), PhysicalKey::Code(KeyCode::KeyA));
        let mut foreign = |key, pressed, synthetic| keyboard.is_of_another_window(key, pressed, synthetic);
        assert!(foreign(enter, true, true));
        assert!(foreign(enter, true, false), "its repeats");
        assert!(!foreign(other, true, false), "another key is heard");
        assert!(foreign(enter, false, false));
        assert!(!foreign(enter, true, false), "pressed anew");
        assert!(
            !foreign(enter, false, true),
            "the release winit tells when the focus goes"
        );
    }

    #[test]
    fn option_with_an_arrow_keeps_option() {
        let left = WinitKey::Named(winit::keyboard::NamedKey::ArrowLeft);
        let stroke = Stroke {
            logical: &left,
            physical: PhysicalKey::Code(KeyCode::ArrowLeft),
            text: None,
            bare: None,
        };
        let read = Keyboard::new(true).read(stroke, Modifiers::ALT, true);
        assert_eq!(read, (vec![Key::Left], Modifiers::ALT));
    }

    #[test]
    fn a_click_with_control_on_a_mac_is_the_secondary_one_until_it_is_let_go() {
        let mut mac = Keyboard::new(true);
        assert!(mac.left_is_secondary(true, Modifiers::META));
        assert!(mac.left_is_secondary(false, Modifiers::NONE));
        assert!(!mac.left_is_secondary(true, Modifiers::CTRL));
        assert!(!mac.left_is_secondary(false, Modifiers::META));
        assert!(!Keyboard::new(false).left_is_secondary(true, Modifiers::META));
    }

    fn alt(keyboard: &mut Keyboard, pressed: bool, held: Modifiers) -> bool {
        keyboard.taps_alt(&WinitKey::Named(NamedKey::Alt), pressed, false, held)
    }

    #[test]
    fn alt_let_go_alone_is_a_tap_whenever_its_modifier_is_told() {
        for held in [Modifiers::NONE, Modifiers::ALT] {
            let mut keyboard = Keyboard::new(false);
            assert!(!alt(&mut keyboard, true, held));
            assert!(!keyboard.taps_alt(&WinitKey::Named(NamedKey::Alt), true, true, Modifiers::ALT));
            assert!(alt(&mut keyboard, false, Modifiers::ALT));
            assert!(!alt(&mut keyboard, false, Modifiers::NONE), "only once");
        }
    }

    #[test]
    fn alt_used_with_anything_else_is_no_tap() {
        let letter = WinitKey::Character("f".into());
        let mut keyboard = Keyboard::new(false);
        alt(&mut keyboard, true, Modifiers::NONE);
        keyboard.taps_alt(&letter, true, false, Modifiers::ALT);
        keyboard.taps_alt(&letter, false, false, Modifiers::ALT);
        assert!(!keyboard.taps_alt(&WinitKey::Named(NamedKey::Alt), true, true, Modifiers::ALT));
        assert!(
            !alt(&mut keyboard, false, Modifiers::ALT),
            "Windows repeats Alt still held"
        );

        alt(&mut keyboard, true, Modifiers::NONE);
        keyboard.alt_is_used();
        assert!(!alt(&mut keyboard, false, Modifiers::ALT), "a press or a wheel");

        alt(&mut keyboard, true, Modifiers::SHIFT);
        assert!(
            !alt(&mut keyboard, false, Modifiers::ALT),
            "Shift and Alt switch the layout"
        );

        let mut mac = Keyboard::new(true);
        alt(&mut mac, true, Modifiers::NONE);
        assert!(!alt(&mut mac, false, Modifiers::ALT));
    }
}
