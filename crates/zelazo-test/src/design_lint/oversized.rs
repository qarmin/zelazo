//! Pictures decoded at many more pixels than they are drawn with.

use std::collections::HashMap;

use zelazo_layout::Rect;
use zelazo_scene::{Assets, Command, Op, image_level};

use super::DesignLint;
use crate::{HarnessError, harness::HarnessCore};

const BYTES_PER_PIXEL: f64 = 4.0;

struct Drawn {
    key: String,
    width: f32,
    height: f32,
}

impl HarnessCore {
    /// The pictures in sight that keep more than `allowed` bytes for pixels nobody sees; one drawn in several places is
    /// judged by the largest.
    pub(crate) fn oversized_pictures(&mut self, allowed: usize) -> Result<Vec<DesignLint>, HarnessError> {
        let window = Rect::new(0.0, 0.0, self.width as f32, self.height as f32);
        let (list, _, assets) = self.paint_input()?;
        let mut largest = HashMap::new();
        for command in &list.commands {
            note_drawn(command, Some(window), assets, &mut largest);
        }
        let mut found: Vec<DesignLint> = largest
            .into_iter()
            .filter_map(|(source, drawn)| judge(source, drawn, assets, allowed))
            .collect();
        found.sort_by(|a, b| a.key().cmp(b.key()));
        Ok(found)
    }
}

/// The commands of a turned layer are upright, before the turn, so where they lie says nothing about the window.
fn note_drawn<'a>(
    command: &'a Command,
    window: Option<Rect>,
    assets: &dyn Assets,
    largest: &mut HashMap<&'a str, Drawn>,
) {
    let part = command
        .clip
        .map_or(Some(command.op.rect()), |clip| command.op.rect().intersect(clip));
    let seen = part.and_then(|part| window.map_or(Some(part), |window| part.intersect(window)));
    if seen.is_none_or(zelazo_layout::Rect::is_empty) {
        return;
    }
    match &command.op {
        Op::Image { rect, source, fit, .. } => {
            let Some(image) = assets.image(source) else { return };
            let [_, _, width, height] =
                fit.place([rect.x, rect.y, rect.width, rect.height], (image.width, image.height));
            if largest
                .get(source.as_str())
                .is_none_or(|before| width * height > before.width * before.height)
            {
                let key = command.key.to_string();
                largest.insert(source, Drawn { key, width, height });
            }
        }
        Op::Turned { commands, .. } => {
            for command in commands {
                note_drawn(command, None, assets, largest);
            }
        }
        _ => {}
    }
}

fn judge(source: &str, drawn: Drawn, assets: &dyn Assets, allowed: usize) -> Option<DesignLint> {
    let image = assets.image(source)?;
    let size = (image.width, image.height);
    let unseen = f64::from(size.0) * f64::from(size.1) - f64::from(drawn.width) * f64::from(drawn.height);
    let wasted = (unseen.max(0.0) * BYTES_PER_PIXEL) as usize;
    let halves = image_level(size, (drawn.width, drawn.height)) > 0;
    (halves && wasted > allowed).then(|| DesignLint::OversizedPicture {
        key: drawn.key,
        source: source.to_owned(),
        size,
        drawn: (drawn.width.round() as u32, drawn.height.round() as u32),
        wasted,
    })
}
