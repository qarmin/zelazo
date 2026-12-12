use std::mem::discriminant;

use zelazo_layout::Rect;

use crate::op::Command;

/// Most changed commands moved by the same whole pixels, as rows of a scrolled list do: a renderer that keeps the
/// last frame may move its pixels within `area`, where those commands are drawn now and were drawn before the move,
/// and paint only what that cannot give.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scroll {
    pub area: Rect,
    pub dx: i32,
    pub dy: i32,
}

/// Fewer moved commands than this are not worth moving pixels for.
const LEAST_MOVED: usize = 4;
const MOST_CANDIDATES: usize = 4;

#[derive(Clone, Copy, Debug)]
struct Candidate {
    by: (i32, i32),
    count: usize,
    before: Rect,
    after: Rect,
}

#[derive(Debug, Default)]
pub(crate) struct Votes(Vec<Candidate>);

impl Votes {
    pub(crate) fn note(&mut self, before: &Command, after: &Command) {
        let Some(by) = moved_by_whole_pixels(before, after) else {
            return;
        };
        let (Some(was), Some(is)) = (before.bounds(), after.bounds()) else {
            return;
        };
        if let Some(candidate) = self.0.iter_mut().find(|candidate| candidate.by == by) {
            candidate.count += 1;
            candidate.before = bounding(candidate.before, was);
            candidate.after = bounding(candidate.after, is);
        } else if self.0.len() < MOST_CANDIDATES {
            self.0.push(Candidate {
                by,
                count: 1,
                before: was,
                after: is,
            });
        }
    }

    pub(crate) fn winner(&self) -> Option<Scroll> {
        let best = self.0.iter().max_by_key(|candidate| candidate.count)?;
        let (dx, dy) = best.by;
        let area = best.after.intersect(best.before.translated(dx as f32, dy as f32))?;
        (best.count >= LEAST_MOVED).then_some(Scroll { area, dx, dy })
    }
}

#[expect(
    clippy::float_cmp,
    reason = "a move by exactly whole pixels and boxes of exactly one size are looked for"
)]
fn moved_by_whole_pixels(before: &Command, after: &Command) -> Option<(i32, i32)> {
    if discriminant(&before.op) != discriminant(&after.op) {
        return None;
    }
    let (from, to) = (before.op.rect(), after.op.rect());
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let whole = |value: f32| value.fract() == 0.0 && value.abs() < 65_536.0;
    let sized_alike = from.width == to.width && from.height == to.height;
    (sized_alike && whole(dx) && whole(dy) && (dx != 0.0 || dy != 0.0)).then_some((dx as i32, dy as i32))
}

fn bounding(a: Rect, b: Rect) -> Rect {
    let (left, top) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(
        left,
        top,
        a.right().max(b.right()) - left,
        a.bottom().max(b.bottom()) - top,
    )
}
