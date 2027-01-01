//! How the GPU side fails, and what a window reports of each backend it tried.

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("no graphics adapter is available: {0}")]
    NoAdapter(String),
    #[error("the graphics device could not be created: {0}")]
    NoDevice(String),
    #[error("the graphics device was lost: {0}")]
    DeviceLost(String),
    #[error("the graphics device reported an error: {0}")]
    Device(String),
    #[error("{width}x{height} pixels are more than the {limit} a side the graphics device can draw")]
    TooLarge { width: u32, height: u32, limit: u32 },
    #[error("drawing a frame panicked: {0}")]
    Panicked(String),
    #[error("the window surface cannot be used: {0}")]
    Surface(String),
    #[error("{width}x{height} pixels need {expected} bytes, {actual} were given")]
    FrameSize {
        width: u32,
        height: u32,
        expected: usize,
        actual: usize,
    },
    #[error("OpenGL cannot be used: {0}")]
    Gl(String),
    #[error("reading pixels back failed: {0}")]
    Readback(String),
}

/// One try at a graphics backend: what was tried and what came of it, the adapter or the error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub backend: String,
    pub outcome: Result<String, String>,
}
