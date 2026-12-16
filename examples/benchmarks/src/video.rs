//! Made-up video for the streams scenarios, the same as the spikes send (`spikes/common/src/frames.rs`): a ring of
//! RGBA frames made once per resolution and shared by the streams, which a thread per stream sends at the mode's rate,
//! as a camera or a decoder would (see `next_due`). Stream `i` sends ring frame `(n + i) % RING`, the ring's own bytes
//! as the spikes send them, not a copy.

use std::{
    sync::{Arc, OnceLock},
    thread,
};

#[cfg(unix)]
mod sending;

#[cfg(unix)]
pub use sending::{send_frames, start};

pub(crate) const RING: usize = 8;

/// The resolution and rate every stream of a video scenario sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Hd60,
    Uhd30,
}

impl Mode {
    pub const fn width(self) -> u32 {
        match self {
            Self::Hd60 => 1920,
            Self::Uhd30 => 3840,
        }
    }

    pub const fn height(self) -> u32 {
        match self {
            Self::Hd60 => 1080,
            Self::Uhd30 => 2160,
        }
    }

    pub const fn fps(self) -> u32 {
        match self {
            Self::Hd60 => 60,
            Self::Uhd30 => 30,
        }
    }

    /// Made when a scenario of this mode first asks for frames: the other scenarios' profile and start-up stay free
    /// of it (the 4K ring alone is 265 MB).
    pub fn ring(self) -> &'static [Arc<Vec<u8>>] {
        static HD: OnceLock<Vec<Arc<Vec<u8>>>> = OnceLock::new();
        static UHD: OnceLock<Vec<Arc<Vec<u8>>>> = OnceLock::new();
        let frames = match self {
            Self::Hd60 => &HD,
            Self::Uhd30 => &UHD,
        };
        frames.get_or_init(|| {
            thread::scope(|scope| {
                #[expect(
                    clippy::needless_collect,
                    reason = "every thread is started before the first is joined"
                )]
                let makers: Vec<_> = (0..RING)
                    .map(|index| scope.spawn(move || Arc::new(render(self.width(), self.height(), index))))
                    .collect();
                makers
                    .into_iter()
                    .map(|maker| maker.join().unwrap_or_default())
                    .collect()
            })
        })
    }
}

/// One frame of the ring: eight colour bars shifted by `index`, a white square moving across and a red tick strip
/// at the bottom that tells the frame; pixel for pixel what the spikes draw.
fn render(width: u32, height: u32, index: usize) -> Vec<u8> {
    let (width, height) = (width as usize, height as usize);
    let mut data = vec![255_u8; width * height * 4];
    let bar_width = width / 8;
    let shift = index * bar_width / RING;
    let side = height / 4;
    let (square_x, square_y) = ((index * width / RING) % (width - side), height / 3);
    let channel = |on: bool| if on { 220_u8 } else { 40 };
    for (y, row) in data.chunks_exact_mut(width * 4).enumerate() {
        let shade = (y * 255 / height) as u8;
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let bar = ((x + shift) / bar_width) % 8;
            let in_square = (square_x..square_x + side).contains(&x) && (square_y..square_y + side).contains(&y);
            let rgb = if y > height - 24 && (x / 16) % RING == index {
                [255, 0, 0]
            } else if in_square {
                [255, 255, 255]
            } else {
                [
                    channel(bar & 1 != 0),
                    channel(bar & 2 != 0) / 2 + shade / 2,
                    channel(bar & 4 != 0),
                ]
            };
            pixel.copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    data
}

/// The label of a stream's tile, as the spikes put on theirs.
pub fn label(stream: usize, mode: Mode) -> String {
    format!("#{stream} {}x{} at {} fps", mode.width(), mode.height(), mode.fps())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_has_the_bars_the_square_and_the_tick_of_its_index() {
        for mode in [Mode::Hd60, Mode::Uhd30] {
            let (width, height) = (mode.width() as usize, mode.height() as usize);
            let frame = render(mode.width(), mode.height(), 2);
            let pixel = |x: usize, y: usize| &frame[(y * width + x) * 4..][..4];
            let side = height / 4;
            let square_x = 2 * width / RING;
            assert_eq!(pixel(square_x + side / 2, height / 3 + 1), [255, 255, 255, 255]);
            assert_eq!(pixel(2 * 16, height - 1), [255, 0, 0, 255]);
            assert_eq!(pixel(0, 0), [40, 20, 40, 255]);
        }
    }
}
