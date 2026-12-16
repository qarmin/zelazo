//! Lines as capsules, one per straight segment, and how much of a pixel a capsule covers: the model both renderers
//! draw a `Polyline` with, so their pixels agree.
//!
//! A pixel takes the line's width across, measured from the line's middle to the pixel's centre, with a ramp one pixel
//! wide centred on each edge: the feathering egui gives a stroke. A line narrower than a pixel is drawn one pixel wide
//! with its width as opacity. The ink a line leaves per unit of its length is then its width at any angle, where an
//! area coverage of a thin line (a hairline antialiased along its major axis in particular) leaves a diagonal lighter than a vertical one.

use zelazo_ir::{LineCap, dashes};

/// One straight piece of a line; an end that is `cut` stops square at its point, the others are round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub cut_start: bool,
    pub cut_end: bool,
}

/// How far from a capsule's middle line a line `width` wide still leaves ink.
pub fn capsule_reach(width: f32) -> f32 {
    (width / 2.0).max(0.5) + 0.5
}

impl Capsule {
    fn round(from: [f32; 2], to: [f32; 2]) -> Self {
        Self {
            from,
            to,
            cut_start: false,
            cut_end: false,
        }
    }

    /// The coverage of the pixel whose centre is `point` by this piece of a line `width` wide, from 0 to 1. A cut end
    /// covers the share of the pixel's span along the line that lies before it. The GPU's shader computes the same.
    pub fn coverage(&self, width: f32, [x, y]: [f32; 2]) -> f32 {
        let [ax, ay] = self.from;
        let (abx, aby) = (self.to[0] - ax, self.to[1] - ay);
        let length_squared = abx * abx + aby * aby;
        let (mut along, mut ends) = (0.0, 1.0);
        if length_squared > 0.0 {
            let raw = ((x - ax) * abx + (y - ay) * aby) / length_squared;
            let length = length_squared.sqrt();
            let (mut low, mut high) = (0.0, 1.0);
            let (mut span_start, mut span_end) = (raw * length - 0.5, raw * length + 0.5);
            if self.cut_start {
                low = -1.0e6;
                span_start = span_start.max(0.0);
            }
            if self.cut_end {
                high = 1.0e6;
                span_end = span_end.min(length);
            }
            ends = (span_end - span_start).clamp(0.0, 1.0);
            along = raw.clamp(low, high);
        }
        let (dx, dy) = (x - (ax + abx * along), y - (ay + aby * along));
        let distance = dx.hypot(dy);
        (capsule_reach(width) - distance).clamp(0.0, 1.0) * width.min(1.0) * ends
    }
}

/// The capsules of the line through `points`, `width` wide: one per segment, one point is a dot. Joints are covered
/// by the round ends of both segments. A dashed line is the pieces its pattern leaves; with `LineCap::Butt` the first
/// and last segment of each piece are cut square at the piece's ends.
pub fn capsules(
    (points, closed): (&[[f32; 2]], bool),
    (width, cap, dash): (f32, LineCap, Option<[f32; 2]>),
    mut push: impl FnMut(Capsule),
) {
    if width <= 0.0 {
        return;
    }
    let half = width / 2.0;
    let butt = cap == LineCap::Butt;
    let mut open = |piece: &[[f32; 2]]| {
        let trimmed;
        let piece = if butt {
            trimmed = without_joints_at_the_ends(piece, half);
            &trimmed[..]
        } else {
            piece
        };
        let last = piece.len().saturating_sub(2);
        for (index, pair) in piece.windows(2).enumerate() {
            if let [from, to] = pair {
                push(Capsule {
                    from: *from,
                    to: *to,
                    cut_start: butt && index == 0,
                    cut_end: butt && index == last,
                });
            }
        }
    };
    match (points, dash) {
        ([], _) => {}
        ([only], _) => push(Capsule::round(*only, *only)),
        (_, Some(pattern)) => {
            for piece in dashes(points, closed, pattern) {
                open(&piece);
            }
        }
        (_, None) if closed && points.len() > 2 => {
            for pair in points.windows(2) {
                if let [from, to] = pair {
                    push(Capsule::round(*from, *to));
                }
            }
            if let (Some(last), Some(first)) = (points.last(), points.first()) {
                push(Capsule::round(*last, *first));
            }
        }
        (_, None) => open(points),
    }
}

/// [`capsules`] of every stroke of a line whose pen is lifted at `breaks` (`zelazo_ir::strokes`); each stroke has its
/// own caps, dashes and closing segment.
pub fn line_capsules(
    (points, breaks, closed): (&[[f32; 2]], &[u32], bool),
    stroke: (f32, LineCap, Option<[f32; 2]>),
    mut push: impl FnMut(Capsule),
) {
    for points in zelazo_ir::strokes(points, breaks) {
        capsules((points, closed), stroke, &mut push);
    }
}

/// The cosine of the largest turn that still counts as going straight on: 30 degrees.
const STRAIGHT: f32 = 0.866;

/// A joint is covered by the round ends of its two segments, which reach half the width around it: where the line
/// goes almost straight on through a joint nearer than that to an end cut square, they would paint past the cut.
/// Such joints are left out, which moves the line by less than it bends there. At a sharp turn the round join really
/// is there.
fn without_joints_at_the_ends(piece: &[[f32; 2]], half: f32) -> Vec<[f32; 2]> {
    let mut kept = piece.to_vec();
    for _ in 0..2 {
        while let [end, joint, next, ..] = kept[..] {
            let (to, on) = (
                [joint[0] - end[0], joint[1] - end[1]],
                [next[0] - joint[0], next[1] - joint[1]],
            );
            let (near, far) = (to[0].hypot(to[1]), on[0].hypot(on[1]));
            let straight = to[0] * on[0] + to[1] * on[1] >= STRAIGHT * near * far;
            if near >= half || !straight {
                break;
            }
            kept.remove(1);
        }
        kept.reverse();
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ink of a line `width` wide from `from` to `to` on a grid of pixels, summed.
    fn ink(from: [f32; 2], to: [f32; 2], width: f32) -> f32 {
        let capsule = Capsule {
            from,
            to,
            cut_start: true,
            cut_end: true,
        };
        (0..200)
            .flat_map(|y| (0..200).map(move |x| [x as f32 + 0.5, y as f32 + 0.5]))
            .map(|point| capsule.coverage(width, point))
            .sum()
    }

    #[test]
    fn a_line_leaves_its_width_in_ink_per_unit_of_length_at_any_angle() {
        for width in [0.5, 1.0, 1.5, 2.0, 3.0] {
            for degrees in [0.0_f32, 10.0, 30.0, 45.0, 60.0, 90.0] {
                let (sin, cos) = degrees.to_radians().sin_cos();
                let from = [100.3 - 60.0 * cos, 100.6 - 60.0 * sin];
                let to = [100.3 + 60.0 * cos, 100.6 + 60.0 * sin];
                let ink = ink(from, to, width);
                let expected = 120.0 * width;
                // The ramp is sampled at pixel centres, so a line gains or loses a little by where it lies.
                assert!(
                    (ink - expected).abs() < expected * 0.05,
                    "width {width} at {degrees} degrees: {ink} instead of {expected}"
                );
            }
        }
    }

    #[test]
    fn a_thin_line_keeps_its_middle_at_its_width_as_opacity_and_a_wide_one_is_solid() {
        let line = |width| Capsule::round([0.0, 10.5], [50.0, 10.5]).coverage(width, [20.5, 10.5]);
        assert!((line(0.5) - 0.5).abs() < 1e-6);
        assert!((line(1.0) - 1.0).abs() < 1e-6);
        let edge = Capsule::round([0.0, 10.0], [50.0, 10.0]);
        assert!(
            (edge.coverage(1.0, [20.5, 10.5]) - 0.5).abs() < 1e-6,
            "a pixel line between two rows"
        );
        assert!((edge.coverage(2.0, [20.5, 10.5]) - 1.0).abs() < 1e-6);
        assert!((edge.coverage(2.0, [20.5, 11.5]) - 0.0).abs() < 1e-6);
    }

    #[test]
    fn butt_pieces_of_a_dashed_line_are_cut_and_a_point_is_a_dot() {
        let mut pieces = Vec::new();
        capsules(
            (&[[0.0, 0.0], [20.0, 0.0]], false),
            (1.0, LineCap::Butt, Some([3.0, 3.0])),
            |capsule| pieces.push(capsule),
        );
        assert_eq!(pieces.len(), 4);
        assert!(pieces.iter().all(|piece| piece.cut_start && piece.cut_end));
        let mut dot = Vec::new();
        capsules((&[[5.0, 5.0]], false), (4.0, LineCap::Round, None), |capsule| {
            dot.push(capsule);
        });
        assert_eq!(dot, vec![Capsule::round([5.0, 5.0], [5.0, 5.0])]);
    }

    #[test]
    fn a_lifted_pen_gives_every_stroke_its_own_ends_and_no_segment_between_them() {
        let points = [[0.0, 0.0], [10.0, 0.0], [20.0, 20.0], [30.0, 20.0]];
        let mut drawn = Vec::new();
        line_capsules((&points, &[2], false), (2.0, LineCap::Round, None), |capsule| {
            drawn.push(capsule);
        });
        let from_to: Vec<_> = drawn.iter().map(|capsule| (capsule.from, capsule.to)).collect();
        assert_eq!(
            from_to,
            [([0.0, 0.0], [10.0, 0.0]), ([20.0, 20.0], [30.0, 20.0])],
            "nothing joins [10, 0] to [20, 20]"
        );
        let mut butt = Vec::new();
        line_capsules((&points, &[2], false), (2.0, LineCap::Butt, None), |capsule| {
            butt.push(capsule);
        });
        assert!(
            butt.iter().all(|capsule| capsule.cut_start && capsule.cut_end),
            "each stroke is cut at both ends"
        );
    }
}
