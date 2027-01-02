use std::sync::Arc;

use zelazo_app::{Element, EventData, Handler, Space, ViewCx};
use zelazo_behavior::ensure_visible;
use zelazo_ir::{
    Align, Dimension, Edges, EventKind, FlexDirection, Justify, Layer, LayoutStyle, NodeKey, Overflow, Role, Shown,
    Size, State, Value,
    tokens::{color, elevation, motion, radius, typography},
};

use crate::{
    direction::under,
    dropdown_state::{DropdownInput, DropdownKeys, DropdownState},
    icons::{Glyph, glyph},
    option_sections::{OptionRow, OptionSections, Section, option_rows, rows_to_reveal, title_row},
    style::{boxed, token, veiled},
};

const OPTION_HEIGHT: f32 = 28.0;
const LIST_PADDING: f32 = 4.0;
const ARROW_GLYPH: f32 = 14.0;
const SCROLL_BAR_ROOM: f32 = 8.0;
/// How wide long options make the list of a narrower trigger.
const MOST_WIDTH: f32 = 420.0;

/// A chosen option that opens into a list of all of them over the content below. The arrows, the page keys, Home, End
/// and letters pick another option while the list is closed, as a native control does. In the open list they only mark
/// one: Enter, Space and Tab, which goes on from there, pick it, Escape and a press anywhere outside leave the choice as
/// it was. `on_input` is for [`DropdownState::apply`] with the same options. Without options no list opens.
pub fn dropdown<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    name: &str,
    options: &[impl AsRef<str>],
    state: &DropdownState,
    width: f32,
    on_input: impl Fn(DropdownInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let dropdown = Dropdown {
        cx,
        key,
        name,
        options,
        sections: &[],
        state,
        width,
    };
    dropdown.build(on_input)
}

/// A [`dropdown`] whose list has the options in sections, each under a muted title that the pointer and the keys pass
/// over. `on_input` is for [`DropdownState::apply`] with [`OptionSections::labels`].
pub fn dropdown_in_sections<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    name: &str,
    options: &OptionSections,
    state: &DropdownState,
    width: f32,
    on_input: impl Fn(DropdownInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let dropdown = Dropdown {
        cx,
        key,
        name,
        options: &options.labels,
        sections: &options.sections,
        state,
        width,
    };
    dropdown.build(on_input)
}

type OnInput<Msg> = Arc<dyn Fn(DropdownInput) -> Msg + Send + Sync>;

struct Dropdown<'a, Label> {
    cx: &'a ViewCx,
    key: &'a str,
    name: &'a str,
    options: &'a [Label],
    sections: &'a [Section],
    state: &'a DropdownState,
    width: f32,
}

impl<Label: AsRef<str>> Dropdown<'_, Label> {
    fn build<Msg: 'static>(&self, on_input: impl Fn(DropdownInput) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let on_input: OnInput<Msg> = Arc::new(on_input);
        let listed = self.state.open && !self.state.disabled && !self.options.is_empty();
        let root = Element::container(self.key)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Px(self.width),
                    height: Dimension::Auto,
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(self.trigger(listed, &on_input));
        if listed {
            root.child(self.list(&on_input))
                .on_press_outside(on_input(DropdownInput::Close))
        } else {
            root
        }
    }

    fn trigger<Msg: 'static>(&self, listed: bool, on_input: &OnInput<Msg>) -> Element<Msg> {
        let (cx, key, state) = (self.cx, self.key, self.state);
        let shown = state
            .selected
            .and_then(|index| self.options.get(index))
            .map_or_default(|option| option.as_ref().to_owned());
        let on_key = Arc::clone(on_input);
        let keys = DropdownKeys::new(state, self.options.len(), cx.clock().clone());
        let style = if state.disabled {
            let mut style = boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM);
            style.foreground = Some(token(color::ON_SURFACE_MUTED));
            style
        } else {
            boxed(color::SURFACE, Some(color::BORDER), radius::SM)
        };
        let trigger = Element::new(NodeKey::joined(key, "-trigger"), Role::ComboBox)
            .named(self.name.to_owned())
            .state(State {
                expanded: Some(listed),
                value: Some(Value::Text(shown.clone())),
                disabled: state.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                direction: cx.row_direction(),
                size: Size {
                    width: Dimension::Px(self.width),
                    height: Dimension::Px(cx.controls().height),
                },
                padding: Edges::symmetric(0.0, cx.space(Space::Md)),
                align_items: Align::Center,
                justify: Justify::SpaceBetween,
                ..LayoutStyle::default()
            })
            .style(style)
            .on_press(on_input(DropdownInput::Toggle))
            .on_key(move |key, modifiers| keys.input(key, modifiers).map(|input| on_key(input)))
            .with_children([
                Element::text(NodeKey::joined(key, "-value"), shown).ellipsis(),
                glyph(&format!("{key}-arrow"), Glyph::ChevronDown, ARROW_GLYPH),
            ]);
        if state.open && !state.disabled {
            trigger.on_blur(on_input(DropdownInput::Take))
        } else {
            trigger
        }
    }

    fn list<Msg: 'static>(&self, on_input: &OnInput<Msg>) -> Element<Msg> {
        let cx = self.cx;
        let key = NodeKey::joined(self.key, "-list");
        // A list cut to the room the window leaves scrolls; presses and the pointer land on rows moved by it.
        let scrolled = cx.scroll(key.as_str()).y as f32;
        let at = self.state.at(self.options.len());
        let rows = option_rows(self.sections, 0..self.options.len());
        let touched = touched_row(cx, key.as_str(), scrolled);
        let shown_at = reveal(cx, key.as_str(), at, &rows);
        let elements: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(place, row)| match *row {
                OptionRow::Title(section) => title_row(self.key, self.sections, section, self.row_layout()),
                OptionRow::Option(index) => {
                    let touch = touched.filter(|&(touched, _)| touched == place);
                    self.option(index, at == Some(index), touch.map(|(_, shown)| shown))
                }
            })
            .collect();
        let (on_list, row_height) = (Arc::clone(on_input), row_height(cx));
        let pressed = Handler::Map(Arc::new(move |data: &EventData| {
            let EventData::PointerDown(press) = data else {
                return None;
            };
            let row = ((press.y + scrolled - LIST_PADDING) / row_height).floor().max(0.0) as usize;
            match rows.get(row).or(rows.last())? {
                OptionRow::Option(index) => Some(on_list(DropdownInput::Pick(*index))),
                OptionRow::Title(_) => None,
            }
        }));
        let mut style = boxed(color::SURFACE, Some(color::BORDER), radius::SM);
        style.effects.elevation = Some(token(elevation::HIGH));
        style.effects.motion = Some(token(motion::QUICK));
        Element::new(key, Role::List)
            .named(self.name.to_owned())
            .layer(Layer::Popup)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(self.list_width()),
                    height: Dimension::Auto,
                },
                max_size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Auto,
                },
                direction: FlexDirection::Column,
                padding: Edges::all(LIST_PADDING),
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .scroll_to(at.map_or(0, |at| at as u64 + 1), shown_at)
            // Under the trigger, or over it where the window leaves more room there; a long list is cut to the room.
            .anchored(under(cx, 4.0).fit())
            .style(style)
            // The trigger keeps the focus, and with it the keys of the open list. One press target for all options.
            .keeps_focus()
            .on_event(pressed, EventKind::PointerDown)
            .with_children(elements)
    }

    fn option<Msg: 'static>(&self, index: usize, at: bool, touch: Option<Shown>) -> Element<Msg> {
        let chosen = self.state.selected == Some(index);
        let label = self
            .options
            .get(index)
            .map_or_default(|option| option.as_ref().to_owned());
        let mut style = if at {
            boxed(color::SURFACE_VARIANT, None, radius::SM)
        } else {
            veiled(self.cx)
        };
        if let Some(touch) = touch {
            style = style.shown_as(touch);
        }
        Element::new(format!("{}-option-{index}", self.key), Role::ListItem)
            .named(label.clone())
            .state(State {
                selected: chosen,
                current: !chosen && at,
                ..State::default()
            })
            .layout(self.row_layout())
            .style(style)
            .child(Element::text(format!("{}-option-{index}-label", self.key), label).ellipsis())
    }

    fn row_layout(&self) -> LayoutStyle {
        LayoutStyle {
            direction: self.cx.row_direction(),
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(row_height(self.cx)),
            },
            padding: Edges::symmetric(0.0, self.cx.space(Space::Md)),
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        }
    }

    /// As wide as the trigger, or wider for an option or a title that needs it.
    fn list_width(&self) -> f32 {
        let options = self
            .options
            .iter()
            .filter_map(|option| self.cx.text_width(option.as_ref(), typography::BODY));
        let titles = self
            .sections
            .iter()
            .filter_map(|section| self.cx.text_width(&section.title, typography::CAPTION));
        let around = 2.0 * (LIST_PADDING + self.cx.space(Space::Md)) + SCROLL_BAR_ROOM;
        // Rounded up, or a fraction of a pixel would cut the longest one.
        let wanted = (options.chain(titles).fold(0.0, f32::max) + around).ceil();
        let window = Some(self.cx.window_size().0).filter(|width| *width > 0.0);
        let most = self.cx.beside_text(MOST_WIDTH);
        wanted
            .min(window.map_or(most, |window| window.min(most)))
            .max(self.width)
    }
}

/// Of an option and of the title of a section alike.
fn row_height(cx: &ViewCx) -> f32 {
    cx.line_box(OPTION_HEIGHT)
}

/// The scroll at which the option `at` shows. Of a list that was not laid out yet nobody knows the height: there the
/// option comes second, so that the row before it shows that the list goes on above.
fn reveal(cx: &ViewCx, list: &str, at: Option<usize>, rows: &[OptionRow]) -> f64 {
    let height = f64::from(row_height(cx));
    let padding = 2.0 * f64::from(LIST_PADDING);
    let laid = cx.viewport(list).map(|size| f64::from(size.height));
    let room = laid.map_or(1.0, |laid| (laid - padding) / height);
    let (first, count) = at
        .and_then(|at| rows_to_reveal(rows, at, room as f32))
        .unwrap_or((0, 1));
    let start = first as f64 * height;
    match laid {
        Some(laid) => ensure_visible(
            cx.scroll(list).y,
            start,
            count as f64 * height + padding,
            rows.len() as f64 * height + padding,
            laid,
        ),
        None => (start - height).max(0.0),
    }
}

/// The row under the pointer and whether a press is down on the list: the rows do not hear the pointer, the list does.
fn touched_row(cx: &ViewCx, list: &str, scrolled: f32) -> Option<(usize, Shown)> {
    let height = row_height(cx);
    let row = cx.pointed_part(list, move |_, y| {
        let row = (y + scrolled - LIST_PADDING) / height;
        (row >= 0.0).then_some(row as usize)
    })?;
    let shown = if cx.is_pressed(list) {
        Shown::Pressed
    } else {
        Shown::Hovered
    };
    Some((row, shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disabled_dropdown_is_flagged_and_never_shows_its_list() {
        let cx = ViewCx::default();
        let state = DropdownState {
            open: true,
            selected: Some(0),
            disabled: true,
            ..DropdownState::default()
        };
        let options = ["A", "B"].map(String::from);
        let built = dropdown(&cx, "d", "D", &options, &state, 100.0, |_| 0u8).build();
        let trigger = built.node.find(&NodeKey::new("d-trigger"));
        assert!(trigger.is_some_and(|node| node.state.disabled && node.state.expanded == Some(false)));
        assert!(built.node.find(&NodeKey::new("d-list")).is_none());
    }
}
