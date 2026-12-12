//! The window of a zelazo application: winit events become the same harness operations that tests and the control
//! protocol use, and the frame goes to the screen through wgpu on a render thread. Nothing is drawn while nothing
//! happens.

#[cfg(feature = "accessibility")]
pub mod access;
mod blink;
pub mod cli;
mod clicks;
mod control;
mod frame;
mod frame_log;
mod gfx;
#[cfg(feature = "glow")]
mod glow;
mod keys;
mod options;
mod overlay;
mod painter;
mod platform;
mod preferences;
mod render;
mod session;
mod soft;
mod startup;
mod theme_watch;
mod touch;
mod wall;
#[cfg(feature = "wgpu")]
mod wgpu_painter;
mod window;

pub use blink::BLINK_MS;
pub use clicks::ClickCounter;
pub use control::Control;
pub use frame_log::{FramePacing, FrameRecord};
pub use options::{CaretBlink, GlProgramCache, Renderer, ShellError, WheelStep, WindowMode, WindowOptions};
pub use overlay::{Made, lines as overlay_lines, overlay};
pub use platform::{PlatformKind, SystemPlatform, platform_for};
pub use session::{Paint, Scene, Session};
pub use touch::Finger;
pub use window::{Shell, run_app};
pub use zelazo_ir::Cursor;
pub use zelazo_test::WindowStats;
