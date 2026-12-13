//! An animation as pictures: the part of the screen that moves, at rest and at every moment it changed, side by side,
//! so two runs can be compared as one image (a pixel comparison of two strips shows which frame differs).

use zelazo_raster_cpu::Frame;

use crate::{
    error::HarnessError,
    tape::{Tape, TapeFrame},
};

/// Pictures kept at most, the frame at rest included: a spinner that never stops shows its first turns.
const MAX_SHOTS: usize = 16;
/// Room around what moves, in logical pixels.
const MARGIN: f32 = 6.0;
const GAP: u32 = 6;
/// Under each picture: a bar as long as the moment is far into the tape.
const BAR: u32 = 3;
const MAX_WIDTH: u32 = 1600;
const BACKGROUND: [u8; 4] = [128, 128, 128, 255];
const BAR_COLOR: [u8; 4] = [79, 140, 255, 255];

/// Collects the screen at rest and at every moment its looks changed; [`StripRecorder::finish`] cuts them to what
/// moved.
#[derive(Debug)]
pub struct StripRecorder {
    shots: Vec<(Option<u64>, Frame)>,
    last: TapeFrame,
    scale: f32,
}

impl StripRecorder {
    pub fn new(rest: Frame, looks: TapeFrame, scale: f32) -> Self {
        Self {
            shots: vec![(None, rest)],
            last: looks,
            scale,
        }
    }

    /// Takes the picture `picture` makes when `looks` differ from the moment before and there is room for it.
    pub fn offer(
        &mut self,
        at_ms: u64,
        looks: &TapeFrame,
        picture: impl FnOnce() -> Result<Frame, HarnessError>,
    ) -> Result<(), HarnessError> {
        if *looks == self.last || self.shots.len() >= MAX_SHOTS {
            return Ok(());
        }
        self.last = looks.clone();
        self.shots.push((Some(at_ms), picture()?));
        Ok(())
    }

    /// The pictures cut to the box around everything `tape` saw move, in rows no wider than 1600 pixels, a bar
    /// under each as long as its moment is far into the tape; `None` when nothing moved.
    pub fn finish(self, tape: &Tape) -> Result<Option<Frame>, HarnessError> {
        let Some(first) = self.shots.first().map(|(_, frame)| frame) else {
            return Ok(None);
        };
        let boxes = tape
            .tracks
            .iter()
            .flat_map(|track| std::iter::once(&track.rest).chain(&track.looks))
            .filter_map(|look| look.and_then(|look| look.drawn));
        let Some([left, top, right, bottom]) = boxes.fold(None, |seen: Option<[f32; 4]>, [x, y, w, h]| {
            let [l, t, r, b] = seen.unwrap_or([x, y, x + w, y + h]);
            Some([l.min(x), t.min(y), r.max(x + w), b.max(y + h)])
        }) else {
            return Ok(None);
        };
        let (frame_w, frame_h) = (first.width() as f32, first.height() as f32);
        let x = ((left - MARGIN) * self.scale).floor().clamp(0.0, frame_w - 1.0);
        let y = ((top - MARGIN) * self.scale).floor().clamp(0.0, frame_h - 1.0);
        let w = (((right + MARGIN) * self.scale).ceil().min(frame_w) - x).max(1.0);
        let h = (((bottom + MARGIN) * self.scale).ceil().min(frame_h) - y).max(1.0);
        let (x, y, w, h) = (x as u32, y as u32, w as u32, h as u32);
        let end_ms = tape.at_ms.last().copied().unwrap_or(0).max(1);
        let columns = ((MAX_WIDTH - GAP) / (w + GAP)).clamp(1, self.shots.len() as u32);
        let rows = (self.shots.len() as u32).div_ceil(columns);
        let width = GAP + columns * (w + GAP);
        let height = GAP + rows * (h + BAR + 2 + GAP);
        let mut pixels = BACKGROUND.repeat((width * height) as usize);
        for (index, (at_ms, frame)) in self.shots.iter().enumerate() {
            let index = index as u32;
            let (cell_x, cell_y) = (
                GAP + (index % columns) * (w + GAP),
                GAP + (index / columns) * (h + BAR + 2 + GAP),
            );
            let cut = frame.crop(x, y, w, h)?;
            paint(&mut pixels, width, &cut, (cell_x, cell_y));
            let bar = at_ms.map_or(0, |at_ms| (u64::from(w) * at_ms.min(end_ms) / end_ms) as u32);
            fill(&mut pixels, width, (cell_x, cell_y + h + 2), (bar.max(1), BAR));
        }
        Ok(Some(Frame::from_rgba(width, height, pixels)?))
    }
}

fn paint(pixels: &mut [u8], width: u32, frame: &Frame, (left, top): (u32, u32)) {
    let length = (frame.width() * 4) as usize;
    for (row, line) in frame.data().chunks_exact(length).enumerate() {
        let to = (((top + row as u32) * width + left) * 4) as usize;
        if let Some(target) = pixels.get_mut(to..to + length) {
            target.copy_from_slice(line);
        }
    }
}

fn fill(pixels: &mut [u8], width: u32, (left, top): (u32, u32), (w, h): (u32, u32)) {
    for row in top..top + h {
        let to = ((row * width + left) * 4) as usize;
        if let Some(target) = pixels.get_mut(to..to + (w * 4) as usize) {
            for pixel in target.as_chunks_mut::<4>().0 {
                pixel.copy_from_slice(&BAR_COLOR);
            }
        }
    }
}
