//! The pointer drawn over a film (`cursor = true`): an arrow that glides to the node of the next `press`, `type` or
//! `scroll` in the last `MOVE_MS` before it and stays there, and a ring that opens where a `press` happened.

use zelazo_test::Harness;

use crate::script::{Action, Generic, Step};

pub(crate) const MOVE_MS: u64 = 300;
pub(crate) const RING_MS: u64 = 350;

const SAMPLES: u32 = 4;
const ARROW: [(f32, f32); 7] = [
    (0.0, 0.0),
    (0.0, 17.0),
    (4.2, 13.0),
    (7.2, 19.5),
    (10.0, 18.3),
    (7.2, 12.0),
    (12.5, 12.0),
];
const OUTLINE: f32 = 1.0;
const RING_START_RADIUS: f32 = 6.0;
const RING_GROWTH: f32 = 22.0;
const RING_THICKNESS: f32 = 2.5;
const RING_COLOR: [f32; 3] = [77.0, 159.0, 255.0];
const RING_ALPHA: f32 = 0.9;
const WHITE: [f32; 3] = [255.0; 3];
const BLACK: [f32; 3] = [16.0; 3];

/// The key of the node a step acts on, and whether the step is a click.
fn target<A>(step: &Step<A>) -> Option<(&str, bool)> {
    match &step.action {
        Action::Generic(Generic::Press { target }) => Some((target, true)),
        Action::Generic(
            Generic::Type { target, .. } | Generic::Replace { target, .. } | Generic::Scroll { target, .. },
        ) => Some((target, false)),
        Action::Generic(Generic::Caption { .. } | Generic::Key { .. }) | Action::App(_) => None,
    }
}

fn center<A: zelazo_app::App>(harness: &mut Harness<A>, key: &str) -> Option<(f32, f32)> {
    let rect = harness.rect(key).ok()?;
    let scale = harness.scale_factor();
    Some((
        (rect.x + rect.width / 2.0) * scale,
        (rect.y + rect.height / 2.0) * scale,
    ))
}

/// Where the pointer is and when it last pressed, in frame pixels and milliseconds.
#[derive(Default)]
pub(crate) struct Pointer {
    at: Option<(f32, f32)>,
    pressed_ms: Option<u64>,
}

impl Pointer {
    /// Called when `step` is carried out, before it acts.
    pub fn arrive<A: zelazo_app::App, S>(&mut self, harness: &mut Harness<A>, step: &Step<S>) {
        let Some((key, press)) = target(step) else { return };
        if let Some(at) = center(harness, key) {
            self.at = Some(at);
            if press {
                self.pressed_ms = Some(step.at_ms);
            }
        }
    }

    /// Draws the pointer into the RGBA `data` of a frame `width` pixels wide at `now_ms`; `upcoming` are the steps
    /// not yet carried out.
    pub fn draw<A: zelazo_app::App, S>(
        &self,
        harness: &mut Harness<A>,
        upcoming: &[Step<S>],
        now_ms: u64,
        data: &mut [u8],
        width: u32,
    ) {
        let scale = harness.scale_factor();
        let mut position = self.at;
        let next = upcoming
            .iter()
            .find_map(|step| target(step).map(|(key, _)| (step.at_ms, key)));
        if let Some((at_ms, key)) = next.filter(|(at_ms, _)| at_ms.saturating_sub(now_ms) < MOVE_MS)
            && let Some(goal) = center(harness, key)
        {
            let progress = 1.0 - (at_ms - now_ms) as f32 / MOVE_MS as f32;
            let eased = progress * progress * (3.0 - 2.0 * progress);
            let from = position.unwrap_or(goal);
            position = Some((from.0 + (goal.0 - from.0) * eased, from.1 + (goal.1 - from.1) * eased));
        }
        let Some((x, y)) = position else { return };
        if let Some(age) = self
            .pressed_ms
            .map(|pressed| now_ms - pressed)
            .filter(|age| *age < RING_MS)
        {
            ring(data, width, (x, y), age as f32 / RING_MS as f32, scale);
        }
        arrow(data, width, (x, y), scale);
    }
}

/// Mixes `color` into pixel `(px, py)` with the share of `samples` out of `SAMPLES * SAMPLES` that hit each shape.
fn blend(data: &mut [u8], width: u32, (px, py): (u32, u32), layers: &[([f32; 3], f32)]) {
    let start = (py as usize * width as usize + px as usize) * 4;
    let Some(pixel) = data.get_mut(start..start + 3) else {
        return;
    };
    let covered: f32 = layers.iter().map(|(_, share)| share).sum();
    for (channel, value) in pixel.iter_mut().enumerate() {
        let mixed: f32 = layers
            .iter()
            .map(|(color, share)| color.get(channel).copied().unwrap_or_default() * share)
            .sum();
        *value = (f32::from(*value) * (1.0 - covered) + mixed).round().clamp(0.0, 255.0) as u8;
    }
}

/// Runs `classify` on a grid of samples in every pixel of the box `[from, to]` and hands each pixel's shares to `blend`.
fn paint<const N: usize>(
    data: &mut [u8],
    width: u32,
    (from, to): ((f32, f32), (f32, f32)),
    classify: impl Fn(f32, f32) -> Option<usize>,
    colors: [([f32; 3], f32); N],
) {
    let height = (data.len() / 4) as u32 / width.max(1);
    let (x0, y0) = (from.0.floor().max(0.0) as u32, from.1.floor().max(0.0) as u32);
    let (x1, y1) = ((to.0.ceil() as u32).min(width), (to.1.ceil() as u32).min(height));
    let total = (SAMPLES * SAMPLES) as f32;
    for py in y0..y1 {
        for px in x0..x1 {
            let mut hits = [0u32; N];
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let (x, y) = (
                        px as f32 + (sx as f32 + 0.5) / SAMPLES as f32,
                        py as f32 + (sy as f32 + 0.5) / SAMPLES as f32,
                    );
                    if let Some(layer) = classify(x, y).and_then(|layer| hits.get_mut(layer)) {
                        *layer += 1;
                    }
                }
            }
            if hits.iter().any(|hit| *hit > 0) {
                let mut layers = colors;
                for (layer, hit) in layers.iter_mut().zip(hits) {
                    layer.1 *= hit as f32 / total;
                }
                blend(data, width, (px, py), &layers);
            }
        }
    }
}

fn ring(data: &mut [u8], width: u32, (x, y): (f32, f32), progress: f32, scale: f32) {
    let radius = (RING_START_RADIUS + RING_GROWTH * progress) * scale;
    let half = RING_THICKNESS * scale / 2.0;
    let reach = radius + half + 1.0;
    paint(
        data,
        width,
        ((x - reach, y - reach), (x + reach, y + reach)),
        |sx, sy| ((sx - x).hypot(sy - y) - radius).abs().le(&half).then_some(0),
        [(RING_COLOR, RING_ALPHA * (1.0 - progress))],
    );
}

fn arrow(data: &mut [u8], width: u32, (x, y): (f32, f32), scale: f32) {
    let points = ARROW.map(|(px, py)| (x + px * scale, y + py * scale));
    let reach = OUTLINE * scale + 1.0;
    let (min, max) = points
        .iter()
        .fold(((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)), |(min, max), p| {
            ((min.0.min(p.0), min.1.min(p.1)), (max.0.max(p.0), max.1.max(p.1)))
        });
    paint(
        data,
        width,
        ((min.0 - reach, min.1 - reach), (max.0 + reach, max.1 + reach)),
        |sx, sy| {
            let inside = inside(&points, (sx, sy));
            let edge = edge_distance(&points, (sx, sy));
            if inside && edge > OUTLINE * scale {
                Some(0)
            } else if inside || edge <= OUTLINE * scale {
                Some(1)
            } else {
                None
            }
        },
        [(WHITE, 1.0), (BLACK, 1.0)],
    );
}

fn edges(points: &[(f32, f32)]) -> impl Iterator<Item = (&(f32, f32), &(f32, f32))> {
    points.iter().zip(points.iter().cycle().skip(1))
}

fn inside(points: &[(f32, f32)], (x, y): (f32, f32)) -> bool {
    let mut odd = false;
    for (a, b) in edges(points) {
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            odd = !odd;
        }
    }
    odd
}

fn edge_distance(points: &[(f32, f32)], (x, y): (f32, f32)) -> f32 {
    let mut best = f32::MAX;
    for (a, b) in edges(points) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let along = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        best = best.min((x - (a.0 + along * dx)).hypot(y - (a.1 + along * dy)));
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_has_a_white_body_and_a_dark_outline_and_leaves_the_rest() {
        let width = 40;
        let mut data = vec![100u8; (width * width * 4) as usize];
        arrow(&mut data, width, (10.0, 5.0), 1.0);
        let pixel = |x: u32, y: u32| data[((y * width + x) * 4) as usize];
        assert_eq!(pixel(12, 10), 255);
        assert!(pixel(10, 5) < 100);
        assert_eq!(pixel(30, 30), 100);
    }

    #[test]
    fn the_ring_opens_and_fades() {
        let width = 80;
        let mut early = vec![0u8; (width * width * 4) as usize];
        let mut late = early.clone();
        ring(&mut early, width, (40.0, 40.0), 0.1, 1.0);
        ring(&mut late, width, (40.0, 40.0), 0.9, 1.0);
        let blue = |data: &[u8], x: u32| data[((40 * width + x) * 4 + 2) as usize];
        assert!(blue(&early, 48) > blue(&late, 66));
        assert!(blue(&late, 66) > 0);
        assert_eq!(blue(&early, 66), 0);
    }
}
