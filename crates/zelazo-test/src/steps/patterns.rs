//! What every scenario does to a list or a page, a frame at a time as a user would: each frame is a step of its own.

use zelazo_app::App;

use super::StepRecorder;
use crate::{Harness, clock::FRAME_MS};

/// Frames a glide is followed for, so a scenario ends also where something never comes to rest.
const GLIDE_FRAMES: usize = 600;

impl StepRecorder {
    /// Turns the wheel over the node `key` by `delta` units `turns` times, a frame after each, and then back as many
    /// times.
    pub fn wheel_sweep<A: App>(&mut self, h: &mut Harness<A>, phase: &str, key: &str, delta: f32, turns: usize) {
        let there = std::iter::repeat_n(delta, turns);
        for delta in there.chain(std::iter::repeat_n(-delta, turns)) {
            self.step(h, phase, |h| {
                h.advance(FRAME_MS);
                let (x, y) = middle(h, key)?;
                h.scroll_at(x, y, 0.0, delta)
            });
        }
    }

    /// Takes the pointer from the top edge of the node `key` to its bottom one in `points` places, a frame at each:
    /// rows light up under it. The pointer leaves the window afterwards.
    pub fn walk_pointer<A: App>(&mut self, h: &mut Harness<A>, phase: &str, key: &str, points: usize) {
        for point in 0..points {
            let down = (point as f32 + 0.5) / points as f32;
            self.step(h, phase, |h| {
                h.advance(FRAME_MS);
                let rect = h.rect(key)?;
                h.hover((rect.x + rect.width / 2.0, rect.y + rect.height * down))
            });
        }
        h.pointer_leave();
    }

    /// Clicks the node `key` `clicks` times, a frame after each, without waiting for what the clicks started.
    pub fn click_burst<A: App>(&mut self, h: &mut Harness<A>, phase: &str, key: &str, clicks: usize) {
        for _ in 0..clicks {
            self.step(h, phase, |h| {
                h.advance(FRAME_MS);
                h.click(key)
            });
        }
    }

    /// Flicks the node `key` by `distance` units upwards in `frames` frames (downwards when negative), as a finger does
    /// where a drag scrolls (`Harness::drag_scrolls`), and follows the glide frame by frame until it rests.
    pub fn flick<A: App>(&mut self, h: &mut Harness<A>, phase: &str, key: &str, distance: f32, frames: usize) {
        let mut start = None;
        self.step(h, phase, |h| {
            let from = middle(h, key)?;
            start = Some(from);
            h.press_down(from)
        });
        let Some((x, y)) = start else {
            return;
        };
        for frame in 1..=frames {
            self.step(h, phase, |h| {
                h.advance(FRAME_MS);
                h.drag_to(x, y - distance * frame as f32 / frames as f32)
            });
        }
        self.step(h, phase, |h| h.release((x, y - distance)));
        for _ in 0..GLIDE_FRAMES {
            if !h.gliding() {
                return;
            }
            self.advance(h, phase, FRAME_MS);
        }
    }
}

fn middle<A: App>(h: &mut Harness<A>, key: &str) -> Result<(f32, f32), crate::HarnessError> {
    let rect = h.rect(key)?;
    Ok((rect.x + rect.width / 2.0, rect.y + rect.height / 2.0))
}
