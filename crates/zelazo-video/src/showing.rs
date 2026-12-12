use serde::{Deserialize, Serialize};

/// Where the window draws a stream, as its decoder is told: a stream nobody sees need not be decoded, and one shown
/// small can be decoded or scaled smaller by the decoder itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Showing {
    /// No window has drawn a frame with this hub yet.
    #[default]
    Unknown,
    /// The last frame drawn has no part of the stream on screen: not in the view, scrolled away or clipped.
    Hidden,
    /// The size its picture is drawn at, in physical pixels: the box with `MediaFit::Fill` (and before the first
    /// frame), smaller with `Contain`, larger than the box with `Cover`; the largest when the stream is shown more than
    /// once, and whole even when only a part of it is on screen.
    Visible { width: u32, height: u32 },
}

impl Showing {
    /// Whether frames of the stream may reach the screen: visible, or not known yet.
    pub const fn wanted(self) -> bool {
        !matches!(self, Self::Hidden)
    }

    /// The larger of two boxes of one stream.
    #[must_use]
    pub fn larger(self, other: Self) -> Self {
        match (self, other) {
            (Self::Visible { width, height }, Self::Visible { width: w, height: h }) => {
                if u64::from(w) * u64::from(h) > u64::from(width) * u64::from(height) {
                    other
                } else {
                    self
                }
            }
            (Self::Visible { .. }, _) => self,
            _ => other,
        }
    }
}
