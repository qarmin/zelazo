//! The Android platform as a small safe Rust API, so application code never touches JNI or `unsafe`: the system bars
//! (`insets`, `set_system_bars_light`), the clipboard, vibration and haptic tick, share sheet (text and files), notifications, opening links, the locale, the private directories, permissions and all files access. One `Android` per activity, made in `android_main`.
//! Calls block on the Java side and may be made from any thread; each returns an error instead of panicking when
//! Android refuses (a missing permission, no handler for a link).

#![cfg(target_os = "android")]

mod activity;
mod bars;
mod bridge;
mod clipboard;
mod device;
mod error;
mod insets;
mod intents;
mod locale;
mod notifications;
mod paths;
mod permissions;
mod picker;
mod share_file;
mod vibration;

pub use activity::Android;
pub use bridge::{ActivityOutcome, PermissionOutcome};
pub use error::AndroidError;
pub use insets::Insets;
