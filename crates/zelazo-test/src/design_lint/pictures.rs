//! Pictures of another size or shape than they are drawn with.

use std::collections::HashMap;

use zelazo_ir::{NodeKey, Sampling};
use zelazo_layout::Rect;
use zelazo_scene::{Assets, Command, Op, image_level};

use super::DesignLint;
use crate::{HarnessError, harness::HarnessCore};

const BYTES_PER_PIXEL: f64 = 4.0;
/// How much further one direction may be stretched than the other before a face or a circle looks wrong.
const MAX_STRETCH: f32 = 1.1;
/// Fewer than two pixels drawn for one of the picture still look sharp enough on most of them.
const MAX_ENLARGED: f32 = 2.0;
/// A picture smaller than this in either direction is a pattern or a shade meant to be stretched.
const MIN_PIXELS: u32 = 16;

struct Drawn {
    key: String,
    width: f32,
    height: f32,
    smooth: bool,
}

#[derive(Default)]
struct Pictures<'a> {
    /// Of the pictures drawn in several places the largest one.
    largest: HashMap<&'a str, Drawn>,
    stretched: Vec<DesignLint>,
}

impl HarnessCore {
    /// The pictures in sight that keep more than `allowed` bytes for pixels nobody sees, are drawn out of shape, or
    /// have too few pixels; the size of one drawn in several places is judged by the largest.
    pub(crate) fn picture_lints(&mut self, allowed: usize) -> Result<Vec<DesignLint>, HarnessError> {
        let window = Rect::new(0.0, 0.0, self.width as f32, self.height as f32);
        let (list, _, assets) = self.paint_input()?;
        let mut pictures = Pictures::default();
        for command in &list.commands {
            pictures.note(command, Some(window), assets);
        }
        let mut found = pictures.stretched;
        found.extend(
            (pictures.largest.into_iter()).filter_map(|(source, drawn)| judge_size(source, drawn, assets, allowed)),
        );
        found.sort_by(|a, b| a.key().cmp(b.key()));
        Ok(found)
    }
}

impl<'a> Pictures<'a> {
    /// The commands of a turned layer are upright, before the turn, so where they lie says nothing about the window.
    fn note(&mut self, command: &'a Command, window: Option<Rect>, assets: &dyn Assets) {
        let part = command
            .clip
            .map_or(Some(command.op.rect()), |clip| command.op.rect().intersect(clip));
        let seen = part.and_then(|part| window.map_or(Some(part), |window| part.intersect(window)));
        if seen.is_none_or(Rect::is_empty) {
            return;
        }
        match &command.op {
            Op::Image {
                rect,
                source,
                fit,
                sampling,
                ..
            } => {
                let Some(image) = assets.image(source) else { return };
                let size = (image.width, image.height);
                let [_, _, width, height] = fit.place([rect.x, rect.y, rect.width, rect.height], size);
                self.stretched
                    .extend(judge_shape(&command.key, source, size, (width, height)));
                let before = self.largest.get(source.as_str());
                if before.is_none_or(|before| width * height > before.width * before.height) {
                    let drawn = Drawn {
                        key: command.key.to_string(),
                        width,
                        height,
                        smooth: *sampling == Sampling::Linear,
                    };
                    self.largest.insert(source, drawn);
                }
            }
            Op::Video { rect, source, fit, .. } => {
                let Some(frame) = assets.video_frame(source) else {
                    return;
                };
                let size = frame.displayed_size();
                let [_, _, width, height] = fit.place([rect.x, rect.y, rect.width, rect.height], size);
                self.stretched
                    .extend(judge_shape(&command.key, source, size, (width, height)));
            }
            Op::Turned { commands, .. } => {
                for command in commands {
                    self.note(command, None, assets);
                }
            }
            _ => {}
        }
    }
}

fn rounded((width, height): (f32, f32)) -> (u32, u32) {
    (width.round() as u32, height.round() as u32)
}

fn is_pattern(size: (u32, u32)) -> bool {
    size.0.min(size.1) < MIN_PIXELS
}

fn judge_shape(key: &NodeKey, source: &str, size: (u32, u32), drawn: (f32, f32)) -> Option<DesignLint> {
    if is_pattern(size) {
        return None;
    }
    let (across, down) = (drawn.0 / size.0 as f32, drawn.1 / size.1 as f32);
    let stretch = across.max(down) / across.min(down);
    // A box a pixel off, as rounding leaves it, is out of shape by a lot when it is small.
    let off = (drawn.0 - size.0 as f32 * down)
        .abs()
        .min((drawn.1 - size.1 as f32 * across).abs());
    (stretch > MAX_STRETCH && off > 2.0).then(|| DesignLint::StretchedPicture {
        key: key.to_string(),
        source: source.to_owned(),
        size,
        drawn: rounded(drawn),
    })
}

fn judge_size(source: &str, drawn: Drawn, assets: &dyn Assets, allowed: usize) -> Option<DesignLint> {
    let image = assets.image(source)?;
    let size = (image.width, image.height);
    let enlarged = (drawn.width / size.0 as f32).min(drawn.height / size.1 as f32);
    if enlarged >= MAX_ENLARGED && drawn.smooth && !is_pattern(size) {
        return Some(DesignLint::BlurredPicture {
            key: drawn.key,
            source: source.to_owned(),
            size,
            drawn: rounded((drawn.width, drawn.height)),
        });
    }
    let unseen = f64::from(size.0) * f64::from(size.1) - f64::from(drawn.width) * f64::from(drawn.height);
    let wasted = (unseen.max(0.0) * BYTES_PER_PIXEL) as usize;
    let halves = image_level(size, (drawn.width, drawn.height)) > 0;
    (halves && wasted > allowed).then(|| DesignLint::OversizedPicture {
        key: drawn.key,
        source: source.to_owned(),
        size,
        drawn: rounded((drawn.width, drawn.height)),
        wasted,
    })
}
