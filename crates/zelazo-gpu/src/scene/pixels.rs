//! What a frame shows of images, videos and canvases, whichever API draws it.

use std::{
    borrow::Cow,
    sync::{Arc, Weak},
};

use zelazo_ir::Sampling;
use zelazo_scene::{ImageLevels, Rgba8Image, image_level, video_level};
use zelazo_video::VideoFrame;

/// Which of the three kinds of pixels a source names; one name may be an image and a canvas at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MediaKind {
    Image,
    Video,
    Canvas,
}

/// Pixels a source has now; another `Arc` under the same source is a new frame.
#[derive(Clone)]
pub(crate) enum Pixels {
    Image(Arc<Rgba8Image>),
    Video(Arc<VideoFrame>),
}

impl Pixels {
    #[cfg(feature = "glow")]
    pub(crate) fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Image(a), Self::Image(b)) => Arc::ptr_eq(a, b),
            (Self::Video(a), Self::Video(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// What a texture remembers of the pixels it was made of: enough to know them again, not enough to keep them, so
    /// a decoder gets its buffer back as soon as the window shows a newer frame.
    pub(crate) fn origin(&self) -> Origin {
        match self {
            Self::Image(image) => Origin::Image(Arc::downgrade(image)),
            Self::Video(frame) => Origin::Video(Arc::downgrade(frame)),
        }
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        match self {
            Self::Image(image) => (image.width, image.height),
            Self::Video(frame) => frame.displayed_size(),
        }
    }

    /// The size of the texture that holds level `level` of these pixels (an image's level is an image of its own).
    pub(crate) fn level_size(&self, level: u32) -> (u32, u32) {
        match self {
            Self::Video(frame) if level > 0 => frame.orientation().displayed(frame.level_size(level)),
            _ => self.size(),
        }
    }

    pub(crate) fn usable(&self) -> bool {
        match self {
            Self::Image(image) => image.is_consistent(),
            Self::Video(_) => true,
        }
    }
}

/// The pixels a texture was made of, held weakly: while the allocation stays, no new pixels can have its address.
pub(crate) enum Origin {
    Image(Weak<Rgba8Image>),
    Video(Weak<VideoFrame>),
}

impl Origin {
    pub(crate) fn is(&self, pixels: &Pixels) -> bool {
        match (self, pixels) {
            (Self::Image(a), Pixels::Image(b)) => std::ptr::eq(a.as_ptr(), Arc::as_ptr(b)),
            (Self::Video(a), Pixels::Video(b)) => std::ptr::eq(a.as_ptr(), Arc::as_ptr(b)),
            _ => false,
        }
    }
}

/// The level of `pixels` a texture holds when they are drawn at `drawn` pixels: of an image drawn shrunk, the one the
/// CPU renderer samples it from, else 0 (the pixels themselves).
pub(crate) fn level_of((kind, sampling): (MediaKind, Sampling), drawn: (f32, f32), pixels: &Pixels) -> u32 {
    match pixels {
        Pixels::Image(image) if kind == MediaKind::Image && sampling == Sampling::Linear => {
            image_level((image.width, image.height), drawn)
        }
        Pixels::Video(frame) if sampling == Sampling::Linear => video_level(frame, drawn),
        Pixels::Image(_) | Pixels::Video(_) => 0,
    }
}

/// What a texture is made of: `pixels` of `source`, or the level of an image drawn shrunk the CPU renderer samples it
/// from, with that level (0 for the pixels themselves).
pub(crate) fn leveled(
    levels: &mut ImageLevels,
    (kind, source, sampling): (MediaKind, &str, Sampling),
    drawn: (f32, f32),
    pixels: &Pixels,
) -> (u32, Pixels) {
    let level = level_of((kind, sampling), drawn, pixels);
    match pixels {
        Pixels::Image(image) if level > 0 => (level, Pixels::Image(levels.level(source, image, level))),
        _ => (level, pixels.clone()),
    }
}

/// Bytes of textures not drawn in the last frame that stay for when their source is drawn again (an image scrolled
/// out and back); the least recently drawn go first.
pub(crate) const UNDRAWN_BUDGET: usize = 16 << 20;

/// Which textures stay at the start of a frame: every one drawn in `last`, then the others most recently drawn first
/// while their bytes fit in `budget`. A texture is (the frame it was last drawn in, its bytes).
pub(crate) fn kept(textures: &[(u64, usize)], last: u64, budget: usize) -> Vec<bool> {
    let mut keep: Vec<bool> = textures.iter().map(|(used, _)| *used == last).collect();
    let mut undrawn: Vec<(u64, usize, usize)> = textures
        .iter()
        .enumerate()
        .filter(|(_, (used, _))| *used != last)
        .map(|(index, (used, bytes))| (*used, *bytes, index))
        .collect();
    undrawn.sort_by_key(|(used, _, _)| std::cmp::Reverse(*used));
    let mut left = budget;
    for (_, bytes, index) in undrawn {
        if bytes <= left
            && let Some(flag) = keep.get_mut(index)
        {
            left -= bytes;
            *flag = true;
        }
    }
    keep
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MediaStats {
    pub uploads: usize,
    pub uploaded_bytes: usize,
    pub imported: usize,
}

/// Straight alpha becomes premultiplied before filtering, as in the CPU renderer; opaque pixels go as they are.
pub(crate) fn premultiplied(data: &[u8]) -> Cow<'_, [u8]> {
    let pixels = data.as_chunks::<4>().0;
    if opaque(data) {
        return Cow::Borrowed(data);
    }
    let scale = |channel: u8, alpha: u8| ((u32::from(channel) * u32::from(alpha) + 127) / 255) as u8;
    Cow::Owned(
        pixels
            .iter()
            .flat_map(|&[r, g, b, a]| [scale(r, a), scale(g, a), scale(b, a), a])
            .collect(),
    )
}

/// Every alpha is 255. Blocks of 16 pixels without an early exit inside are read twice as fast as pixel by pixel (a
/// 4K frame 4.2 -> 2.0 ms), which counts for video sent as RGBA.
fn opaque(data: &[u8]) -> bool {
    let (blocks, rest) = data.as_chunks::<64>();
    let block_opaque = |block: &[u8; 64]| {
        let alphas = block
            .as_chunks::<4>()
            .0
            .iter()
            .fold(u32::MAX, |all, &pixel| all & (u32::from_le_bytes(pixel) | 0x00ff_ffff));
        alphas == u32::MAX
    };
    blocks.iter().all(block_opaque) && rest.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_pixels_are_uploaded_as_they_are_and_others_premultiplied() {
        let opaque = [10, 20, 30, 255, 1, 2, 3, 255];
        assert!(matches!(premultiplied(&opaque), Cow::Borrowed(_)));
        let mut long = vec![255; 64 * 3 + 8];
        long[64] = 0;
        assert!(
            matches!(premultiplied(&long), Cow::Borrowed(_)),
            "a colour byte is no alpha"
        );
        for at in [3, 64 + 27, 64 * 3 + 7] {
            long[at] = 254;
            assert!(matches!(premultiplied(&long), Cow::Owned(_)), "alpha at {at}");
            long[at] = 255;
        }
        let mixed = [255, 100, 0, 128, 9, 9, 9, 255, 200, 200, 200, 0];
        assert_eq!(
            premultiplied(&mixed).as_ref(),
            [128, 50, 0, 128, 9, 9, 9, 255, 0, 0, 0, 0]
        );
    }
}
