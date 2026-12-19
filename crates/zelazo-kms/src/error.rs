#[derive(Debug, thiserror::Error)]
pub enum KmsError {
    #[error("cannot open the display device {path}: {source}")]
    Open { path: String, source: std::io::Error },
    #[error("display: {0}")]
    Display(#[source] std::io::Error),
    #[error("the display device has no connected output with a mode and a free CRTC")]
    NoOutput,
    #[error("no input device could be opened (permissions on /dev/input/event*?)")]
    NoInput,
    #[error("the framebuffer has {0} bits a pixel; only 32 are drawn")]
    PixelFormat(u32),
    #[error("unknown rotation {0:?}: 0, 90, 180 or 270 (or weston's rotate-90 and so on)")]
    Rotation(String),
    #[error("event loop: {0}")]
    Loop(#[source] std::io::Error),
}
