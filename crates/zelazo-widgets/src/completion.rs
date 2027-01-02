//! Suggestions for the word at the caret, in a list under it: egui's `CompletionPopup`, the completion of every code
//! editor. `combo_box` completes the whole text of a field instead.

use std::sync::Arc;

use zelazo_app::{Element, Key, Modifiers, Space, ViewCx};
use zelazo_behavior::ensure_visible;
use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, Layer, LayoutStyle, NodeKey, Overflow, Role, Size, State,
    tokens::{color, elevation, motion, radius, typography},
};

use crate::{
    combo_state::{ComboMove, moved},
    completion_state::{Completed, CompletionInput, CompletionQuery, CompletionState, Suggestion},
    direction::under,
    style::{boxed, colored, token, veiled},
};

const ROW_HEIGHT: f32 = 26.0;
const LIST_PADDING: f32 = 4.0;
const LIST_GAP: f32 = 2.0;
const LEAST_WIDTH: f32 = 160.0;
const MOST_WIDTH: f32 = 420.0;
const SCROLL_BAR_ROOM: f32 = 8.0;
/// The half shows that the list goes on.
const MOST_ROWS_SHOWN: f32 = 7.5;
/// Nobody walks further down than this instead of typing another letter.
const MOST_ROWS: usize = 50;

type OnInput<Msg> = Arc<dyn Fn(CompletionInput) -> Msg + Send + Sync>;

/// A text field with suggestions for the word at its caret. `query` is [`CompletionQuery::in_text`] or
/// [`CompletionQuery::in_editor`] for the field with the key `key`; `suggest` answers it, the best first, of which 50
/// are listed; `field` builds the field with the list it is given (`TextInput::build_with_popup`,
/// `TextArea::build_with_popup`, `CodeEditor::build_with_popup`).
///
/// The list comes once a letter of the word is typed, or with Ctrl+Space; not for a word the caret only came to. Up and
/// Down and the page keys mark, Enter and Tab take the marked one, Escape closes the list until the word changes, all other keys go on
/// typing. The list has the key `<key>-suggestions` and a row `<key>-suggestion-<place>`.
pub fn with_completion<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    state: &CompletionState,
    query: Option<CompletionQuery>,
    suggest: impl FnOnce(&CompletionQuery) -> Vec<Suggestion>,
    field: impl FnOnce(Option<Element<Msg>>) -> Element<Msg>,
    on_input: impl Fn(CompletionInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let Some(query) = query else {
        return field(None);
    };
    let mut suggestions = if state.wants(&query) {
        suggest(&query)
    } else {
        Vec::new()
    };
    suggestions.truncate(MOST_ROWS);
    if matches!(suggestions.as_slice(), [only] if only.insert == query.word) {
        suggestions.clear();
    }
    let list = List {
        cx,
        key,
        marked: state.marked(&query, suggestions.len()),
        query,
        suggestions,
        on_input: Arc::new(on_input),
    };
    let popup = (!list.suggestions.is_empty()).then(|| list.popup());
    let on_input = Arc::clone(&list.on_input);
    let keys = list.into_keys();
    field(popup).on_key_first(move |key, modifiers| keys.input(key, modifiers).map(|input| on_input(input)))
}

struct List<'a, Msg> {
    cx: &'a ViewCx,
    key: &'a str,
    query: CompletionQuery,
    suggestions: Vec<Suggestion>,
    marked: usize,
    on_input: OnInput<Msg>,
}

impl<Msg: Clone + 'static> List<'_, Msg> {
    fn into_keys(self) -> Keys {
        Keys {
            count: self.suggestions.len(),
            marked: self.marked,
            insert: self
                .suggestions
                .into_iter()
                .nth(self.marked)
                .map(|suggestion| suggestion.insert),
            query: self.query,
        }
    }

    fn popup(&self) -> Element<Msg> {
        let key = NodeKey::joined(self.key, "-suggestions");
        let row_height = self.cx.line_box(ROW_HEIGHT);
        let content = row_height * self.suggestions.len() as f32;
        let height = content.min(row_height * MOST_ROWS_SHOWN);
        let shown = self.cx.viewport(key.as_str()).map_or(height, |size| {
            (size.height - 2.0 * LIST_PADDING).clamp(row_height, height)
        });
        let y = ensure_visible(
            self.cx.scroll(key.as_str()).y,
            f64::from(row_height) * self.marked as f64,
            f64::from(row_height),
            f64::from(content),
            f64::from(shown),
        );
        let mut style = boxed(color::SURFACE, Some(color::BORDER), radius::SM);
        style.effects.elevation = Some(token(elevation::HIGH));
        style.effects.motion = Some(token(motion::QUICK));
        Element::new(key, Role::List)
            .named("Suggestions")
            .layer(Layer::Popup)
            .anchored(under(self.cx, LIST_GAP).fit())
            // The field keeps the focus and the caret.
            .keeps_focus()
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                padding: Edges::all(LIST_PADDING),
                size: Size {
                    width: Dimension::Px(self.width()),
                    height: Dimension::Px(height + 2.0 * LIST_PADDING),
                },
                overflow_y: Overflow::Scroll,
                // The caret it is a child of is a hair wide.
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(style)
            .scroll_to(self.query.reveal_of(self.marked), y)
            .with_children(self.suggestions.iter().enumerate().map(|(row, _)| self.row(row)))
    }

    /// As wide as its longest row: texts that are cut with an ellipsis ask for no width of their own.
    fn width(&self) -> f32 {
        let text = |text: &str, typography: &str| self.cx.text_width(text, typography).unwrap_or_default();
        let row = |suggestion: &Suggestion| {
            let note = suggestion.note.as_ref().map_or(0.0, |note| {
                2.0 * self.cx.space(Space::Md) + text(note, typography::CAPTION)
            });
            text(&suggestion.insert, typography::BODY) + note
        };
        let widest = self.suggestions.iter().map(row).fold(0.0, f32::max);
        // Rounded up, or a fraction of a pixel would cut the longest one.
        let around = 2.0 * (LIST_PADDING + self.cx.space(Space::Sm)) + SCROLL_BAR_ROOM;
        // The window, not a percentage: the list is a child of the caret, a hair wide.
        let most = Some(self.cx.window_size().0).filter(|width| *width > 0.0);
        let widest_list = self.cx.beside_text(MOST_WIDTH);
        let most = most.map_or(widest_list, |width| width.min(widest_list));
        (widest + around).ceil().max(self.cx.beside_text(LEAST_WIDTH)).min(most)
    }

    fn row(&self, row: usize) -> Element<Msg> {
        let key = NodeKey::formatted(format_args!("{}-suggestion-{row}", self.key));
        let part = |name: &str| NodeKey::joined(key.as_str(), name);
        let suggestion = self
            .suggestions
            .get(row)
            .cloned()
            .unwrap_or_else(|| Suggestion::new(""));
        let marked = row == self.marked;
        let style = if marked {
            boxed(color::SURFACE_VARIANT, None, radius::SM)
        } else {
            veiled(self.cx)
        };
        let accept = CompletionInput::Accept(Completed {
            query: self.query.clone(),
            insert: suggestion.insert.clone(),
        });
        let note = suggestion.note.map(|note| {
            let mut style = colored(None, Some(color::ON_SURFACE_MUTED));
            style.typography = Some(token(typography::CAPTION));
            Element::text(part("-note"), note).style(style).ellipsis()
        });
        Element::new(key.clone(), Role::ListItem)
            .named(suggestion.insert.clone())
            .state(State {
                selected: marked,
                ..State::default()
            })
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(self.cx.line_box(ROW_HEIGHT)),
                },
                padding: Edges::symmetric(0.0, self.cx.space(Space::Sm)),
                gap: self.cx.space(Space::Md),
                align_items: Align::Center,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(style)
            .keeps_focus()
            .on_press((self.on_input)(accept))
            .child(Element::text(part("-text"), suggestion.insert).ellipsis())
            .child(Element::container(part("-space")).grow())
            .with_children(note)
    }
}

/// What the keys of the field mean to its suggestions.
struct Keys {
    query: CompletionQuery,
    count: usize,
    marked: usize,
    /// The marked suggestion.
    insert: Option<String>,
}

impl Keys {
    fn input(&self, key: Key, modifiers: Modifiers) -> Option<CompletionInput> {
        if key == Key::Space && modifiers == Modifiers::CTRL {
            return Some(CompletionInput::Ask(self.query.clone()));
        }
        let insert = self.insert.as_ref()?;
        if modifiers != Modifiers::NONE {
            return None;
        }
        let mark = |index| Some(CompletionInput::Mark(self.query.clone(), index));
        match key {
            Key::Down => mark((self.marked + 1) % self.count),
            Key::Up => mark((self.marked + self.count - 1) % self.count),
            Key::PageDown => mark(moved(Some(self.marked), ComboMove::PageDown, self.count)),
            Key::PageUp => mark(moved(Some(self.marked), ComboMove::PageUp, self.count)),
            Key::Enter | Key::Tab => Some(CompletionInput::Accept(Completed {
                query: self.query.clone(),
                insert: insert.clone(),
            })),
            Key::Escape => Some(CompletionInput::Dismiss(self.query.clone())),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::completion_state::is_word_char;

    fn keys(insert: Option<&str>, count: usize, marked: usize) -> Keys {
        let cx = ViewCx::default();
        assert_eq!(
            CompletionQuery::in_text(&cx, "note", "pri", is_word_char),
            None,
            "no focus"
        );
        Keys {
            query: CompletionQuery {
                field: "note".to_owned(),
                word: "pri".to_owned(),
                line: 0,
                range: 0..3,
                typed: true,
            },
            count,
            marked,
            insert: insert.map(str::to_owned),
        }
    }

    #[test]
    fn a_list_takes_the_arrows_enter_tab_and_escape_and_leaves_the_rest() {
        let keys = keys(Some("print"), 3, 2);
        let marks = |key| match keys.input(key, Modifiers::NONE) {
            Some(CompletionInput::Mark(_, index)) => Some(index),
            _ => None,
        };
        assert_eq!((marks(Key::Down), marks(Key::Up)), (Some(0), Some(1)));
        assert_eq!((marks(Key::PageDown), marks(Key::PageUp)), (Some(2), Some(0)));
        for key in [Key::Enter, Key::Tab] {
            assert!(
                matches!(keys.input(key, Modifiers::NONE), Some(CompletionInput::Accept(done)) if done.insert == "print")
            );
        }
        assert!(matches!(
            keys.input(Key::Escape, Modifiers::NONE),
            Some(CompletionInput::Dismiss(_))
        ));
        assert_eq!(keys.input(Key::Left, Modifiers::NONE), None);
        assert_eq!(keys.input(Key::Down, Modifiers::SHIFT), None, "selects text");
    }

    #[test]
    fn without_a_list_only_ctrl_space_is_taken() {
        let keys = keys(None, 0, 0);
        assert_eq!(keys.input(Key::Enter, Modifiers::NONE), None);
        assert_eq!(keys.input(Key::Escape, Modifiers::NONE), None);
        assert!(matches!(
            keys.input(Key::Space, Modifiers::CTRL),
            Some(CompletionInput::Ask(_))
        ));
    }
}
