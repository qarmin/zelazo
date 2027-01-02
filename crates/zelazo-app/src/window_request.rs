//! What an application asks of its main window while it runs, and where the window was when it closed.

use serde::{Deserialize, Serialize};

/// An operation on the main window (see [`Task::window`](crate::Task::window)). A window manager may refuse any of
/// them, and a Wayland compositor lets no application move its window, raise it or keep it above the others.
#[derive(Clone, Debug, PartialEq)]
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
    /// Nothing on Wayland, where a window comes to the front only for another program that hands it on: [`Self::FocusFor`].
    Focus,
    /// Like [`Self::Focus`], for another program that asked for this window and handed over the token that lets it: "Show
    /// in folder" over D-Bus (the `startup_id` of `org.freedesktop.FileManager1`, `activation-token` in the platform data
    /// of `org.freedesktop.Application`), or a second start of the application that passes its `XDG_ACTIVATION_TOKEN` on.
    FocusFor(String),
    /// Marks the window in the taskbar as waiting for the user (`true`), until it gets the focus or `false` takes the
    /// mark back; nothing while it has the focus.
    Attention(bool),
    /// Takes the window off the screen and the taskbar (`false`), which an application that lives on in its tray does
    /// instead of closing, or shows it again.
    Visible(bool),
    /// How far a long job is, on the window's button in the taskbar. Windows only.
    Progress(TaskbarProgress),
    /// A count on the window's button in the taskbar, such as unread messages; `None` and 0 take it away. Windows only.
    Badge(Option<u32>),
    /// The window manager's menu of the window (move, resize, always on top) at this point of the window, in units of
    /// layout: a secondary press on the title bar.
    Menu {
        x: f32,
        y: f32,
    },
}

/// See [`WindowRequest::Progress`]; the fractions go from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum TaskbarProgress {
    #[default]
    None,
    /// Something runs and nobody knows how long.
    Indeterminate,
    Running(f32),
    Paused(f32),
    Failed(f32),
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

/// The main window as it is now: what [`App::window_changed`](crate::App::window_changed) tells an application and
/// [`ViewCx::window`](crate::ViewCx::window) a view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowState {
    /// The size of the view in units of layout; 0 before the first frame.
    pub width: f32,
    pub height: f32,
    /// Pixels of the screen per unit of layout, the application's zoom included: what a picture drawn at its own
    /// resolution is divided by.
    pub scale: f32,
    /// The window has the keyboard. A window drawn for a test or a picture has it.
    pub focused: bool,
    pub maximized: bool,
    /// The window fills its monitor, whoever asked for it: a window manager may take a window out of full screen.
    pub fullscreen: bool,
    /// Nobody sees the window: it is minimized, covered whole or taken off the screen, its page is a tab in the background,
    /// or Android put the application into the background. No frame is drawn then, so an
    /// application stops here the work that only feeds the picture. On Android this is the last moment to save what must not be lost, in
    /// the update itself and not in a task: the system ends a process in the background without another word. Told as far as
    /// the system tells it; a window drawn for a test or a picture is seen.
    pub hidden: bool,
    /// Nobody else draws a title bar and borders: the window manager offers none (a Wayland compositor without
    /// server-side decorations, such as GNOME's) and the application said it draws its own. A view then shows them
    /// (`zelazo_widgets::window_frame`).
    pub own_decorations: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 0.0,
            height: 0.0,
            scale: 1.0,
            focused: true,
            maximized: false,
            fullscreen: false,
            hidden: false,
            own_decorations: false,
        }
    }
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
