use std::{collections::VecDeque, sync::Arc, time::Duration};

use zelazo_app::{Element, Space, Task, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, Justify, Layer, LayoutStyle, NodeKey, Position, Role, Size,
    tokens::{color, elevation, motion, radius},
};

use crate::{
    button::button,
    direction::sides,
    icons::{Glyph, glyph},
    style::{boxed, token},
};

pub const SNACKBAR_MAX_WIDTH: f32 = 560.0;
const CLOSE_GLYPH: f32 = 14.0;
const SNACKBAR_MIN_HEIGHT: f32 = 48.0;
/// How far a snack slides in from below as it appears.
const ENTER_RISE: f32 = 24.0;
/// The share of its width a snack must be dragged sideways to go when let go.
const SWIPE_AWAY: f32 = 0.35;

/// How long a snack stays when nobody touches it (Material: 4 and 10 s).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SnackbarTime {
    #[default]
    Short,
    Long,
    /// Until its action or close button is pressed, it is swiped away or the application dismisses it.
    UntilDismissed,
}

impl SnackbarTime {
    pub const fn duration(self) -> Option<Duration> {
        match self {
            Self::Short => Some(Duration::from_secs(4)),
            Self::Long => Some(Duration::from_secs(10)),
            Self::UntilDismissed => None,
        }
    }
}

/// One short message at the bottom of the window, with at most one action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snack {
    pub text: String,
    pub action: Option<String>,
    pub time: SnackbarTime,
    pub closable: bool,
}

impl Snack {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            action: None,
            time: SnackbarTime::Short,
            closable: false,
        }
    }

    #[must_use]
    pub fn action(mut self, label: impl Into<String>) -> Self {
        self.action = Some(label.into());
        self
    }

    #[must_use]
    pub fn time(mut self, time: SnackbarTime) -> Self {
        self.time = time;
        self
    }

    /// A close button after the text.
    #[must_use]
    pub fn closable(mut self) -> Self {
        self.closable = true;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SnackId(u64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SnackbarInput {
    Expired(SnackId),
    Action(SnackId),
    Close(SnackId),
    Hovered(bool),
    Dragged(f32),
    Released { width: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnackEnd {
    TimedOut,
    Action,
    Closed,
    Swiped,
    Dismissed,
}

/// A snack that went, and why: `SnackEnd::Action` is the one the application acts on (undo the delete).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnackbarOutcome {
    pub id: SnackId,
    pub end: SnackEnd,
}

/// The snack shown and those waiting after it, one at a time. Its timer is a named `Task::timer`, paused while the
/// pointer is over the snack. Every method returns the task the application passes on from its `update`.
#[derive(Clone, Debug)]
pub struct Snackbars {
    key: String,
    shown: Option<(SnackId, Snack)>,
    waiting: VecDeque<(SnackId, Snack)>,
    next: u64,
    hovered: bool,
    dragged: f32,
}

impl Snackbars {
    /// `key` is the key of the snackbar's node and the name of its timer.
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            shown: None,
            waiting: VecDeque::new(),
            next: 0,
            hovered: false,
            dragged: 0.0,
        }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn shown(&self) -> Option<(SnackId, &Snack)> {
        self.shown.as_ref().map(|(id, snack)| (*id, snack))
    }

    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Shows `snack` now, or after the ones before it are gone.
    pub fn show(&mut self, snack: Snack) -> (SnackId, Task<SnackbarInput>) {
        let id = SnackId(self.next);
        self.next += 1;
        if self.shown.is_some() {
            self.waiting.push_back((id, snack));
            return (id, Task::none());
        }
        (id, self.present(id, snack))
    }

    /// Takes the shown snack away (`SnackEnd::Dismissed`) and shows the next.
    pub fn dismiss(&mut self) -> (Option<SnackbarOutcome>, Task<SnackbarInput>) {
        self.finish(SnackEnd::Dismissed)
    }

    /// Takes away the shown snack and all waiting ones, telling nothing.
    pub fn clear(&mut self) -> Task<SnackbarInput> {
        self.waiting.clear();
        self.shown = None;
        self.hovered = false;
        Task::cancel_timer(self.timer())
    }

    pub fn apply(&mut self, input: SnackbarInput) -> (Option<SnackbarOutcome>, Task<SnackbarInput>) {
        let current = self.shown.as_ref().map(|(id, _)| *id);
        match input {
            SnackbarInput::Expired(id) if current == Some(id) => self.finish(SnackEnd::TimedOut),
            SnackbarInput::Action(id) if current == Some(id) => self.finish(SnackEnd::Action),
            SnackbarInput::Close(id) if current == Some(id) => self.finish(SnackEnd::Closed),
            SnackbarInput::Hovered(over) => {
                self.hovered = over;
                let timed = self
                    .shown
                    .as_ref()
                    .is_some_and(|(_, snack)| snack.time.duration().is_some());
                let task = match (timed, over) {
                    (false, _) => Task::none(),
                    (true, true) => Task::pause_timer(self.timer()),
                    (true, false) => Task::resume_timer(self.timer()),
                };
                (None, task)
            }
            SnackbarInput::Dragged(dx) if current.is_some() => {
                self.dragged += dx;
                (None, Task::none())
            }
            SnackbarInput::Released { width } if current.is_some() => {
                if self.dragged.abs() >= width * SWIPE_AWAY {
                    self.finish(SnackEnd::Swiped)
                } else {
                    self.dragged = 0.0;
                    (None, Task::none())
                }
            }
            _ => (None, Task::none()),
        }
    }

    fn timer(&self) -> String {
        format!("{}-timer", self.key)
    }

    fn present(&mut self, id: SnackId, snack: Snack) -> Task<SnackbarInput> {
        self.dragged = 0.0;
        let task = match snack.time.duration() {
            Some(delay) => {
                let start = Task::timer(self.timer(), delay, SnackbarInput::Expired(id));
                if self.hovered {
                    Task::batch([start, Task::pause_timer(self.timer())])
                } else {
                    start
                }
            }
            None => Task::cancel_timer(self.timer()),
        };
        self.shown = Some((id, snack));
        task
    }

    fn finish(&mut self, end: SnackEnd) -> (Option<SnackbarOutcome>, Task<SnackbarInput>) {
        let Some((id, _)) = self.shown.take() else {
            return (None, Task::none());
        };
        let task = if let Some((next, snack)) = self.waiting.pop_front() {
            self.present(next, snack)
        } else {
            // The node goes with the snack, and with it the hover the window will not report leaving.
            self.hovered = false;
            Task::cancel_timer(self.timer())
        };
        (Some(SnackbarOutcome { id, end }), task)
    }
}

/// The shown snack at the bottom middle of the window, above everything else, or nothing; it may be a child of any
/// node, as it is placed against the window (`Position::Fixed`). The snack is keyed `{key}-snack` (role `Status`, announced by screen readers), its text
/// `{key}-text`, its action `{key}-action` and close button `{key}-close`; a sideways drag past a third of its width
/// swipes it away.
pub fn snackbar<Msg: 'static>(
    cx: &ViewCx,
    snackbars: &Snackbars,
    on_input: impl Fn(SnackbarInput) -> Msg + Send + Sync + 'static,
) -> Option<Element<Msg>> {
    let (id, snack) = snackbars.shown()?;
    let key = snackbars.key();
    let on_input: Arc<dyn Fn(SnackbarInput) -> Msg + Send + Sync> = Arc::new(on_input);
    let mut style = boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::MD)
        .enter_from(0.0, ENTER_RISE)
        .translate(snackbars.dragged, 0.0);
    style.effects.elevation = Some(token(elevation::HIGH));
    style.effects.motion = Some(token(motion::QUICK));
    let text = Element::text(NodeKey::joined(key, "-text"), snack.text.clone()).layout(LayoutStyle {
        grow: 1.0,
        shrink: 1.0,
        ..LayoutStyle::default()
    });
    let action = snack.action.as_ref().map(|label| {
        button(cx, NodeKey::formatted(format_args!("{key}-action")), label.clone())
            .ghost()
            .on_press(on_input(SnackbarInput::Action(id)))
    });
    let close = snack.closable.then(|| {
        button(cx, NodeKey::formatted(format_args!("{key}-close")), "Close")
            .ghost()
            .icon_only(glyph(&format!("{key}-close-mark"), Glyph::Close, CLOSE_GLYPH))
            .on_press(on_input(SnackbarInput::Close(id)))
    });
    let (hover, drag) = (Arc::clone(&on_input), Arc::clone(&on_input));
    let card_key = NodeKey::joined(key, "-snack");
    let widest = cx.beside_text(SNACKBAR_MAX_WIDTH);
    let width = cx.size(card_key.as_str()).map_or(widest, |size| size.width);
    // The button at the end has a padding of its own.
    let (left, right) = sides(cx, cx.space(Space::Md), cx.space(Space::Sm));
    let card = Element::new(card_key, Role::Status)
        .named(snack.text.clone())
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            align_items: Align::Center,
            gap: cx.space(Space::Sm),
            padding: Edges {
                top: cx.space(Space::Xs),
                right,
                bottom: cx.space(Space::Xs),
                left,
            },
            min_size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(SNACKBAR_MIN_HEIGHT),
            },
            max_size: Size {
                width: Dimension::Px(widest),
                height: Dimension::Auto,
            },
            ..LayoutStyle::default()
        })
        .style(style)
        .on_hover(move |over| hover(SnackbarInput::Hovered(over)))
        .on_drag(move |moved| drag(SnackbarInput::Dragged(moved.dx)))
        // Not the drop: the release is told also when the system takes the finger away.
        .on_pointer_up(on_input(SnackbarInput::Released { width }))
        .child(text)
        .with_children(action)
        .with_children(close);
    let margin = cx.space(Space::Lg);
    Some(
        Element::container(key)
            .layer(Layer::Tooltip)
            .layout(LayoutStyle {
                position: Position::Fixed,
                inset: Edges {
                    top: None,
                    right: Some(0.0),
                    bottom: Some(margin),
                    left: Some(0.0),
                },
                padding: Edges::symmetric(0.0, margin),
                justify: Justify::Center,
                ..LayoutStyle::default()
            })
            .child(card),
    )
}

#[cfg(test)]
#[path = "snackbar_tests.rs"]
mod tests;
