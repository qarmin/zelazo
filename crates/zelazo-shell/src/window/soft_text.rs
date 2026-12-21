//! Text input on Android: a soft keyboard that composes text (Gboard, SwiftKey, CJK methods) talks to an
//! `InputConnection`, which `NativeActivity` does not have. `jni_high::android::text_input` provides one; its events
//! become the same operations as a native input method's (`Session::ime_*`), and the focused field's text and selection
//! go back to the keyboard after each frame, so that it sees the text it types into.

use jni_high::android::text_input::{self, Event, Kind, State};
use winit::event_loop::EventLoopProxy;
use zelazo_app::{App, Key};
use zelazo_ir::{Capitalize, InputMode, NodeKey};
use zelazo_test::ImeField;

use super::{Handler, ShellEvent};

const KEYCODE_ENTER: i32 = 66;
const KEYCODE_DEL: i32 = 67;
const KEYCODE_FORWARD_DEL: i32 = 112;
const KEYCODE_TAB: i32 = 61;
const KEYCODE_ESCAPE: i32 = 111;
const KEYCODE_DPAD_UP: i32 = 19;
const KEYCODE_DPAD_DOWN: i32 = 20;
const KEYCODE_DPAD_LEFT: i32 = 21;
const KEYCODE_DPAD_RIGHT: i32 = 22;
const KEYCODE_MOVE_HOME: i32 = 122;
const KEYCODE_MOVE_END: i32 = 123;

/// What the keyboard was last told.
#[derive(Default)]
pub(super) struct SoftText {
    shown: bool,
    told: Option<State>,
    field: Option<NodeKey>,
}

impl SoftText {
    /// Shows the keyboard for `field`, hides it when there is none, and keeps the keyboard's copy of the text current.
    pub(super) fn sync(&mut self, proxy: &EventLoopProxy<ShellEvent>, field: Option<&ImeField>) {
        let Some(field) = field else {
            if self.shown {
                self.shown = false;
                self.told = None;
                self.field = None;
                if let Err(error) = text_input::hide() {
                    log::warn!("the soft keyboard could not be hidden: {error}");
                }
            }
            return;
        };
        let state = state_of(field);
        // Another field, or another kind of text, starts the keyboard over: its layout and suggestions follow the field.
        let restart = self.shown
            && (self.field.as_ref() != Some(&field.field)
                || self.told.as_ref().is_some_and(|told| told.kind != state.kind));
        if !self.shown || restart {
            if !self.shown {
                let proxy = proxy.clone();
                text_input::set_handler(move |event| drop(proxy.send_event(ShellEvent::SoftText(event))));
            }
            self.shown = true;
            self.field = Some(field.field.clone());
            if let Err(error) = text_input::show(&state) {
                log::warn!("the soft keyboard could not be shown: {error}");
            }
        } else if self.told.as_ref() != Some(&state)
            && let Err(error) = text_input::update(&state)
        {
            log::warn!("the soft keyboard could not be told the text: {error}");
        }
        self.told = Some(state);
    }
}

impl<A: App> Handler<A> {
    /// The keyboard did something to the text of the focused field.
    pub(super) fn soft_text_event(&mut self, event: Event) {
        self.apply_soft_text(event);
        text_input::event_processed();
        self.stale = true;
    }

    fn apply_soft_text(&mut self, event: Event) {
        let Some(field) = self.session.harness_mut().ime_field() else {
            return;
        };
        match event {
            Event::Commit(text) => self.session.ime_commit(&text),
            Event::Composing(text) => self.session.ime_preedit(&text, None),
            Event::FinishComposing => self.finish_composition(&field),
            Event::Delete { before, after } => {
                self.finish_composition(&field);
                let field = self.session.harness_mut().ime_field().unwrap_or(field);
                let (back, forward) = chars_around(&field, before, after);
                for _ in 0..back {
                    self.session.key(Key::Backspace);
                }
                for _ in 0..forward {
                    self.session.key(Key::Delete);
                }
            }
            Event::Key(code) => {
                if let Some(key) = key_of(code) {
                    self.finish_composition(&field);
                    self.session.key(key);
                }
            }
            Event::Action(_) => {
                self.finish_composition(&field);
                self.session.key(Key::Enter);
            }
            Event::Select { start, end } => {
                if let (Some(start), Some(end)) = (byte_of(&field.text, start), byte_of(&field.text, end)) {
                    self.session.ime_select(start, end);
                }
            }
            Event::Region { start, end } => {
                if let (Some(start), Some(end)) = (byte_of(&field.text, start), byte_of(&field.text, end)) {
                    self.session.ime_recompose(start, end);
                }
            }
        }
    }

    fn finish_composition(&mut self, field: &ImeField) {
        if let Some(range) = field.composing.clone()
            && let Some(text) = field.text.get(range)
        {
            self.session.ime_commit(text);
        }
    }
}

fn state_of(field: &ImeField) -> State {
    let units = |byte: usize| u32::try_from(utf16_of(&field.text, byte)).unwrap_or(u32::MAX);
    State {
        text: field.text.clone(),
        selection: (units(field.selection.start), units(field.selection.end)),
        composing: field
            .composing
            .as_ref()
            .map(|range| (units(range.start), units(range.end))),
        multiline: field.multiline,
        kind: kind_of(field.mode),
        capitalize: field.capitalize == Capitalize::Sentences,
    }
}

fn kind_of(mode: InputMode) -> Kind {
    match mode {
        InputMode::Digits => Kind::Decimal,
        InputMode::Email => Kind::Email,
        InputMode::Url => Kind::Url,
        InputMode::Phone => Kind::Phone,
        InputMode::Password => Kind::Password,
        _ => Kind::Text,
    }
}

fn utf16_of(text: &str, byte: usize) -> usize {
    text.get(..byte).map_or(0, |head| head.encode_utf16().count())
}

/// The byte offset of the UTF-16 offset `units`, `None` when it falls inside a character or past the end.
fn byte_of(text: &str, units: u32) -> Option<usize> {
    let mut counted = 0usize;
    let wanted = usize::try_from(units).ok()?;
    for (byte, character) in text.char_indices() {
        if counted == wanted {
            return Some(byte);
        }
        counted += character.len_utf16();
    }
    (counted == wanted).then_some(text.len())
}

/// How many characters the keyboard's UTF-16 counts before and after the selection are.
fn chars_around(field: &ImeField, before: u32, after: u32) -> (usize, usize) {
    let mut budget = usize::try_from(before).unwrap_or(0);
    let back = field.text[..field.selection.start]
        .chars()
        .rev()
        .take_while(|character| {
            let fits = budget >= character.len_utf16();
            if fits {
                budget -= character.len_utf16();
            }
            fits
        })
        .count();
    let mut budget = usize::try_from(after).unwrap_or(0);
    let forward = field.text[field.selection.end..]
        .chars()
        .take_while(|character| {
            let fits = budget >= character.len_utf16();
            if fits {
                budget -= character.len_utf16();
            }
            fits
        })
        .count();
    (back, forward)
}

fn key_of(code: i32) -> Option<Key> {
    Some(match code {
        KEYCODE_ENTER => Key::Enter,
        KEYCODE_DEL => Key::Backspace,
        KEYCODE_FORWARD_DEL => Key::Delete,
        KEYCODE_TAB => Key::Tab,
        KEYCODE_ESCAPE => Key::Escape,
        KEYCODE_DPAD_UP => Key::Up,
        KEYCODE_DPAD_DOWN => Key::Down,
        KEYCODE_DPAD_LEFT => Key::Left,
        KEYCODE_DPAD_RIGHT => Key::Right,
        KEYCODE_MOVE_HOME => Key::Home,
        KEYCODE_MOVE_END => Key::End,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_offsets_map_to_bytes_and_back() {
        let text = "a😀ż";
        assert_eq!(byte_of(text, 0), Some(0));
        assert_eq!(byte_of(text, 1), Some(1));
        assert_eq!(byte_of(text, 2), None, "inside the surrogate pair");
        assert_eq!(byte_of(text, 3), Some(5));
        assert_eq!(byte_of(text, 4), Some(7));
        assert_eq!(byte_of(text, 5), None);
        assert_eq!(utf16_of(text, 5), 3);
    }

    #[test]
    fn deleting_counts_characters_in_utf16_units() {
        let field = ImeField {
            text: "ab😀cd".to_owned(),
            selection: 6..6,
            composing: None,
            multiline: false,
            mode: InputMode::Text,
            capitalize: Capitalize::None,
            field: NodeKey::from("f"),
        };
        assert_eq!(chars_around(&field, 3, 1), (2, 1));
        assert_eq!(chars_around(&field, 1, 0), (1, 0));
    }
}
