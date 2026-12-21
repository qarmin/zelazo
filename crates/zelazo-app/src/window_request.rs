//! What an application with a title bar and borders of its own (client-side decorations) asks of its window.

/// An operation of the window manager that a title bar or a border of the application starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowRequest {
    /// Moves the window with the pointer that is held down (a press on the title bar).
    Drag,
    /// Resizes the window by this edge or corner with the pointer that is held down.
    Resize(ResizeEdge),
    Minimize,
    /// Maximizes the window, or restores a maximized one.
    ToggleMaximize,
    /// The window manager's menu of the window (move, resize, always on top) at this point of the window, in units of
    /// layout: a secondary press on the title bar.
    Menu {
        x: f32,
        y: f32,
    },
}

/// An edge or a corner of the window a resize drags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResizeEdge {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

impl ResizeEdge {
    pub const ALL: [Self; 8] = [
        Self::North,
        Self::South,
        Self::East,
        Self::West,
        Self::NorthEast,
        Self::NorthWest,
        Self::SouthEast,
        Self::SouthWest,
    ];

    /// A short stable name, for node keys and logs.
    pub const fn name(self) -> &'static str {
        match self {
            Self::North => "n",
            Self::South => "s",
            Self::East => "e",
            Self::West => "w",
            Self::NorthEast => "ne",
            Self::NorthWest => "nw",
            Self::SouthEast => "se",
            Self::SouthWest => "sw",
        }
    }
}

/// The key of the box `zelazo_widgets::window_frame` puts the application's view in: the window coordinates of a press
/// (`PointerPress::window_x`) are measured from it, so a menu that opens at the press stays where it was asked.
pub const FRAME_BODY_KEY: &str = "window-frame-body";

/// How the main window is framed, as the shell tells the view (`ViewCx::window_frame`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowFrame {
    /// Nobody else draws a title bar and borders: the window manager offers none (a Wayland compositor without
    /// server-side decorations, such as GNOME's) and the application said it draws its own. A view then shows them
    /// (`zelazo_widgets::window_frame`).
    pub own_decorations: bool,
    pub maximized: bool,
}
