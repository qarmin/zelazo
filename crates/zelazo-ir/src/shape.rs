use std::num::{NonZeroU16, NonZeroU32};

use serde::{Deserialize, Serialize};

use crate::style::Token;

/// How a line ends, and how each dash of a dashed one does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineCap {
    /// Half a circle past the end point.
    #[default]
    Round,
    /// Cut square at the end point.
    Butt,
}

impl LineCap {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands over a reference"
    )]
    pub fn is_round(&self) -> bool {
        *self == Self::Round
    }
}

/// What the numbers of a [`Polyline`]'s points measure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointsIn {
    /// Units from the node's top left corner; the line's natural size holds them.
    #[default]
    Units,
    /// Fractions of the node's box, (1, 1) its bottom right corner: the line follows the box as layout sizes it (a
    /// mark over a camera picture at any size or zoom) and has no natural size of its own. Width and dashes stay in
    /// units.
    Box,
}

impl PointsIn {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands over a reference"
    )]
    pub fn is_units(&self) -> bool {
        *self == Self::Units
    }
}

/// Points in the node's own coordinates (0,0 is its top left corner), joined by straight lines `width` wide with
/// round joins; one point is a dot. `closed` also joins the last point to the first.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Polyline {
    pub points: Vec<[f32; 2]>,
    pub width: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    #[serde(default, skip_serializing_if = "LineCap::is_round")]
    pub cap: LineCap,
    /// Lengths of a dash and of the gap after it, measured along the line from its first point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<[f32; 2]>,
    /// Turns the line about the center of the node's box on the clock, without a view built again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spin: Option<Spin>,
    #[serde(default, skip_serializing_if = "PointsIn::is_units")]
    pub points_in: PointsIn,
    /// Indices into `points` where the pen is lifted and a new stroke starts, ascending: the strokes of one line
    /// (a check mark) share its color and width, and each has its own caps and dashes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<u32>,
}

/// The strokes of `points` cut at `breaks`; an index that is not past the previous one or not inside the points
/// starts nothing, so a bad list still yields every point once.
pub fn strokes<'a, T>(points: &'a [T], breaks: &'a [u32]) -> impl Iterator<Item = &'a [T]> + 'a {
    let mut start = 0;
    let mut cuts = breaks.iter().map(|&at| at as usize).chain([points.len()]);
    std::iter::from_fn(move || {
        loop {
            let end = cuts.next()?.min(points.len());
            if let Some(stroke) = points.get(start..end).filter(|stroke| !stroke.is_empty()) {
                start = end;
                return Some(stroke);
            }
        }
    })
}

/// A whole turn clockwise every `turn_ms`, in `steps` jumps a turn: a frame is drawn only when the line moves to
/// the next step, so the steps set the frame rate (30 steps of a one second turn are 30 frames a second). Every
/// spin counts its turns from the start of the clock, so two lines with the same spin turn together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spin {
    pub turn_ms: NonZeroU32,
    pub steps: NonZeroU16,
    /// Not a turn but a pass: the line moves from outside the left edge of the node's box to outside its right edge
    /// in `turn_ms` (the sliding segment of an indeterminate bar), the angle of a step being its fraction of 360.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slide: bool,
}

impl Spin {
    /// A turn every `turn_ms` in `steps` jumps; a zero counts as one.
    pub const fn new(turn_ms: u32, steps: u16) -> Self {
        Self {
            turn_ms: match NonZeroU32::new(turn_ms) {
                Some(turn_ms) => turn_ms,
                None => NonZeroU32::MIN,
            },
            steps: match NonZeroU16::new(steps) {
                Some(steps) => steps,
                None => NonZeroU16::MIN,
            },
            slide: false,
        }
    }

    /// A pass along the node's box every `turn_ms` in `steps` jumps; see [`Spin::slide`].
    pub const fn sliding(turn_ms: u32, steps: u16) -> Self {
        let spin = Self::new(turn_ms, steps);
        Self { slide: true, ..spin }
    }

    /// The angle in degrees at `now_ms`, and when the next step starts.
    pub fn at(self, now_ms: u64) -> (f32, u64) {
        let (turn, steps) = (u64::from(self.turn_ms.get()), u64::from(self.steps.get()));
        let into = now_ms % turn;
        let step = into * steps / turn;
        // The first millisecond of step `n` is the smallest one with `ms * steps / turn >= n`.
        let next = ((step + 1) * turn).div_ceil(steps);
        let angle = step as f32 * 360.0 / steps as f32;
        (angle, now_ms - into + next)
    }
}

impl Polyline {
    pub fn new(points: Vec<[f32; 2]>, width: f32) -> Self {
        Self {
            points,
            width,
            ..Self::default()
        }
    }

    /// Several strokes with the pen lifted between them, as one line: a check mark is one node, not one per stroke.
    pub fn strokes(strokes: impl IntoIterator<Item = Vec<[f32; 2]>>, width: f32) -> Self {
        let mut points = Vec::new();
        let mut breaks = Vec::new();
        for stroke in strokes {
            if !points.is_empty() {
                breaks.push(points.len() as u32);
            }
            points.extend(stroke);
        }
        Self {
            breaks,
            ..Self::new(points, width)
        }
    }

    /// Part of a circle, or all of it: see [`arc_points`] for the angles. A whole circle is closed.
    pub fn arc(center: [f32; 2], radius: f32, start: f32, sweep: f32, width: f32) -> Self {
        Self {
            closed: sweep.abs() >= 360.0,
            ..Self::new(arc_points(center, radius, start, sweep), width)
        }
    }

    #[must_use]
    pub fn closed(mut self) -> Self {
        self.closed = true;
        self
    }

    /// Dashes `dash` long with gaps of `gap` between them, counted from the first point.
    #[must_use]
    pub fn dashed(mut self, dash: f32, gap: f32) -> Self {
        self.dash = Some([dash, gap]);
        self
    }

    /// Ends (and the ends of dashes) cut square instead of rounded.
    #[must_use]
    pub fn butt(mut self) -> Self {
        self.cap = LineCap::Butt;
        self
    }

    /// Points as fractions of the node's box, see [`PointsIn::Box`].
    #[must_use]
    pub fn in_box(mut self) -> Self {
        self.points_in = PointsIn::Box;
        self
    }

    /// Where the points land in a box at `origin` of `size`.
    pub fn placed(&self, origin: [f32; 2], size: [f32; 2]) -> Vec<[f32; 2]> {
        let scale = match self.points_in {
            PointsIn::Units => [1.0, 1.0],
            PointsIn::Box => size,
        };
        self.points
            .iter()
            .map(|[x, y]| [origin[0] + x * scale[0], origin[1] + y * scale[1]])
            .collect()
    }

    /// Turning about the center of the node's box, or sliding across it, see [`Spin`].
    #[must_use]
    pub fn spinning(mut self, spin: Spin) -> Self {
        self.spin = Some(spin);
        self
    }

    pub fn is_finite(&self) -> bool {
        self.width.is_finite()
            && self.points.iter().flatten().all(|value| value.is_finite())
            && self.dash.iter().flatten().all(|value| value.is_finite())
    }

    /// The smallest box from the origin that holds every point with the line's width: its natural size, none for
    /// points in fractions of the box.
    pub fn extent(&self) -> (f32, f32) {
        if self.points_in == PointsIn::Box {
            return (0.0, 0.0);
        }
        let half = self.width.max(0.0) / 2.0;
        strokes(&self.points, &self.breaks).fold((0.0_f32, 0.0_f32), |extent, stroke| {
            let last = stroke.len() - 1;
            stroke
                .iter()
                .enumerate()
                .fold(extent, |(width, height), (at, &[x, y])| {
                    let next = match at {
                        0 => stroke.get(1),
                        _ if at == last => stroke.get(last - 1),
                        _ => None,
                    };
                    // An end cut square reaches past its point only across the line, not along it.
                    let (over_x, over_y) = match next {
                        Some(next) if self.cap == LineCap::Butt && !self.closed => across([x, y], *next, half),
                        _ => (half, half),
                    };
                    (width.max(x + over_x), height.max(y + over_y))
                })
        })
    }
}

/// How far a line `2 * half` wide from `from` to `to` reaches to the right of and below a square end at `from`.
fn across(from: [f32; 2], to: [f32; 2], half: f32) -> (f32, f32) {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let length = dx.hypot(dy);
    if length > 0.0 {
        (half * dy.abs() / length, half * dx.abs() / length)
    } else {
        (half, half)
    }
}

/// Equal when every number has the same bits: what tells the scene diff that nothing moved.
impl PartialEq for Polyline {
    fn eq(&self, other: &Self) -> bool {
        self.width.to_bits() == other.width.to_bits()
            && self.closed == other.closed
            && self.cap == other.cap
            && self.dash.map(|dash| dash.map(f32::to_bits)) == other.dash.map(|dash| dash.map(f32::to_bits))
            && self.spin == other.spin
            && self.points_in == other.points_in
            && self.breaks == other.breaks
            && self.points.len() == other.points.len()
            && self
                .points
                .iter()
                .zip(&other.points)
                .all(|(a, b)| a[0].to_bits() == b[0].to_bits() && a[1].to_bits() == b[1].to_bits())
    }
}

/// Points along a circle around `center`, from `start` degrees through `sweep` degrees, both clockwise from the
/// positive x axis (as the screen turns: 90 is down). Close enough together that the straight lines between them
/// stay within a tenth of a pixel of the circle; a sweep of 360 or more gives the whole circle, to be `closed`.
pub fn arc_points(center: [f32; 2], radius: f32, start: f32, sweep: f32) -> Vec<[f32; 2]> {
    let radius = radius.max(0.0);
    let whole = sweep.abs() >= 360.0;
    let sweep = sweep.clamp(-360.0, 360.0).to_radians();
    // The sagitta of a chord spanning `step` radians is r * (1 - cos(step / 2)).
    let step = 2.0 * (1.0 - 0.1 / radius.max(0.1)).clamp(-1.0, 1.0).acos();
    let pieces = ((sweep.abs() / step.max(1e-3)).ceil() as usize).clamp(1, 2048);
    let count = if whole { pieces } else { pieces + 1 };
    (0..count)
        .map(|index| {
            let angle = start.to_radians() + sweep * index as f32 / pieces as f32;
            [center[0] + radius * angle.cos(), center[1] + radius * angle.sin()]
        })
        .collect()
}

/// The pieces of the line through `points` that a dash pattern leaves: `dash` long, `gap` apart, counted from the
/// first point and going around corners. A pattern that cannot be drawn (no dash, or not finite) leaves the line whole.
pub fn dashes(points: &[[f32; 2]], closed: bool, [dash, gap]: [f32; 2]) -> Vec<Vec<[f32; 2]>> {
    let mut path = points.to_vec();
    if closed && let Some(first) = points.first() {
        path.push(*first);
    }
    if !(dash > 0.0 && gap > 0.0 && dash.is_finite() && gap.is_finite()) || path.len() < 2 {
        return vec![path];
    }
    let mut pieces = Vec::new();
    let mut piece: Vec<[f32; 2]> = path.first().copied().into_iter().collect();
    let (mut drawing, mut left) = (true, dash);
    for pair in path.windows(2) {
        let &[from, to] = pair else {
            continue;
        };
        let length = (to[0] - from[0]).hypot(to[1] - from[1]);
        let mut at = 0.0;
        loop {
            if length - at <= left {
                break;
            }
            at += left;
            let point = [
                from[0] + (to[0] - from[0]) * at / length,
                from[1] + (to[1] - from[1]) * at / length,
            ];
            if drawing {
                piece.push(point);
                pieces.push(std::mem::take(&mut piece));
            } else {
                piece = vec![point];
            }
            drawing = !drawing;
            left = if drawing { dash } else { gap };
        }
        left -= length - at;
        if drawing {
            piece.push(to);
        }
    }
    if drawing && piece.len() > 1 {
        pieces.push(piece);
    }
    pieces
}

/// How a gradient's colors run across the box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradientShape {
    /// Along a line through the centre at the gradient's angle.
    #[default]
    Linear,
    /// From the centre (`from`) out to the farthest corners (`to`).
    Radial,
    /// Around the centre clockwise, starting at the gradient's angle (CSS `conic-gradient`, but 0 points right): a
    /// color wheel, the dial of a gauge.
    Conic,
}

/// Colors and the direction between them: left to right, or top to bottom when `vertical`, or along `angle`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "GradientRepr", into = "GradientRepr")]
pub struct Gradient {
    pub from: Token,
    pub to: Token,
    pub vertical: bool,
    /// Colors between `from` and `to`, all of them evenly spaced.
    pub via: Vec<Token>,
    /// Degrees clockwise from left to right (90 is top to bottom); takes the place of `vertical`.
    pub angle: Option<f32>,
    pub shape: GradientShape,
}

/// A gradient as the IR writes it: `radial` came first, `conic` later, so both stay optional flags.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GradientRepr {
    from: Token,
    to: Token,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    vertical: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    via: Vec<Token>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    angle: Option<f32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    radial: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    conic: bool,
}

impl From<GradientRepr> for Gradient {
    fn from(repr: GradientRepr) -> Self {
        let shape = match (repr.radial, repr.conic) {
            (true, _) => GradientShape::Radial,
            (false, true) => GradientShape::Conic,
            (false, false) => GradientShape::Linear,
        };
        Self {
            from: repr.from,
            to: repr.to,
            vertical: repr.vertical,
            via: repr.via,
            angle: repr.angle,
            shape,
        }
    }
}

impl From<Gradient> for GradientRepr {
    fn from(gradient: Gradient) -> Self {
        Self {
            from: gradient.from,
            to: gradient.to,
            vertical: gradient.vertical,
            via: gradient.via,
            angle: gradient.angle,
            radial: gradient.shape == GradientShape::Radial,
            conic: gradient.shape == GradientShape::Conic,
        }
    }
}

impl Gradient {
    pub fn angle_degrees(&self) -> f32 {
        self.angle.unwrap_or(if self.vertical { 90.0 } else { 0.0 })
    }
}

/// Equal when the angle has the same bits, as for [`Polyline`].
impl PartialEq for Gradient {
    fn eq(&self, other: &Self) -> bool {
        self.from == other.from
            && self.to == other.to
            && self.vertical == other.vertical
            && self.via == other.via
            && self.angle.map(f32::to_bits) == other.angle.map(f32::to_bits)
            && self.shape == other.shape
    }
}

impl Eq for Gradient {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arc_starts_and_ends_on_its_angles_and_stays_on_the_circle() {
        let quarter = arc_points([10.0, 10.0], 8.0, 0.0, 90.0);
        let (first, last) = (quarter[0], quarter[quarter.len() - 1]);
        assert!((first[0] - 18.0).abs() < 1e-4 && (first[1] - 10.0).abs() < 1e-4);
        assert!((last[0] - 10.0).abs() < 1e-4 && (last[1] - 18.0).abs() < 1e-4);
        for pair in quarter.windows(2) {
            let middle = [
                f32::midpoint(pair[0][0], pair[1][0]),
                f32::midpoint(pair[0][1], pair[1][1]),
            ];
            let off = 8.0 - (middle[0] - 10.0).hypot(middle[1] - 10.0);
            assert!((0.0..=0.1001).contains(&off), "{off}");
        }
        let circle = arc_points([0.0, 0.0], 100.0, 0.0, 360.0);
        let gap = (circle[0][0] - circle[circle.len() - 1][0]).hypot(circle[0][1] - circle[circle.len() - 1][1]);
        assert!(circle.len() > 60 && gap > 1.0, "the last point is not the first again");
        assert_eq!(arc_points([1.0, 2.0], 0.0, 0.0, 90.0).len(), 2);
    }

    #[test]
    fn a_square_end_takes_no_room_past_its_point() {
        let down = |cap| Polyline {
            cap,
            ..Polyline::new(vec![[5.0, 0.0], [5.0, 26.0]], 2.0)
        };
        assert_eq!(down(LineCap::Butt).extent(), (6.0, 26.0));
        assert_eq!(down(LineCap::Round).extent(), (6.0, 27.0));
        let corner = Polyline::new(vec![[0.0, 0.0], [8.0, 0.0], [8.0, 9.0]], 2.0).butt();
        assert_eq!(corner.extent(), (9.0, 9.0), "the corner keeps its round join");
        assert_eq!(Polyline::new(vec![[3.0, 3.0]], 2.0).butt().extent(), (4.0, 4.0));
    }

    #[test]
    fn dashes_are_counted_along_the_line_and_around_corners() {
        let straight = dashes(&[[0.0, 0.0], [10.0, 0.0]], false, [3.0, 2.0]);
        assert_eq!(
            straight,
            vec![vec![[0.0, 0.0], [3.0, 0.0]], vec![[5.0, 0.0], [8.0, 0.0]]]
        );
        let corner = dashes(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]], false, [6.0, 1.0]);
        assert_eq!(
            corner,
            vec![vec![[0.0, 0.0], [4.0, 0.0], [4.0, 2.0]], vec![[4.0, 3.0], [4.0, 4.0]]]
        );
        let closed = dashes(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]], true, [100.0, 1.0]);
        assert_eq!(closed, vec![vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 0.0]]]);
        let whole = dashes(&[[0.0, 0.0], [4.0, 0.0]], false, [0.0, 1.0]);
        assert_eq!(whole, vec![vec![[0.0, 0.0], [4.0, 0.0]]]);
    }

    #[test]
    fn strokes_are_cut_at_the_breaks_and_a_bad_list_still_gives_every_point_once() {
        let points = [1, 2, 3, 4, 5];
        let cut = |breaks: &[u32]| strokes(&points, breaks).map(<[i32]>::to_vec).collect::<Vec<_>>();
        assert_eq!(cut(&[]), [vec![1, 2, 3, 4, 5]]);
        assert_eq!(cut(&[2]), [vec![1, 2], vec![3, 4, 5]]);
        assert_eq!(
            cut(&[2, 2, 0, 9]),
            [vec![1, 2], vec![3, 4, 5]],
            "repeated, zero and past the end"
        );
        let line = Polyline::strokes([vec![[0.0, 0.0], [1.0, 1.0]], vec![[2.0, 2.0], [3.0, 3.0]]], 1.0);
        assert_eq!((line.points.len(), line.breaks.as_slice()), (4, [2].as_slice()));
        assert_ne!(
            line,
            Polyline::new(line.points.clone(), 1.0),
            "the break is part of the line"
        );
    }
}
