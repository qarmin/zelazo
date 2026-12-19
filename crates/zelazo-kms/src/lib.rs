//! A zelazo application on a Linux console without a display server: the CPU renderer draws into a DRM/KMS dumb
//! buffer or a framebuffer device (`/dev/fb0`), turned to the panel's mounting, and libinput (touch, mouse, keyboard)
//! feeds the same `Session` the windowed shell uses. Linux only: elsewhere the crate is empty.
#![cfg(target_os = "linux")]

mod blit;
mod console;
mod drm_output;
mod error;
mod fb_output;
mod input;
mod keymap;
mod output;
mod rotation;
mod run_loop;
mod stop;

pub use error::KmsError;
pub use output::{Display, Output};
pub use rotation::Rotation;
pub use run_loop::{KmsOptions, run_app};
