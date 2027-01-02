//! The window of a zelazo application: winit events become the same harness operations that tests and the control
//! protocol use, and the frame goes to the screen through wgpu on a render thread. Nothing is drawn while nothing
//! happens.

#[cfg(not(any(feature = "wgpu", feature = "glow", feature = "cpu")))]
compile_error!("zelazo-shell needs at least one renderer feature: `wgpu`, `glow` or `cpu`");

#[cfg(all(
    unix,
    not(target_vendor = "apple"),
    not(target_os = "android"),
    not(any(feature = "x11", feature = "wayland"))
))]
compile_error!("zelazo-shell needs a display server feature on Linux and the BSDs: `x11` or `wayland`");

mod accent_native;
#[cfg(feature = "accessibility")]
pub mod access;
mod activation;
#[cfg(target_os = "android")]
mod android_services;
mod awake;
mod blink;
#[cfg(any(feature = "cpu", feature = "glow"))]
mod buffer_age;
pub mod cli;
mod clicks;
mod control;
mod decorations;
mod desktop_services;
#[cfg(windows)]
mod exe_icon;
mod fallback;
#[cfg(all(
    feature = "clipboard",
    unix,
    not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
))]
mod file_clipboard;
pub mod fonts;
mod frame;
mod frame_log;
mod frame_pointer;
mod gfx;
#[cfg(feature = "glow")]
mod glow;
mod identity;
mod keyboard;
mod keys;
mod options;
mod overlay;
mod painter;
mod platform;
mod preferences;
mod render;
mod session;
mod session_file;
mod slow_watch;
#[cfg(feature = "cpu")]
mod soft;
#[cfg(not(target_family = "wasm"))]
mod stand_still;
mod startup;
#[cfg(windows)]
mod taskbar;
mod theme_watch;
mod touch;
#[cfg(all(feature = "tray", not(any(target_os = "android", target_family = "wasm"))))]
mod tray;
mod wall;
#[cfg(all(target_os = "linux", feature = "wayland"))]
mod wayland_display;
#[cfg(target_family = "wasm")]
mod web_clipboard;
#[cfg(all(target_family = "wasm", feature = "wgpu"))]
mod web_gpu;
#[cfg(target_family = "wasm")]
mod web_services;
#[cfg(all(not(target_family = "wasm"), feature = "wgpu"))]
mod wgpu_native;
#[cfg(feature = "wgpu")]
mod wgpu_painter;
mod window;
#[cfg(windows)]
mod windows_services;

pub use blink::BLINK_MS;
pub use clicks::{ClickCounter, PressedWith};
pub use control::Control;
pub use desktop_services::NotifySender;
pub use fonts::FontSource;
pub use frame_log::{FramePacing, FrameRecord};
pub use identity::WindowIcon;
pub use options::{
    CaretBlink, GlProgramCache, MiddleScroll, Renderer, ShellError, SlowFrameWatch, WheelStep, WindowMode,
    WindowOptions,
};
pub use platform::{PlatformKind, SystemPlatform, platform_for};
pub use session::{Paint, Scene, Session};
pub use touch::Finger;
#[cfg(target_family = "wasm")]
pub use window::run_app_web;
pub use window::{Shell, run_app, run_app_in};
#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "android")]
pub use winit::platform::android::activity::AndroidApp;
pub use zelazo_ir::Cursor;
pub use zelazo_test::WindowStats;
