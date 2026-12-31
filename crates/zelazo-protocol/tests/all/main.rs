//! The integration tests of the protocol as one program: an edit of the crate relinks one test binary.

mod common;
mod drags;
mod explore;
mod find;
mod frames;
mod glide;
mod ime;
mod lints;
mod mcp;
mod outline;
mod paint;
mod poses;
mod protocol;
mod sample;
mod screens;
#[cfg(feature = "live")]
mod set_node;
mod slow_frames;
mod sockets;
mod tray;
mod windows;
