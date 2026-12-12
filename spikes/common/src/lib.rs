//! Shared, dependency-free scaffolding so every toolkit spike runs the identical workload and reports identical metrics.
pub mod args;
pub mod cpu;
pub mod data;
pub mod frames;
pub mod stats;

pub use args::{Args, Backend, SWITCH_PERIOD_SECS, Scenario, UiKind, UiMode, page_at, widget_text};
pub use frames::{FrameRing, StreamHandle};
pub use stats::Recorder;
