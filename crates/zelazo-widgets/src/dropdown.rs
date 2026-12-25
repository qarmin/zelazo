use std::sync::Arc;

use zelazo_app::{Element, Space, ViewCx};
use zelazo_behavior::ensure_visible;
use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, Justify, Layer, LayoutStyle, NodeKey, Overflow, Role, Shown, Size, State,
    Value,
    tokens::{color, elevation, motion, radius, typography},
};

use crate::{
    direction::under,
    dropdown_state::{DropdownInput, DropdownKeys, DropdownState},
    icons::{Glyph, glyph},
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
    let on_input: Arc<dyn Fn(DropdownInput) -> Msg + Send + Sync> = Arc::new(on_input);
    let shown = state
        .selected
        .and_then(|index| options.get(index))
        .map_or_default(|option| option.as_ref().to_owned());
    let count = options.len();
    let open = state.open && !state.disabled;
    let listed = open && count > 0;
    let at = state.at(count);
    let on_key = Arc::clone(&on_input);
    let keys = DropdownKeys::new(state, count, cx.clock().clone());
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
            expanded: Some(listed),
            value: Some(Value::Text(shown.clone())),
            disabled: state.disabled,
            ..State::default()
        })
        .layout(LayoutStyle {
            direction: cx.row_direction(),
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
        .on_key(move |key, modifiers| keys.input(key, modifiers).map(|input| on_key(input)))
        .with_children([
            Element::text(NodeKey::joined(key, "-value"), shown).ellipsis(),
            glyph(&format!("{key}-arrow"), Glyph::ChevronDown, ARROW_GLYPH),
        ]);
    let trigger = if open {
        trigger.on_blur(on_input(DropdownInput::Take))
    } else {
        trigger
    };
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
    if listed {
        let (on_list, on_outside) = (Arc::clone(&on_input), on_input);
        let list_key = NodeKey::joined(key, "-list");
        // A list cut to the room the window leaves scrolls; presses and the pointer land on options moved by it.
        let scrolled = cx.scroll(list_key.as_str()).y as f32;
        let touched = touched_option(cx, list_key.as_str(), count, scrolled);
        let shown_at = reveal(cx, list_key.as_str(), at, count);
        let row_height = cx.line_box(OPTION_HEIGHT);
        let rows = options.iter().enumerate().map(|(index, option)| {
            let chosen = state.selected == Some(index);
            let fill = if at == Some(index) {
                boxed(color::SURFACE_VARIANT, None, radius::SM)
            } else {
                veiled(cx)
            };
            let fill = match touched.filter(|&(row, _)| row == index) {
                Some((_, shown)) => fill.shown_as(shown),
                None => fill,
            };
            Element::new(format!("{key}-option-{index}"), Role::ListItem)
                .named(option.as_ref().to_owned())
                .state(State {
                    selected: chosen,
                    current: !chosen && at == Some(index),
                    ..State::default()
                })
                .layout(LayoutStyle {
                    direction: cx.row_direction(),
                    size: Size {
                        width: Dimension::Auto,
                        height: Dimension::Px(row_height),
                    },
                    padding: Edges::symmetric(0.0, cx.space(Space::Md)),
                    align_items: Align::Center,
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .style(fill)
                .child(Element::text(format!("{key}-option-{index}-label"), option.as_ref().to_owned()).ellipsis())
        });
        let mut list_style = boxed(color::SURFACE, Some(color::BORDER), radius::SM);
        list_style.effects.elevation = Some(token(elevation::HIGH));
        list_style.effects.motion = Some(token(motion::QUICK));
        let list = Element::new(list_key, Role::List)
            .named(name.to_owned())
            .layer(Layer::Popup)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(list_width(cx, options, width)),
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
            .style(list_style)
            // The trigger keeps the focus, and with it the keys of the open list. One press target for all options.
            .keeps_focus()
            .on_pointer_down(move |press| {
                let index = ((press.y + scrolled - LIST_PADDING) / row_height).floor().max(0.0) as usize;
                on_list(DropdownInput::Pick(index.min(count.saturating_sub(1))))
            })
            .with_children(rows);
        root = root.child(list).on_press_outside(on_outside(DropdownInput::Close));
    }
    root
}

/// As wide as the trigger, or wider for an option that needs it.
fn list_width(cx: &ViewCx, options: &[impl AsRef<str>], trigger: f32) -> f32 {
    let widths = options
        .iter()
        .filter_map(|option| cx.text_width(option.as_ref(), typography::BODY));
    let around = 2.0 * (LIST_PADDING + cx.space(Space::Md)) + SCROLL_BAR_ROOM;
    // Rounded up, or a fraction of a pixel would cut the longest one.
    let wanted = (widths.fold(0.0, f32::max) + around).ceil();
    wanted.min(MOST_WIDTH).max(trigger)
}

/// The scroll at which the option `at` shows. Of a list that was not laid out yet nobody knows the height: there the
/// option comes second, so that the one before it shows that the list goes on above.
fn reveal(cx: &ViewCx, list: &str, at: Option<usize>, count: usize) -> f64 {
    let row = f64::from(cx.line_box(OPTION_HEIGHT));
    let start = at.unwrap_or_default() as f64 * row;
    let padding = 2.0 * f64::from(LIST_PADDING);
    match cx.viewport(list) {
        Some(size) => ensure_visible(
            cx.scroll(list).y,
            start,
            row + padding,
            count as f64 * row + padding,
            f64::from(size.height),
        ),
        None => (start - row).max(0.0),
    }
}

/// The option under the pointer and whether a press is down on the list: the options do not hear the pointer, the
/// list does.
fn touched_option(cx: &ViewCx, list: &str, count: usize, scrolled: f32) -> Option<(usize, Shown)> {
    let (_, y) = cx.pointer_over(list)?;
    let index = (y + scrolled - LIST_PADDING) / cx.line_box(OPTION_HEIGHT);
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
