//! What an application asks of its main window while it runs, and where the window was when it closed.

use serde::{Deserialize, Serialize};

/// An operation on the main window (see [`Task::window`](crate::Task::window)). A window manager may refuse any of
/// them, and a Wayland compositor lets no application move its window, raise it or keep it above the others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowRequest {
    /// Moves the window (a title bar of the application) with the pointer that is held down (a press on the title bar).
    Drag,
    /// Resizes the window by this edge or corner with the pointer that is held down.
    Resize(ResizeEdge),
    Minimize,
    /// Maximizes the window, or restores a maximized one.
    ToggleMaximize,
    /// Maximizes the window (`true`) or restores it.
    Maximize(bool),
    /// Fills the monitor the window is on (`true`) or goes back to its size.
    Fullscreen(bool),
    /// The size of the view, in units of layout (pixels with `WindowOptions::unscaled`), as at the start.
    SetSize {
        width: u32,
        height: u32,
    },
    /// The top left of the window on the desktop, in the units of [`Self::SetSize`].
    MoveTo {
        x: i32,
        y: i32,
    },
    /// Keeps the window above the others (`true`), or lets them cover it again.
    AlwaysOnTop(bool),
    /// Brings the window to the front with the keyboard focus. Only in answer to the user: a window that takes the
    /// focus by itself steals what is being typed elsewhere, [`Self::Attention`] is for that.
    Focus,
    /// Marks the window in the taskbar as waiting for the user (`true`), until it gets the focus or `false` takes the
    /// mark back; nothing while it has the focus.
    Attention(bool),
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

/// Where the main window was, for the next start to open it there again: `App::on_close` gets it and the application
/// saves it with its settings. Sizes and positions are in units of layout (pixels with `WindowOptions::unscaled`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPlacement {
    /// The size of the view; of a maximized or full screen window the size it goes back to.
    pub width: u32,
    pub height: u32,
    /// The top left on the desktop, for `WindowOptions::position`; of a maximized window the place it goes back to.
    /// `None` where the system does not tell (Wayland).
    pub position: Option<(i32, i32)>,
    pub maximized: bool,
}
