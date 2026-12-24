//! Radio buttons: one choice among a few options shown at once. Each option is a focus target of its own; the arrow
//! keys on a focused option choose its neighbour, as on a tab.

use std::sync::Arc;

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{
    Align, CheckState, EventKind, FlexDirection, Justify, LayoutStyle, NodeKey, Role, State,
    tokens::{color, radius},
};

use crate::{
    style::{STOCK_MARK, boxed, mark_ring, px},
    toggle::{label_of, row_layout},
};

pub const RADIO_DOT: f32 = 8.0;

pub struct Radio<'a> {
    cx: &'a ViewCx,
    key: NodeKey,
    label: String,
    selected: bool,
    disabled: bool,
}

pub fn radio(cx: &ViewCx, key: impl Into<NodeKey>, label: impl Into<String>, selected: bool) -> Radio<'_> {
    Radio {
        cx,
        key: key.into(),
        label: label.into(),
        selected,
        disabled: false,
    }
}

impl Radio<'_> {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn build<Msg>(self) -> Element<Msg> {
        let (fill, ring, dot) = match (self.selected, self.disabled) {
            (true, false) => (color::SURFACE, color::ACCENT, color::ACCENT),
            (false, false) => (color::SURFACE, color::BORDER, color::ACCENT),
            (_, true) => (color::SURFACE_VARIANT, color::BORDER, color::ON_SURFACE_MUTED),
        };
        let mark = self.cx.controls().mark;
        let mut circle = Element::container(NodeKey::joined(self.key.as_str(), "-circle"))
            .layout(LayoutStyle {
                size: px(mark, mark),
                shrink: 0.0,
                justify: Justify::Center,
                align_items: Align::Center,
                ..LayoutStyle::default()
            })
            .style(boxed(fill, Some(ring), radius::FULL).part());
        if self.selected {
            circle = circle.child(
                Element::container(NodeKey::joined(self.key.as_str(), "-dot"))
                    .layout(LayoutStyle {
                        size: px(RADIO_DOT * mark / STOCK_MARK, RADIO_DOT * mark / STOCK_MARK),
                        shrink: 0.0,
                        ..LayoutStyle::default()
                    })
                    .style(boxed(dot, None, radius::FULL)),
            );
        }
        let label = label_of(self.key.as_str(), &self.label);
        Element::new(self.key.clone(), Role::RadioButton)
            .named(self.label)
            .state(State {
                disabled: self.disabled,
                checked: Some(if self.selected { CheckState::On } else { CheckState::Off }),
                ..State::default()
            })
            .layout(row_layout(self.cx))
            .style(mark_ring())
            .with_children([circle, label])
    }

    /// Finishes the radio button; pressing it sends `msg`, also when it is the chosen one already.
    pub fn on_select<Msg>(self, msg: Msg) -> Element<Msg> {
        self.build().on_press(msg)
    }
}

/// The options of one choice under a name (a `radio_group` node), in a column (or a row), the one at `selected` chosen.
pub struct RadioGroup<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    name: String,
    options: Vec<String>,
    selected: Option<usize>,
    disabled: bool,
    horizontal: bool,
}

pub fn radio_group<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    name: impl Into<String>,
    options: impl IntoIterator<Item = impl Into<String>>,
    selected: Option<usize>,
) -> RadioGroup<'a> {
    RadioGroup {
        cx,
        key,
        name: name.into(),
        options: options.into_iter().map(Into::into).collect(),
        selected,
        disabled: false,
        horizontal: false,
    }
}

impl RadioGroup<'_> {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The options side by side instead of one under another; those that do not fit start a new line.
    #[must_use]
    pub fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self
    }

    /// The key of option `index`: `<key>-<index>`.
    pub fn option_key(key: &str, index: usize) -> NodeKey {
        NodeKey::formatted(format_args!("{key}-{index}"))
    }

    /// Finishes the group; choosing option `i` sends `map(i)`.
    pub fn on_select<Msg: 'static>(self, map: impl Fn(usize) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let pick: Arc<dyn Fn(usize) -> Msg + Send + Sync> = Arc::new(map);
        let (direction, gap) = if self.horizontal {
            (self.cx.row_direction(), Space::Lg)
        } else {
            (FlexDirection::Column, Space::Sm)
        };
        let options = self.options.iter().enumerate().map(|(index, label)| {
            let pick = Arc::clone(&pick);
            radio(
                self.cx,
                Self::option_key(self.key, index),
                label.as_str(),
                self.selected == Some(index),
            )
            .disabled(self.disabled)
            .build()
            .on_event(Handler::Map(Arc::new(move |_| Some(pick(index)))), EventKind::Press)
        });
        Element::new(self.key, Role::RadioGroup)
            .named(self.name)
            .state(State {
                disabled: self.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                direction,
                wrap: self.horizontal,
                gap: self.cx.space(gap),
                align_items: Align::Start,
                ..LayoutStyle::default()
            })
            .with_children(options)
    }
}

#[cfg(test)]
#[path = "radio_tests.rs"]
mod tests;
