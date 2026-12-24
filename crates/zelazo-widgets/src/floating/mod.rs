//! Windows that float inside the page: each has a title bar to drag it by and a close button, the one pressed last is on
//! top, and they open one below and to the right of the other. The application keeps [`FloatingWindows`] and turns
//! [`WindowInput`] into it; what a window shows is its own.

mod state;
mod view;

pub use state::{
    FloatingWindow, FloatingWindows, TITLE_HEIGHT, WindowAnchor, WindowCorner, WindowDrag, WindowEdge, WindowInput,
    WindowOptions,
};
pub use view::floating_windows;
