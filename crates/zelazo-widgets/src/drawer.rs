use std::sync::Arc;

use zelazo_app::{Element, Key};
use zelazo_ir::{
    Dimension, Edges, FlexDirection, Layer, LayoutStyle, NodeKey, PanAxis, Position, Role, Size, Style,
    tokens::{color, elevation, motion},
};

use crate::style::token;

/// The share of its width a drag must take the panel to open or close it when let go.
const SWIPE: f32 = 0.35;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawerSide {
    #[default]
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrawerInput {
    Open,
    Close,
    Toggle,
    /// A step of a drag on the panel or on the window's edge, in window units (positive is rightwards).
    Dragged(f32),
    Released,
}

/// A panel that slides over the window from its side (Qt `Drawer`, Material navigation drawer): open, closed, or
/// followed by a finger. `offset` is how far a drag took the panel from where it rests, towards the other state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawerState {
    pub side: DrawerSide,
    pub width: f32,
    open: bool,
    dragging: bool,
    offset: f32,
}

impl DrawerState {
    pub fn new(side: DrawerSide, width: f32) -> Self {
        Self {
            side,
            width,
            open: false,
            dragging: false,
            offset: 0.0,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// How much of the panel is in the window, 0 to 1.
    pub fn shown(&self) -> f32 {
        let width = self.width.max(1.0);
        match (self.open, self.dragging) {
            (true, _) => 1.0 - self.offset / width,
            (false, true) => self.offset / width,
            (false, false) => 0.0,
        }
    }

    /// Returns whether the drawer is open, when this input opened or closed it.
    pub fn apply(&mut self, input: DrawerInput) -> Option<bool> {
        let was = self.open;
        match input {
            DrawerInput::Open => self.settle(true),
            DrawerInput::Close => self.settle(false),
            DrawerInput::Toggle => self.settle(!self.open),
            DrawerInput::Dragged(dx) => {
                let inwards = match self.side {
                    DrawerSide::Left => dx,
                    DrawerSide::Right => -dx,
                };
                self.dragging = true;
                // Towards the other state is positive in both: closing an open one moves it outwards.
                let step = if self.open { -inwards } else { inwards };
                self.offset = (self.offset + step).clamp(0.0, self.width.max(0.0));
            }
            DrawerInput::Released => {
                let turned = self.dragging && self.offset >= self.width * SWIPE;
                self.settle(self.open != turned);
            }
        }
        (self.open != was).then_some(self.open)
    }

    fn settle(&mut self, open: bool) {
        self.open = open;
        self.dragging = false;
        self.offset = 0.0;
    }
}

/// The drawer `key` with `content` in its panel: over everything else while it shows, with a scrim that a press
/// closes, as do Escape and a drag of the panel back to its side. Keys: the host `{key}` (a modal layer, so focus
/// stays inside), the scrim `{key}-scrim`, the panel `{key}-panel` (role `Dialog`, named `name`), and with `edge`
/// set, while closed, the strip `{key}-edge` along the window's side that a drag pulls the panel out of.
pub struct Drawer<Msg> {
    key: String,
    name: String,
    state: DrawerState,
    edge: Option<f32>,
    on_input: Arc<dyn Fn(DrawerInput) -> Msg + Send + Sync>,
}

pub fn drawer<Msg>(
    key: impl Into<String>,
    name: impl Into<String>,
    state: DrawerState,
    on_input: impl Fn(DrawerInput) -> Msg + Send + Sync + 'static,
) -> Drawer<Msg> {
    Drawer {
        key: key.into(),
        name: name.into(),
        state,
        edge: None,
        on_input: Arc::new(on_input),
    }
}

impl<Msg: 'static> Drawer<Msg> {
    /// A strip this wide along the window's side that a drag pulls the closed panel out of (Qt `dragMargin`). It
    /// lies over the content, so a press there reaches nothing below.
    #[must_use]
    pub fn edge(mut self, width: f32) -> Self {
        self.edge = Some(width);
        self
    }

    pub fn build(self, content: Element<Msg>) -> Option<Element<Msg>> {
        let state = self.state;
        let shown = state.shown();
        // While a drag from the edge pulls the panel out, the strip it started on stays to hear the release.
        let strip = self.edge.filter(|_| !state.open).map(|width| self.edge_strip(width));
        if shown <= 0.0 {
            return strip;
        }
        let (drag, release, close, escape) = (
            Arc::clone(&self.on_input),
            Arc::clone(&self.on_input),
            Arc::clone(&self.on_input),
            Arc::clone(&self.on_input),
        );
        let hidden = state.width * (1.0 - shown);
        let outwards = match state.side {
            DrawerSide::Left => -1.0,
            DrawerSide::Right => 1.0,
        };
        let mut panel_style = Style {
            fill: Some(token(color::SURFACE)),
            ..Style::default()
        }
        .translate(outwards * hidden, 0.0);
        if !state.dragging {
            panel_style = panel_style.enter_from(outwards * state.width, 0.0);
        }
        panel_style.effects.elevation = Some(token(elevation::HIGH));
        panel_style.effects.motion = Some(token(motion::QUICK));
        // The release, not the drop, here and on the edge strip: it is told also when the system takes the finger away,
        // which would leave the panel half out.
        let panel = Element::new(NodeKey::joined(&self.key, "-panel"), Role::Dialog)
            .named(self.name)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                position: Position::Absolute,
                inset: side_inset(state.side),
                size: Size {
                    width: Dimension::Px(state.width),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            })
            .style(panel_style)
            .keeps_focus()
            .drags_along(PanAxis::Horizontal)
            .on_drag(move |moved| drag(DrawerInput::Dragged(moved.dx)))
            .on_pointer_up(release(DrawerInput::Released))
            .child(content);
        let mut scrim_style = Style {
            fill: Some(token(color::SHADOW)),
            ..Style::default()
        };
        scrim_style.effects.opacity = Some((shown * 100.0).round().clamp(0.0, 100.0) as u8);
        scrim_style.effects.motion = Some(token(motion::QUICK));
        let scrim = Element::container(NodeKey::joined(&self.key, "-scrim"))
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: Some(0.0),
                    right: Some(0.0),
                    bottom: Some(0.0),
                    left: Some(0.0),
                },
                ..LayoutStyle::default()
            })
            .style(scrim_style)
            .keeps_focus()
            .on_press(close(DrawerInput::Close));
        Some(
            Element::container(self.key)
                .layer(Layer::Modal)
                // Never a Tab stop of its own, for all the key handler it has.
                .keeps_focus()
                .over_window()
                .on_key(move |key, _| (key == Key::Escape).then(|| escape(DrawerInput::Close)))
                .child(scrim)
                .child(panel)
                .with_children(strip),
        )
    }

    fn edge_strip(&self, width: f32) -> Element<Msg> {
        let (drag, release) = (Arc::clone(&self.on_input), Arc::clone(&self.on_input));
        let inset = side_inset(self.state.side);
        Element::container(NodeKey::joined(&self.key, "-edge"))
            .layer(Layer::Tooltip)
            .layout(LayoutStyle {
                position: Position::Fixed,
                inset,
                size: Size {
                    width: Dimension::Px(width),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            })
            .drags_along(PanAxis::Horizontal)
            .on_drag(move |moved| drag(DrawerInput::Dragged(moved.dx)))
            .on_pointer_up(release(DrawerInput::Released))
    }
}

fn side_inset(side: DrawerSide) -> Edges<Option<f32>> {
    let (left, right) = match side {
        DrawerSide::Left => (Some(0.0), None),
        DrawerSide::Right => (None, Some(0.0)),
    };
    Edges {
        top: Some(0.0),
        right,
        bottom: Some(0.0),
        left,
    }
}

#[cfg(test)]
#[path = "drawer_tests.rs"]
mod tests;
