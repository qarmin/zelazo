//! A field that takes a keyboard shortcut by pressing it: Qt's `QKeySequenceEdit`.

use std::sync::Arc;

use zelazo_app::{Element, Key, KeyChord, Modifiers, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, LayoutStyle, NodeKey, Role, Size, State, Value,
    tokens::{color, radius},
};

use crate::{
    icons::{Glyph, glyph},
    key_caps::key_caps,
    style::{boxed, colored, veiled},
};

const HEIGHT: f32 = 32.0;
const MIN_WIDTH: f32 = 180.0;
const CLEAR_ICON: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChordInput {
    /// The field was pressed: the next keys are the shortcut.
    Record,
    Pressed(Key, Modifiers),
    Clear,
    /// The focus went elsewhere: the shortcut stays as it was.
    Leave,
}

/// The shortcut of a [`chord_field`] and whether it waits for keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChordState {
    chord: Option<KeyChord>,
    recording: bool,
}

impl ChordState {
    pub fn new(chord: Option<KeyChord>) -> Self {
        Self {
            chord,
            recording: false,
        }
    }

    pub fn chord(&self) -> Option<KeyChord> {
        self.chord
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }

    /// Whether the shortcut changed. Escape gives the recording up, Backspace and Delete alone empty the field, and a
    /// letter alone is not taken: as a shortcut it could not be typed any more.
    pub fn apply(&mut self, input: ChordInput) -> bool {
        let before = self.chord;
        match input {
            ChordInput::Record => self.recording = true,
            ChordInput::Leave => self.recording = false,
            ChordInput::Clear => *self = Self::default(),
            ChordInput::Pressed(key, modifiers) if self.recording => self.take(key, modifiers),
            ChordInput::Pressed(..) => {}
        }
        self.chord != before
    }

    fn take(&mut self, key: Key, modifiers: Modifiers) {
        match key {
            Key::Escape if modifiers == Modifiers::NONE => self.recording = false,
            Key::Backspace | Key::Delete if modifiers == Modifiers::NONE => *self = Self::default(),
            _ if types(key, modifiers) => {}
            Key::Alt => {}
            _ => *self = Self::new(Some(KeyChord::new(key, modifiers))),
        }
    }
}

/// Whether the key writes or edits a text in a field, or moves the focus, unless a command modifier is held.
fn types(key: Key, modifiers: Modifiers) -> bool {
    let plain = !modifiers.ctrl && !modifiers.alt && !modifiers.meta;
    plain
        && matches!(
            key,
            Key::Char(_) | Key::Space | Key::Enter | Key::Tab | Key::Backspace | Key::Delete
        )
}

/// The words of a [`chord_field`], for a translation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChordLabels {
    pub press: String,
    pub none: String,
    pub clear: String,
}

impl Default for ChordLabels {
    fn default() -> Self {
        Self {
            press: "Press the keys".to_owned(),
            none: "None".to_owned(),
            clear: "Clear".to_owned(),
        }
    }
}

/// A field showing a shortcut as keys. A press, Enter or Space starts recording: the next keys pressed, whatever they do
/// elsewhere in the window, become the shortcut. The button in it (`<key>-clear`) empties it.
pub fn chord_field<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    name: impl Into<String>,
    state: &ChordState,
    on_input: impl Fn(ChordInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    chord_field_labeled(cx, key, name, state, &ChordLabels::default(), on_input)
}

/// [`chord_field`] in the words of another language.
pub fn chord_field_labeled<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    name: impl Into<String>,
    state: &ChordState,
    labels: &ChordLabels,
    on_input: impl Fn(ChordInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let on_input = Arc::new(on_input);
    let part = |part: &str| NodeKey::joined(key, part);
    let word =
        |word: &str| Element::text(part("-word"), word.to_owned()).style(colored(None, Some(color::ON_SURFACE_MUTED)));
    let shown = match state.chord {
        _ if state.recording => word(&labels.press),
        Some(chord) => key_caps(cx, part("-keys").as_str(), chord),
        None => word(&labels.none),
    };
    let border = if state.recording { color::ACCENT } else { color::BORDER };
    let field = Element::new(key, Role::Button)
        .named(name.into())
        .state(State {
            value: Some(Value::Text(state.chord.map_or_default(KeyChord::label))),
            ..State::default()
        })
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            align_items: Align::Center,
            padding: Edges::symmetric(0.0, cx.space(Space::Sm)),
            gap: cx.space(Space::Sm),
            min_size: Size {
                width: Dimension::Px(cx.beside_text(MIN_WIDTH)),
                height: Dimension::Px(cx.line_box(HEIGHT)),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(boxed(color::SURFACE_VARIANT, Some(border), radius::SM))
        .on_press(on_input(ChordInput::Record))
        .on_blur(on_input(ChordInput::Leave))
        .child(shown)
        .child(Element::container(part("-space")).grow());
    let field = if state.recording {
        let pressed = Arc::clone(&on_input);
        field.on_shortcut(move |key, modifiers| {
            // Tab still goes on to the next field, or the keyboard could not leave this one.
            let leaves = key == Key::Tab && types(key, modifiers);
            (!leaves).then(|| pressed(ChordInput::Pressed(key, modifiers)))
        })
    } else {
        field
    };
    if state.chord.is_none() || state.recording {
        return field;
    }
    let clear = Element::new(part("-clear"), Role::Button)
        .named(labels.clear.clone())
        .keeps_focus()
        .style(veiled(cx))
        .on_press(on_input(ChordInput::Clear))
        .child(glyph(part("-clear-icon").as_str(), Glyph::Close, CLEAR_ICON));
    field.child(clear)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recording() -> ChordState {
        let mut state = ChordState::new("Ctrl+S".parse().ok());
        assert!(!state.apply(ChordInput::Record));
        state
    }

    fn shown(state: ChordState) -> String {
        state.chord().map_or_default(|chord| chord.to_string())
    }

    #[test]
    fn the_keys_pressed_become_the_shortcut_only_while_it_records() {
        let mut state = recording();
        assert!(state.apply(ChordInput::Pressed(Key::Char('o'), Modifiers::CTRL)));
        assert_eq!((shown(state).as_str(), state.is_recording()), ("Ctrl+O", false));
        assert!(!state.apply(ChordInput::Pressed(Key::Char('p'), Modifiers::CTRL)));
        assert_eq!(shown(state), "Ctrl+O");
        state.apply(ChordInput::Record);
        assert!(state.apply(ChordInput::Pressed(Key::F(5), Modifiers::NONE)));
        assert_eq!(shown(state), "F5");
    }

    #[test]
    fn keys_that_type_are_not_taken_and_it_goes_on_recording() {
        let mut state = recording();
        let shift = Modifiers {
            shift: true,
            ..Modifiers::NONE
        };
        for (key, modifiers) in [
            (Key::Char('k'), Modifiers::NONE),
            (Key::Char('k'), shift),
            (Key::Tab, shift),
        ] {
            assert!(!state.apply(ChordInput::Pressed(key, modifiers)));
            assert!(state.is_recording());
        }
        assert!(state.apply(ChordInput::Pressed(Key::Delete, Modifiers::CTRL)));
        assert_eq!(shown(state), "Ctrl+Delete");
    }

    #[test]
    fn escape_keeps_it_and_backspace_empties_it() {
        let mut state = recording();
        assert!(!state.apply(ChordInput::Pressed(Key::Escape, Modifiers::NONE)));
        assert_eq!((shown(state).as_str(), state.is_recording()), ("Ctrl+S", false));
        let mut state = recording();
        assert!(state.apply(ChordInput::Pressed(Key::Backspace, Modifiers::NONE)));
        assert_eq!(state, ChordState::default());
        let mut state = recording();
        state.apply(ChordInput::Leave);
        assert_eq!((shown(state).as_str(), state.is_recording()), ("Ctrl+S", false));
    }
}
