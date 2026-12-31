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

    /// The size to decode pictures of `own` size at: as large as they are drawn, in their own shape, never enlarged;
    /// `None` when no window shows them. Decoding at the size of `Visible` as it stands squeezes the picture into the
    /// box, since that is the size told before the first frame.
    #[must_use]
    pub fn decoded_size(self, own: (u32, u32)) -> Option<(u32, u32)> {
        let Self::Visible { width, height } = self else {
            return None;
        };
        let (own_width, own_height) = (u64::from(own.0), u64::from(own.1));
        let (width, height) = (u64::from(width).max(1), u64::from(height).max(1));
        if width >= own_width && height >= own_height {
            return Some(own);
        }
        // Rounded up, so that the picture drawn from this size asks for the same size again.
        let size = if width * own_height <= height * own_width {
            (width, (width * own_height).div_ceil(own_width))
        } else {
            ((height * own_width).div_ceil(own_height), height)
        };
        Some((size.0 as u32, size.1 as u32))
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
