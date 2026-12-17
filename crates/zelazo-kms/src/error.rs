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
    #[error("event loop: {0}")]
    Loop(#[source] std::io::Error),
}
