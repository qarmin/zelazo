use zelazo_app::DragMove;
use zelazo_ir::Cursor;

/// Where the first window opens, and how far each next one is from the one before.
const FIRST_AT: (f32, f32) = (24.0, 20.0);
pub(super) const CASCADE: f32 = 28.0;
/// How many windows a cascade holds before it starts again at the corner.
const CASCADE_STEPS: usize = 8;
pub const TITLE_HEIGHT: f32 = 30.0;
/// How much of a window stays inside the area when it is dragged out of it: enough to take hold of its title.
pub(super) const KEPT: f32 = 48.0;
/// The room a window leaves below its title for the part of the area it does not reach.
pub(super) const MIN_BODY: f32 = 60.0;
pub(super) const MIN_WIDTH: f32 = 120.0;
const MIN_HEIGHT: f32 = TITLE_HEIGHT + MIN_BODY;

/// A corner of the area the windows float in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl WindowCorner {
    pub(super) fn at_right(self) -> bool {
        matches!(self, Self::TopRight | Self::BottomRight)
    }

    pub(super) fn at_bottom(self) -> bool {
        matches!(self, Self::BottomLeft | Self::BottomRight)
    }
}

/// Holds a window at a corner of the area, `margin` away from its sides, also when the area changes its size: a tool
/// palette, a minimap. Such a window cannot be moved, and is resized by the edges away from the corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowAnchor {
    pub corner: WindowCorner,
    pub margin: (f32, f32),
}

/// What a window lets the user do; all of it by default, as in egui.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowOptions {
    pub title_bar: bool,
    pub closable: bool,
    pub collapsible: bool,
    pub movable: bool,
    pub resizable: bool,
    pub anchor: Option<WindowAnchor>,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title_bar: true,
            closable: true,
            collapsible: true,
            movable: true,
            resizable: true,
            anchor: None,
        }
    }
}

zelazo_ir::named_enum! {
    /// The edge or corner a window is resized by; the name ends the key of its handle (`<windows>-<window>-resize-left`).
    pub enum WindowEdge: "window edge" {
        Left => "left",
        Right => "right",
        Top => "top",
        Bottom => "bottom",
        TopLeft => "top-left",
        TopRight => "top-right",
        BottomLeft => "bottom-left",
        BottomRight => "bottom-right",
    }
}

/// Which end of an axis an edge moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Near,
    Far,
}

impl End {
    fn of(far: bool) -> Self {
        if far { Self::Far } else { Self::Near }
    }
}

impl WindowEdge {
    pub(super) fn across(self) -> Option<End> {
        match self {
            Self::Left | Self::TopLeft | Self::BottomLeft => Some(End::Near),
            Self::Right | Self::TopRight | Self::BottomRight => Some(End::Far),
            Self::Top | Self::Bottom => None,
        }
    }

    pub(super) fn along(self) -> Option<End> {
        match self {
            Self::Top | Self::TopLeft | Self::TopRight => Some(End::Near),
            Self::Bottom | Self::BottomLeft | Self::BottomRight => Some(End::Far),
            Self::Left | Self::Right => None,
        }
    }

    pub(super) fn cursor(self) -> Cursor {
        match self {
            Self::Left | Self::Right => Cursor::EwResize,
            Self::Top | Self::Bottom => Cursor::NsResize,
            Self::TopLeft | Self::BottomRight => Cursor::NwseResize,
            Self::TopRight | Self::BottomLeft => Cursor::NeswResize,
        }
    }

    /// Whether this edge can move while `anchor` holds the window: not when it touches a held side.
    pub(super) fn is_free(self, anchor: Option<WindowAnchor>) -> bool {
        anchor.is_none_or(|anchor| {
            self.across() != Some(End::of(anchor.corner.at_right()))
                && self.along() != Some(End::of(anchor.corner.at_bottom()))
        })
    }
}

/// A step of a drag, as [`DragMove`] tells it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowDrag {
    pub dx: f32,
    pub dy: f32,
    /// The first step of the drag.
    pub started: bool,
}

impl From<DragMove> for WindowDrag {
    fn from(drag: DragMove) -> Self {
        Self {
            dx: drag.dx,
            dy: drag.dy,
            started: drag.started,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

/// Where a window was when the drag began and how far the pointer went since. Each step starts from there, so a pointer
/// that went past a limit and came back has the window under it again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Dragged {
    from: Place,
    by: (f32, f32),
    /// `FloatingWindow::height` then: `from` has the height as laid out.
    height: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FloatingWindow {
    pub key: String,
    /// The top left corner; not used while an anchor holds the window.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    /// Set once the user changed the height; until then the window is as tall as its content.
    pub height: Option<f32>,
    pub collapsed: bool,
    pub options: WindowOptions,
    dragged: Dragged,
}

impl FloatingWindow {
    pub(super) fn shown_at(&self, area: (f32, f32)) -> (f32, f32) {
        clamped(self.x, self.y, self.width, area)
    }

    /// How much of the area is left for the height of the window; a taller one is shown cut to it.
    pub(super) fn room(&self, area: (f32, f32)) -> f32 {
        let above = match self.options.anchor {
            Some(anchor) => anchor.margin.1,
            None => self.shown_at(area).1,
        };
        (area.1 - above).max(MIN_HEIGHT)
    }

    fn drag(&mut self, step: WindowDrag, height: f32, area: (f32, f32)) -> Dragged {
        if step.started {
            let (x, y) = self.shown_at(area);
            let from = Place {
                x,
                y,
                width: self.width,
                height,
            };
            self.dragged = Dragged {
                from,
                by: (0.0, 0.0),
                height: self.height,
            };
        }
        self.dragged.by.0 += step.dx;
        self.dragged.by.1 += step.dy;
        self.dragged
    }

    fn move_by(&mut self, step: WindowDrag, area: (f32, f32)) {
        if self.options.anchor.is_some() {
            return;
        }
        let Dragged { from, by, .. } = self.drag(step, 0.0, area);
        (self.x, self.y) = clamped(from.x + by.0, from.y + by.1, self.width, area);
    }

    fn take_back(&mut self) {
        let Dragged { from, height, .. } = self.dragged;
        (self.x, self.y, self.width, self.height) = (from.x, from.y, from.width, height);
    }

    fn resize(&mut self, edge: WindowEdge, step: WindowDrag, height: f32, area: (f32, f32)) {
        let anchor = self.options.anchor;
        if !edge.is_free(anchor) {
            return;
        }
        let Dragged { from, by, .. } = self.drag(step, self.height.unwrap_or(height).min(self.room(area)), area);
        if let Some(end) = edge.across() {
            let held = anchor.map(|anchor| anchor.margin.0);
            (self.x, self.width) = stretched((from.x, from.width), (end, by.0), MIN_WIDTH, area.0, held);
        }
        if let Some(end) = edge.along() {
            let held = anchor.map(|anchor| anchor.margin.1);
            let (y, height) = stretched((from.y, from.height), (end, by.1), MIN_HEIGHT, area.1, held);
            (self.y, self.height) = (y, Some(height));
        }
    }
}

/// The start and the length along one axis after `end` moved by `by`: at least `least` long, and no further out of the
/// area of length `room` than it was. With `held` the other end is that far from its side of the area.
fn stretched(
    (start, length): (f32, f32),
    (end, by): (End, f32),
    least: f32,
    room: f32,
    held: Option<f32>,
) -> (f32, f32) {
    if let Some(margin) = held {
        let outwards = if end == End::Far { by } else { -by };
        return (start, (length + outwards).clamp(least, (room - margin).max(least)));
    }
    match end {
        End::Far => (start, (length + by).clamp(least, (room - start).max(length).max(least))),
        End::Near => {
            let far = start + length;
            let first = start.min(0.0);
            let moved = (start + by).clamp(first, (far - least).max(first));
            (moved, far - moved)
        }
    }
}

/// What a window's title bar, its buttons and its edges ask for; `area` is the size of the place the windows float in.
#[derive(Clone, Debug, PartialEq)]
pub enum WindowInput {
    Move {
        key: String,
        step: WindowDrag,
        area: (f32, f32),
    },
    /// A drag was given up (Escape, a finger taken away): the window is again where and as large as before it.
    TakeBack(String),
    Raise(String),
    Close(String),
    /// Shows or hides the body under the title.
    Collapse(String),
    /// A drag of an edge or a corner; `height` is the window's height now, which a window of content height does not
    /// otherwise know.
    Resize {
        key: String,
        edge: WindowEdge,
        step: WindowDrag,
        height: f32,
        area: (f32, f32),
    },
}

/// The open windows, the one on top last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FloatingWindows {
    windows: Vec<FloatingWindow>,
}

pub(super) fn cascade_at(index: usize) -> (f32, f32) {
    let step = (index % CASCADE_STEPS) as f32 * CASCADE;
    (FIRST_AT.0 + step, FIRST_AT.1 + step)
}

impl FloatingWindows {
    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn get(&self, key: &str) -> Option<&FloatingWindow> {
        self.windows.iter().find(|window| window.key == key)
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut FloatingWindow> {
        self.windows.iter_mut().find(|window| window.key == key)
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &FloatingWindow> {
        self.windows.iter()
    }

    /// The keys, from the bottom to the top.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.windows.iter().map(|window| window.key.as_str())
    }

    /// Opens `key` `width` wide on top of the others, or raises it where it is.
    pub fn open(&mut self, key: &str, width: f32) {
        if self.contains(key) {
            return self.raise(key);
        }
        let (x, y) = cascade_at(self.windows.len());
        self.windows.push(FloatingWindow {
            key: key.to_owned(),
            x,
            y,
            width,
            height: None,
            collapsed: false,
            options: WindowOptions::default(),
            dragged: Dragged::default(),
        });
    }

    pub fn set_options(&mut self, key: &str, options: WindowOptions) {
        if let Some(window) = self.get_mut(key) {
            window.options = options;
        }
    }

    pub fn close(&mut self, key: &str) {
        self.windows.retain(|window| window.key != key);
    }

    pub fn raise(&mut self, key: &str) {
        if let Some(index) = self.windows.iter().position(|window| window.key == key) {
            let window = self.windows.remove(index);
            self.windows.push(window);
        }
    }

    /// Puts every window that no anchor holds back in the cascade, in the order they are stacked.
    pub fn organize(&mut self) {
        let loose = self.windows.iter_mut().filter(|window| window.options.anchor.is_none());
        for (index, window) in loose.enumerate() {
            (window.x, window.y) = cascade_at(index);
        }
    }

    pub fn apply(&mut self, input: WindowInput) {
        match input {
            WindowInput::Raise(key) => self.raise(&key),
            WindowInput::Close(key) => self.close(&key),
            WindowInput::Collapse(key) => {
                if let Some(window) = self.get_mut(&key) {
                    window.collapsed = !window.collapsed;
                }
            }
            WindowInput::Resize {
                key,
                edge,
                step,
                height,
                area,
            } => {
                if let Some(window) = self.get_mut(&key) {
                    window.resize(edge, step, height, area);
                }
            }
            WindowInput::TakeBack(key) => {
                if let Some(window) = self.get_mut(&key) {
                    window.take_back();
                }
            }
            WindowInput::Move { key, step, area } => {
                if let Some(window) = self.get_mut(&key) {
                    window.move_by(step, area);
                }
            }
        }
    }
}

fn clamped(x: f32, y: f32, width: f32, (area_width, area_height): (f32, f32)) -> (f32, f32) {
    (
        x.clamp(KEPT - width, (area_width - KEPT).max(KEPT - width)),
        y.clamp(0.0, (area_height - TITLE_HEIGHT).max(0.0)),
    )
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
