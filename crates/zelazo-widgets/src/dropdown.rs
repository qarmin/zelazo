use std::sync::Arc;

use zelazo_app::{Element, Key, Space, ViewCx};
use zelazo_ir::tokens::{color, elevation, motion, radius, typography};
use zelazo_ir::{
    Align, Anchor, AnchorSide, Dimension, Edges, FlexDirection, Justify, Layer, LayoutStyle, NodeKey, Overflow, Role,
    Shown, Size, State, Style, Value,
};

use crate::style::{boxed, token};

const OPTION_HEIGHT: f32 = 28.0;
const LIST_PADDING: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropdownInput {
    /// The trigger was pressed, or Enter or Space on it: open a closed list, close an open one.
    Toggle,
    /// Escape, or a press outside the dropdown.
    Close,
    /// An option was pressed, or an arrow key moved to it.
    Pick(usize),
}

/// Whether the list is open and which option is chosen, for applications that keep nothing better.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DropdownState {
    pub open: bool,
    pub selected: Option<usize>,
    /// A disabled dropdown looks muted, ignores events and never shows its list.
    pub disabled: bool,
}

impl DropdownState {
    /// Returns the option that was picked, if any; picking closes the list.
    pub fn apply(&mut self, input: DropdownInput) -> Option<usize> {
        match input {
            DropdownInput::Toggle => self.open = !self.open,
            DropdownInput::Close => self.open = false,
            DropdownInput::Pick(index) => {
                self.selected = Some(index);
                self.open = false;
                return Some(index);
            }
        }
        None
    }
}

/// A chosen option that opens into a list of all of them over the content below. Arrows pick the previous or next
/// option even while closed, as a native control does; Escape and a press anywhere outside close the list.
pub fn dropdown<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    name: &str,
    options: &[String],
    state: DropdownState,
    width: f32,
    on_input: impl Fn(DropdownInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let on_input: Arc<dyn Fn(DropdownInput) -> Msg + Send + Sync> = Arc::new(on_input);
    let shown = state
        .selected
        .and_then(|index| options.get(index))
        .cloned()
        .unwrap_or_default();
    let count = options.len();
    let initials: Vec<Option<char>> = options.iter().map(|option| option.chars().next().map(lower)).collect();
    let on_key = Arc::clone(&on_input);
    let selected = state.selected;
    let trigger_style = if state.disabled {
        let mut style = boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM);
        style.foreground = Some(token(color::ON_SURFACE_MUTED));
        style
    } else {
        boxed(color::SURFACE, Some(color::BORDER), radius::SM)
    };
    let trigger = Element::new(NodeKey::joined(key, "-trigger"), Role::ComboBox)
        .named(name.to_owned())
        .state(State {
            expanded: Some(state.open && !state.disabled),
            value: Some(Value::Text(shown.clone())),
            disabled: state.disabled,
            ..State::default()
        })
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(cx.controls().height),
            },
            padding: Edges::symmetric(0.0, cx.space(Space::Md)),
            align_items: Align::Center,
            justify: Justify::SpaceBetween,
            ..LayoutStyle::default()
        })
        .style(trigger_style)
        .on_press(on_input(DropdownInput::Toggle))
        .on_key(move |key, modifiers| match key {
            Key::Enter | Key::Space => Some(on_key(DropdownInput::Toggle)),
            Key::Escape => Some(on_key(DropdownInput::Close)),
            Key::Down if count > 0 => Some(on_key(DropdownInput::Pick(
                selected.map_or(0, |i| (i + 1).min(count - 1)),
            ))),
            Key::Up if count > 0 => Some(on_key(DropdownInput::Pick(selected.map_or(0, |i| i.saturating_sub(1))))),
            Key::Home if count > 0 => Some(on_key(DropdownInput::Pick(0))),
            Key::End if count > 0 => Some(on_key(DropdownInput::Pick(count - 1))),
            Key::Char(letter) if !modifiers.ctrl => {
                next_with_initial(&initials, selected, letter).map(|index| on_key(DropdownInput::Pick(index)))
            }
            _ => None,
        })
        .with_children([
            Element::text(NodeKey::joined(key, "-value"), shown),
            Element::text(NodeKey::joined(key, "-arrow"), "\u{25BC}").style(Style {
                typography: Some(token(typography::MONO)),
                foreground: Some(token(color::ON_SURFACE_MUTED)),
                ..Style::default()
            }),
        ]);
    let mut root = Element::container(key)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(trigger);
    if state.open && !state.disabled {
        let (on_list, on_outside) = (Arc::clone(&on_input), on_input);
        let list_key = NodeKey::joined(key, "-list");
        // A list cut to the room the window leaves scrolls; presses and the pointer land on options moved by it.
        let scrolled = cx.scroll(list_key.as_str()).y as f32;
        let touched = touched_option(cx, list_key.as_str(), count, scrolled);
        // The veil of a ghost button where the theme has one: clear at rest, so the options lie on the list's fill.
        let veil = cx.theme().optional_color(&token(color::GHOST)).is_some();
        let rows = options.iter().enumerate().map(|(index, option)| {
            let chosen = state.selected == Some(index);
            let fill = match (chosen, veil) {
                (true, _) => boxed(color::SURFACE_VARIANT, None, radius::SM),
                (false, true) => boxed(color::GHOST, None, radius::SM),
                (false, false) => Style::default(),
            };
            let fill = match touched.filter(|&(row, _)| row == index) {
                Some((_, shown)) => fill.shown_as(shown),
                None => fill,
            };
            Element::new(format!("{key}-option-{index}"), Role::ListItem)
                .named(option.clone())
                .state(State {
                    selected: chosen,
                    ..State::default()
                })
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Auto,
                        height: Dimension::Px(OPTION_HEIGHT),
                    },
                    padding: Edges::symmetric(0.0, cx.space(Space::Md)),
                    align_items: Align::Center,
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .style(fill)
                .child(Element::text(format!("{key}-option-{index}-label"), option.clone()))
        });
        let mut list_style = boxed(color::SURFACE, Some(color::BORDER), radius::SM);
        list_style.effects.elevation = Some(token(elevation::HIGH));
        list_style.effects.motion = Some(token(motion::QUICK));
        let list = Element::new(list_key, Role::List)
            .named(name.to_owned())
            .layer(Layer::Popup)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(width),
                    height: Dimension::Auto,
                },
                direction: FlexDirection::Column,
                padding: Edges::all(LIST_PADDING),
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            // Under the trigger, or over it where the window leaves more room there; a long list is cut to the room.
            .anchored(Anchor::new(AnchorSide::Bottom).gap(4.0).fit())
            .style(list_style)
            // One press target for all options: none of them steals the focus from the trigger as a Tab stop.
            .on_pointer_down(move |press| {
                let index = ((press.y + scrolled - LIST_PADDING) / OPTION_HEIGHT).floor().max(0.0) as usize;
                on_list(DropdownInput::Pick(index.min(count.saturating_sub(1))))
            })
            .with_children(rows);
        root = root.child(list).on_press_outside(on_outside(DropdownInput::Close));
    }
    root
}

/// The option under the pointer and whether a press is down on the list: the options do not hear the pointer, the
/// list does.
fn touched_option(cx: &ViewCx, list: &str, count: usize, scrolled: f32) -> Option<(usize, Shown)> {
    let (_, y) = cx.pointer_over(list)?;
    let index = (y + scrolled - LIST_PADDING) / OPTION_HEIGHT;
    if index < 0.0 || index >= count as f32 {
        return None;
    }
    let shown = if cx.is_pressed(list) {
        Shown::Pressed
    } else {
        Shown::Hovered
    };
    Some((index as usize, shown))
}

fn lower(letter: char) -> char {
    letter.to_lowercase().next().unwrap_or(letter)
}

/// Type-ahead, as a native select does: the first option after the chosen one that starts with `letter`, from the top
/// again past the last.
fn next_with_initial(initials: &[Option<char>], selected: Option<usize>, letter: char) -> Option<usize> {
    let letter = lower(letter);
    let start = selected.map_or(0, |index| index + 1);
    (0..initials.len())
        .map(|step| (start + step) % initials.len())
        .find(|&index| initials.get(index).copied().flatten() == Some(letter))
}

#[cfg(test)]
mod tests {
    use zelazo_app::{EventData, Modifiers};

    use super::*;

    #[test]
    fn a_letter_picks_the_next_option_it_starts_with_and_home_and_end_the_ends() {
        let cx = ViewCx::default();
        let options = ["Apple", "Pear", "plum", "Cherry"].map(String::from);
        let key_on = |selected: Option<usize>, key: Key, ctrl: bool| {
            let state = DropdownState {
                selected,
                ..DropdownState::default()
            };
            let built = dropdown(&cx, "d", "Fruit", &options, state, 200.0, |input| input).build();
            let data = EventData::Key {
                key,
                modifiers: Modifiers {
                    ctrl,
                    ..Modifiers::NONE
                },
            };
            built
                .handlers
                .get(&(NodeKey::new("d-trigger"), zelazo_ir::EventKind::Key))
                .and_then(|handler| handler.call(&data))
        };
        assert_eq!(key_on(Some(0), Key::Char('p'), false), Some(DropdownInput::Pick(1)));
        assert_eq!(key_on(Some(1), Key::Char('P'), false), Some(DropdownInput::Pick(2)));
        assert_eq!(
            key_on(Some(2), Key::Char('p'), false),
            Some(DropdownInput::Pick(1)),
            "from the top again"
        );
        assert_eq!(key_on(None, Key::Char('c'), false), Some(DropdownInput::Pick(3)));
        assert_eq!(key_on(Some(0), Key::Char('x'), false), None);
        assert_eq!(key_on(Some(0), Key::Char('p'), true), None, "Ctrl+P is not type-ahead");
        assert_eq!(key_on(Some(2), Key::Home, false), Some(DropdownInput::Pick(0)));
        assert_eq!(key_on(Some(0), Key::End, false), Some(DropdownInput::Pick(3)));
    }

    #[test]
    fn toggling_closing_and_picking_keep_the_state_straight() {
        let mut state = DropdownState::default();
        state.apply(DropdownInput::Toggle);
        assert!(state.open);
        assert_eq!(state.apply(DropdownInput::Pick(2)), Some(2));
        assert_eq!((state.open, state.selected), (false, Some(2)));
        state.apply(DropdownInput::Toggle);
        state.apply(DropdownInput::Close);
        assert!(!state.open);
    }

    #[test]
    fn a_disabled_dropdown_is_flagged_and_never_shows_its_list() {
        let cx = ViewCx::default();
        let state = DropdownState {
            open: true,
            selected: Some(0),
            disabled: true,
        };
        let options = ["A", "B"].map(String::from);
        let built = dropdown(&cx, "d", "D", &options, state, 100.0, |_| 0u8).build();
        let trigger = built.node.find(&NodeKey::new("d-trigger"));
        assert!(trigger.is_some_and(|node| node.state.disabled && node.state.expanded == Some(false)));
        assert!(built.node.find(&NodeKey::new("d-list")).is_none());
    }
}
