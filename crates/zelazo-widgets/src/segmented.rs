//! One choice among a few short options in one box, as the view switch of a toolbar: a radio group that takes the room
//! of a button.

use std::sync::Arc;

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{
    Align, CheckState, Edges, EventKind, Justify, LayoutStyle, NodeKey, Role, State, Style,
    tokens::{color, motion, radius},
};

use crate::style::{boxed, token, veiled};

/// Between the frame and the segments, and between two segments.
const INSET: f32 = 2.0;

pub struct Segmented<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    name: String,
    options: Vec<String>,
    selected: usize,
    disabled: bool,
    unavailable: Vec<usize>,
    equal: bool,
}

/// The `options` side by side under a name, the one at `selected` filled. To a screen reader and the keys it is a
/// `radio_group`: the arrows on a focused option choose its neighbour. For more options than fit in a row, or long
/// ones, take a `radio_group` or a `dropdown`; for views with content of their own, `tabs`.
pub fn segmented<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    name: impl Into<String>,
    options: impl IntoIterator<Item = impl Into<String>>,
    selected: usize,
) -> Segmented<'a> {
    Segmented {
        cx,
        key,
        name: name.into(),
        options: options.into_iter().map(Into::into).collect(),
        selected,
        disabled: false,
        unavailable: Vec::new(),
        equal: false,
    }
}

impl Segmented<'_> {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Options that cannot be chosen now while the others can; the keys go past them. Say near the control why.
    #[must_use]
    pub fn unavailable(mut self, options: impl IntoIterator<Item = usize>) -> Self {
        self.unavailable = options.into_iter().collect();
        self
    }

    /// Every option as wide as the others, sharing the width the control is given; without it each takes its label's.
    #[must_use]
    pub fn equal(mut self) -> Self {
        self.equal = true;
        self
    }

    /// The key of option `index`: `<key>-<index>`.
    pub fn option_key(key: &str, index: usize) -> NodeKey {
        NodeKey::formatted(format_args!("{key}-{index}"))
    }

    /// Finishes the control; choosing option `i` sends `map(i)`.
    pub fn on_select<Msg: 'static>(self, map: impl Fn(usize) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let map = Arc::new(map);
        let segments = self.options.iter().enumerate().map(|(index, label)| {
            let map = Arc::clone(&map);
            self.segment(index, label)
                .on_event(Handler::Map(Arc::new(move |_| Some(map(index)))), EventKind::Press)
        });
        Element::new(self.key, Role::RadioGroup)
            .named(self.name.clone())
            .state(State {
                disabled: self.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                gap: INSET,
                padding: Edges::all(INSET),
                align_items: Align::Stretch,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::MD).steady())
            .with_children(segments)
    }

    fn segment<Msg>(&self, index: usize, label: &str) -> Element<Msg> {
        let chosen = index == self.selected;
        let disabled = self.disabled || self.unavailable.contains(&index);
        let mut style = match (chosen, disabled) {
            (true, false) => boxed(color::ACCENT, None, radius::SM),
            (true, true) => boxed(color::BORDER, None, radius::SM),
            (false, false) => veiled(self.cx),
            (false, true) => Style::default(),
        };
        style.foreground = Some(token(match (chosen, disabled) {
            (true, false) => color::ON_ACCENT,
            (false, false) => color::ON_SURFACE,
            (_, true) => color::ON_SURFACE_MUTED,
        }));
        style.effects.motion = Some(token(motion::QUICK));
        let key = Self::option_key(self.key, index);
        let text = Element::text(NodeKey::joined(key.as_str(), "-label"), label);
        let mut layout = LayoutStyle {
            padding: Edges::symmetric(0.0, self.cx.space(Space::Md)),
            justify: Justify::Center,
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        };
        layout.min_size.height = zelazo_ir::Dimension::Px(self.cx.controls().height - 2.0 * INSET);
        if self.equal {
            layout.grow = 1.0;
            layout.basis = zelazo_ir::Dimension::Px(0.0);
            layout.min_size.width = zelazo_ir::Dimension::Auto;
        }
        Element::new(key, Role::RadioButton)
            .named(label)
            .state(State {
                disabled,
                checked: Some(if chosen { CheckState::On } else { CheckState::Off }),
                ..State::default()
            })
            .layout(layout)
            .style(style)
            .child(text)
    }
}
