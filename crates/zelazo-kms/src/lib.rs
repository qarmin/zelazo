//! A zelazo application on a Linux console without a display server: the CPU renderer draws into a DRM/KMS dumb
//! buffer and libinput (touch, mouse, keyboard) feeds the same `Session` the windowed shell uses.

mod display;
mod error;
mod input;
mod keymap;
mod run_loop;

pub use display::Display;
pub use error::KmsError;
pub use run_loop::{KmsOptions, run_app};
