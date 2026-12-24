//! A filled polygon parted into triangles for the shader: each pixel is drawn by one of them, which has to know the edges
//! of the polygon that cross the pixel, also those of its neighbours.

use std::f32::consts::TAU;

use rustc_hash::FxHashMap;

/// One piece of a polygon; `outline[i]` says whether the edge from corner `i` to the next is the polygon's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Triangle {
    pub corners: [[f32; 2]; 3],
    pub outline: [bool; 3],
    /// The polygon's own two edges at each corner, as `turn` packs them.
    pub turns: [f32; 3],
    /// How far from each corner those two edges are all there is of the outline, in steps of `REACH_STEP`, packed.
    pub reach: f32,
}

/// The directions an edge can have in `turn`, two of which fill the whole numbers of an `f32`; the shaders have it too.
const DIRECTIONS: f32 = 4096.0;
/// Reaches are told in eighths of a pixel, three of which fill the whole numbers of an `f32`: up to 16 pixels, where a
/// packed direction is still right to a hundredth of a pixel.
const REACHES: f32 = 128.0;
const REACH_STEP: f32 = 0.125;
/// Two triangles at a corner must agree on whose a pixel is that both edges cross, also where the reach is shorter.
const LEAST_REACH: f32 = 1.5;
/// An outline no further than this from the line of an edge goes on as the edge does, as the steps of a drawn arc.
const STRAIGHT: f32 = 0.08;
/// Half the diagonal of a pixel.
const PIXEL_RADIUS: f32 = 0.71;
/// A corner further than this from the diagonal opposite to it does not reach the pixels behind that diagonal.
const CLEAR_OF_DIAGONAL: f32 = 3.0;

fn cross(o: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

fn inside(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0
}

/// The directions from `corner` to the points before and after it in one whole number.
fn turn(before: [f32; 2], corner: [f32; 2], after: [f32; 2]) -> f32 {
    let direction = |to: [f32; 2]| {
        let angle = (to[1] - corner[1]).atan2(to[0] - corner[0]);
        (angle / TAU * DIRECTIONS).round().rem_euclid(DIRECTIONS)
    };
    direction(before) * DIRECTIONS + direction(after)
}

fn distance_to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let length_squared = ab[0] * ab[0] + ab[1] * ab[1];
    let along = ((ap[0] * ab[0] + ap[1] * ab[1]) / length_squared.max(1e-12)).clamp(0.0, 1.0);
    (ap[0] - ab[0] * along).hypot(ap[1] - ab[1] * along)
}

/// The edges of an outline, to find those near a point without looking at each of them.
struct Edges<'a> {
    outline: &'a [[f32; 2]],
    long: Vec<usize>,
    /// Those not longer than `SHORT`, by the smallest `x` of each.
    short: Vec<(f32, usize)>,
}

impl<'a> Edges<'a> {
    const SHORT: f32 = 32.0;

    fn new(outline: &'a [[f32; 2]]) -> Self {
        let mut edges = Self {
            outline,
            long: Vec::new(),
            short: Vec::with_capacity(outline.len()),
        };
        for edge in 0..outline.len() {
            let (a, b) = edges.ends(edge);
            if (a[0] - b[0]).abs() > Self::SHORT {
                edges.long.push(edge);
            } else {
                edges.short.push((a[0].min(b[0]), edge));
            }
        }
        edges.short.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        edges
    }

    fn ends(&self, edge: usize) -> ([f32; 2], [f32; 2]) {
        let end = |at: usize| self.outline.get(at % self.outline.len()).copied().unwrap_or_default();
        (end(edge), end(edge + 1))
    }

    /// How far the centre of a pixel may be from `corner` and still meet no other outline than the two edges there, or one
    /// that goes on nearly as they do; in whole steps.
    fn reach(&self, corner: usize) -> f32 {
        let limit = REACHES * REACH_STEP;
        let (n, (at, _)) = (self.outline.len(), self.ends(corner));
        let (onward, edges_onward) = self.straight(corner, 1);
        let (back, edges_back) = self.straight(corner, n - 1);
        let from = self
            .short
            .partition_point(|(left, _)| *left < at[0] - limit - Self::SHORT);
        let near = self
            .short
            .iter()
            .skip(from)
            .take_while(|(left, _)| *left <= at[0] + limit);
        let nearest = near
            .map(|(_, edge)| *edge)
            .chain(self.long.iter().copied())
            .filter(|edge| (edges_onward..n.saturating_sub(edges_back)).contains(&((edge + n - corner) % n)))
            .map(|edge| self.ends(edge))
            .filter(|(a, b)| a[1].min(b[1]) - at[1] < limit && at[1] - a[1].max(b[1]) < limit)
            .map(|(a, b)| distance_to_segment(at, a, b))
            .fold(onward.min(back), f32::min);
        ((nearest - PIXEL_RADIUS).max(LEAST_REACH) / REACH_STEP)
            .floor()
            .min(REACHES - 1.0)
    }

    /// How far from `corner` the outline leaves the line of its edge there, going on by `step` corners at a time, and how
    /// many edges it takes until then.
    fn straight(&self, corner: usize, step: usize) -> (f32, usize) {
        let limit = REACHES * REACH_STEP;
        let n = self.outline.len();
        let point = |count: usize| self.ends(corner + count * step).0;
        let at = point(0);
        let mut last = point(1);
        let length = distance_to_segment(at, last, last).max(1e-6);
        let along = [(last[0] - at[0]) / length, (last[1] - at[1]) / length];
        let ahead = |p: [f32; 2]| (p[0] - at[0]) * along[0] + (p[1] - at[1]) * along[1];
        let beside = |p: [f32; 2]| ((p[1] - at[1]) * along[0] - (p[0] - at[0]) * along[1]).abs();
        for edges in 1..n - 1 {
            if ahead(last) >= limit {
                return (limit, edges);
            }
            let next = point(edges + 1);
            if beside(next) > STRAIGHT || ahead(next) <= ahead(last) {
                let part = ((STRAIGHT - beside(last)) / (beside(next) - beside(last)).max(1e-6)).clamp(0.0, 1.0);
                let part = if ahead(next) <= ahead(last) { 0.0 } else { part };
                let left_at = [
                    last[0] + (next[0] - last[0]) * part,
                    last[1] + (next[1] - last[1]) * part,
                ];
                return (distance_to_segment(at, left_at, next), edges + 1);
            }
            last = next;
        }
        (limit, n)
    }
}

/// Ear clipping of a simple polygon (one that does not cross itself), in either winding, then `clear_corners`. Repeated
/// points are dropped; a polygon with no ear left (it crossed itself) stops there rather than looping.
pub(crate) fn triangulate(points: &[[f32; 2]]) -> Vec<Triangle> {
    let mut points = points.to_vec();
    points.dedup();
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    if points.len() < 3 {
        return Vec::new();
    }
    let area: f32 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum();
    // Counter-clockwise in the maths sense, so an ear's corner turns left.
    if area < 0.0 {
        points.reverse();
    }
    let ring: Vec<Corner> = (0..)
        .zip(&points)
        .map(|(index, &point)| Corner {
            index,
            point,
            outline_after: true,
        })
        .collect();
    let turns: Vec<f32> = (0..ring.len())
        .filter_map(|corner| around(&ring, corner))
        .map(|(before, corner, after)| turn(before.point, corner.point, after.point))
        .collect();
    let edges = Edges::new(&points);
    let reaches: Vec<f32> = (0..points.len()).map(|corner| edges.reach(corner)).collect();
    let mut pieces = clip_ears(ring);
    clear_corners(&mut pieces);
    let of = |values: &[f32], corner: Corner| values.get(corner.index).copied().unwrap_or_default();
    pieces
        .into_iter()
        .map(|piece| Triangle {
            corners: piece.map(|corner| corner.point),
            outline: piece.map(|corner| corner.outline_after),
            turns: piece.map(|corner| of(&turns, corner)),
            reach: piece
                .into_iter()
                .fold(0.0, |packed, corner| packed * REACHES + of(&reaches, corner)),
        })
        .collect()
}

/// A corner of the polygon, and whether the edge from it to the next one of its ring or piece is the polygon's own (not a
/// cut diagonal).
#[derive(Clone, Copy)]
struct Corner {
    index: usize,
    point: [f32; 2],
    outline_after: bool,
}

impl Corner {
    fn cut_after(self) -> Self {
        Self {
            outline_after: false,
            ..self
        }
    }
}

type Piece = [Corner; 3];

fn clip_ears(mut ring: Vec<Corner>) -> Vec<Piece> {
    let mut pieces = Vec::with_capacity(ring.len() - 2);
    // A sharp corner is cut off whole, before anything else can part its two edges between triangles: a pixel can have both
    // out of the reach of the corner.
    let mut corner = 0;
    while corner < ring.len() && ring.len() > 3 {
        if is_sharp(&ring, corner) && is_ear(&ring, corner) {
            pieces.extend(cut(&mut ring, corner));
        }
        corner += 1;
    }
    // Ears cluster: searching from where the last one was cut keeps a long area chart near O(n^2), not O(n^3).
    let mut start = 0;
    while ring.len() > 3 {
        let m = ring.len();
        let Some(ear) = (0..m)
            .map(|offset| (start + offset) % m)
            .find(|&corner| is_ear(&ring, corner))
        else {
            break;
        };
        pieces.extend(cut(&mut ring, ear));
        start = ear.saturating_sub(1);
    }
    if let [p, c, q] = ring[..]
        && cross(p.point, c.point, q.point) != 0.0
    {
        pieces.push([p, c, q]);
    }
    pieces
}

fn around(ring: &[Corner], i: usize) -> Option<(Corner, Corner, Corner)> {
    let n = ring.len();
    Some((*ring.get((i + n - 1) % n)?, *ring.get(i)?, *ring.get((i + 1) % n)?))
}

/// Whether corner `i` turns left and no other corner lies in the triangle that cutting it off takes.
fn is_ear(ring: &[Corner], i: usize) -> bool {
    let Some((p, c, q)) = around(ring, i) else {
        return false;
    };
    let (n, a, b, d) = (ring.len(), p.point, c.point, q.point);
    if cross(a, b, d) <= 0.0 {
        return false;
    }
    let neighbors = [(i + n - 1) % n, i, (i + 1) % n];
    let mut others = ring.iter().enumerate().filter(|(j, _)| !neighbors.contains(j));
    !others.any(|(_, other)| inside(other.point, a, b, d))
}

/// Whether the edges at corner `i` meet at less than about 80 degrees.
fn is_sharp(ring: &[Corner], i: usize) -> bool {
    const COSINE: f32 = 0.17;
    around(ring, i).is_some_and(|(p, c, q)| {
        let to = |other: Corner| [other.point[0] - c.point[0], other.point[1] - c.point[1]];
        let (a, b) = (to(p), to(q));
        a[0] * b[0] + a[1] * b[1] > COSINE * a[0].hypot(a[1]) * b[0].hypot(b[1])
    })
}

/// Cuts corner `i` off; the edge that closes the gap is no edge of the polygon.
fn cut(ring: &mut Vec<Corner>, i: usize) -> Option<Piece> {
    let (p, c, q) = around(ring, i)?;
    let before = (i + ring.len() - 1) % ring.len();
    ring.get_mut(before)?.outline_after = false;
    ring.remove(i);
    Some([p, c, q.cut_after()])
}

/// How far the corner of a triangle nearest to the diagonal opposite to it is from it.
fn clearance([p, q, r]: Piece) -> f32 {
    let (a, b, c) = (p.point, q.point, r.point);
    let double_area = cross(a, b, c);
    [(p, b), (q, c), (r, a)]
        .into_iter()
        .filter(|(from, _)| !from.outline_after)
        .map(|(from, to)| double_area / (to[0] - from.point[0]).hypot(to[1] - from.point[1]).max(1e-6))
        .fold(f32::INFINITY, f32::min)
}

fn edge_key(a: Corner, b: Corner) -> (usize, usize) {
    (a.index.min(b.index), a.index.max(b.index))
}

/// The two pieces beside each diagonal, by the corners it joins.
type Beside = FxHashMap<(usize, usize), (usize, usize)>;

/// Turns diagonals that pass close to a corner, as where three neighbours on an arc are an ear: the triangle behind such a
/// diagonal has none of the edges at the corner, which its pixels would need.
fn clear_corners(pieces: &mut [Piece]) {
    let mut beside: Beside = FxHashMap::default();
    let mut left: Vec<(usize, usize)> = Vec::with_capacity(pieces.len());
    for (at, &[a, b, c]) in pieces.iter().enumerate() {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            if !from.outline_after {
                let edge = edge_key(from, to);
                if let Some((_, second)) = beside.get_mut(&edge) {
                    *second = at;
                    left.push(edge);
                } else {
                    beside.insert(edge, (at, at));
                }
            }
        }
    }
    // Each turn raises the lowest clearance of two triangles, so it ends by itself; rounding must not keep it going.
    let mut turns_left = left.len() * 8;
    while let Some(diagonal) = left.pop()
        && turns_left > 0
    {
        if let Some(touched) = turn_diagonal(pieces, &mut beside, diagonal) {
            left.extend(touched.into_iter().filter(|edge| beside.contains_key(edge)));
            turns_left -= 1;
        }
    }
}

/// Draws the other diagonal of the four corners around `diagonal` when that one keeps clear of them; the edges around.
fn turn_diagonal(pieces: &mut [Piece], beside: &mut Beside, diagonal: (usize, usize)) -> Option<[(usize, usize); 4]> {
    let &(one, other) = beside.get(&diagonal)?;
    let side = |at: usize| {
        let &[a, b, c]: &Piece = pieces.get(at)?;
        let mut turned = [[a, b, c], [b, c, a], [c, a, b]].into_iter();
        turned.find(|&[from, to, _]| edge_key(from, to) == diagonal)
    };
    // Counter-clockwise around both: `a`, `d`, `b`, `c`, with the diagonal from `a` to `b`.
    let ([a, b, c], [b_again, a_again, d]) = (side(one)?, side(other)?);
    let before = clearance([a, b, c]).min(clearance([b_again, a_again, d]));
    if before >= CLEAR_OF_DIAGONAL {
        return None;
    }
    let (first, second) = ([d, b, c.cut_after()], [c, a_again, d.cut_after()]);
    let is_simple = [first, second]
        .iter()
        .all(|[p, q, r]| cross(p.point, q.point, r.point) > 0.0);
    let after = clearance(first).min(clearance(second));
    if !is_simple || after <= before * 1.01 {
        return None;
    }
    *pieces.get_mut(one)? = first;
    *pieces.get_mut(other)? = second;
    beside.remove(&diagonal);
    beside.insert(edge_key(c, d), (one, other));
    for (edge, from, to) in [(edge_key(d, b), other, one), (edge_key(c, a), one, other)] {
        if let Some((first, second)) = beside.get_mut(&edge) {
            *(if *first == from { first } else { second }) = to;
        }
    }
    Some([edge_key(a, d), edge_key(d, b), edge_key(b, c), edge_key(c, a)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(triangle: &Triangle) -> f32 {
        let [a, b, c] = triangle.corners;
        cross(a, b, c).abs() / 2.0
    }

    #[test]
    fn a_concave_polygon_is_cut_into_triangles_that_cover_its_area_with_the_outline_marked() {
        // An L shape: 3x3 minus the 2x2 top right corner, area 5.
        let l = [[0.0, 0.0], [1.0, 0.0], [1.0, 2.0], [3.0, 2.0], [3.0, 3.0], [0.0, 3.0]];
        let triangles = triangulate(&l);
        assert_eq!(triangles.len(), 4);
        assert!((triangles.iter().map(area).sum::<f32>() - 5.0).abs() < 1e-4);
        let outline_edges: usize = triangles.iter().map(|t| t.outline.iter().filter(|&&o| o).count()).sum();
        assert_eq!(outline_edges, 6, "every edge of the polygon once, no diagonal");
        let reversed: Vec<[f32; 2]> = l.iter().rev().copied().collect();
        assert!(
            (triangulate(&reversed).iter().map(area).sum::<f32>() - 5.0).abs() < 1e-4,
            "either winding"
        );
    }

    #[test]
    fn repeated_points_and_too_few_points_are_handled() {
        assert!(triangulate(&[[0.0, 0.0], [1.0, 0.0]]).is_empty());
        let square = [[0.0, 0.0], [0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0], [0.0, 0.0]];
        assert_eq!(triangulate(&square).len(), 2);
    }

    fn polygon_area(points: &[[f32; 2]]) -> f32 {
        let n = points.len();
        (0..n)
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f32>()
            .abs()
            / 2.0
    }

    #[test]
    fn random_simple_polygons_are_covered_exactly_once_by_their_triangles() {
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        let mut next = move || {
            state ^= state.wrapping_shl(13);
            state ^= state >> 7;
            state ^= state.wrapping_shl(17);
            (state % 10_000) as f32 / 10_000.0
        };
        for round in 0..500 {
            let n = 3 + (next() * 60.0) as usize;
            // Star-shaped around the centre (angles in order, any radii) or an area under a random line: both are
            // simple, the second has the long thin ears an area chart makes.
            let points: Vec<[f32; 2]> = if round % 2 == 0 {
                (0..n)
                    .map(|i| {
                        let angle = (i as f32 + 0.5 * next()) / n as f32 * std::f32::consts::TAU;
                        let radius = 20.0 + 180.0 * next();
                        [300.0 + radius * angle.cos(), 300.0 + radius * angle.sin()]
                    })
                    .collect()
            } else {
                let mut line: Vec<[f32; 2]> = (0..n).map(|i| [i as f32 * 7.0, 50.0 + 150.0 * next()]).collect();
                line.extend([[(n - 1) as f32 * 7.0, 260.0], [0.0, 260.0]]);
                line
            };
            let triangles = triangulate(&points);
            let expected = polygon_area(&points);
            let covered: f32 = triangles.iter().map(area).sum();
            assert!(
                (covered - expected).abs() <= expected * 1e-3,
                "round {round}: {covered} of {expected} with {} triangles for {} corners",
                triangles.len(),
                points.len()
            );
            let outline: usize = triangles.iter().map(|t| t.outline.iter().filter(|&&o| o).count()).sum();
            assert!(
                outline <= points.len(),
                "round {round}: {outline} outline edges for {} corners",
                points.len()
            );
        }
    }

    #[test]
    fn an_area_under_a_flat_line_with_collinear_corners_is_covered() {
        let mut points: Vec<[f32; 2]> = (0..=20).map(|i| [i as f32 * 10.0, 50.0]).collect();
        points.extend([[200.0, 120.0], [0.0, 120.0]]);
        let covered: f32 = triangulate(&points).iter().map(area).sum();
        assert!((covered - 200.0 * 70.0).abs() < 1.0, "{covered}");
        // A zigzag that returns to a straight run in the middle.
        let mut mixed: Vec<[f32; 2]> = vec![[0.0, 10.0], [10.0, 40.0], [20.0, 40.0], [30.0, 40.0], [40.0, 10.0]];
        mixed.extend([[40.0, 60.0], [0.0, 60.0]]);
        let covered: f32 = triangulate(&mixed).iter().map(area).sum();
        assert!(
            (covered - polygon_area(&mixed)).abs() < 0.5,
            "{covered} of {}",
            polygon_area(&mixed)
        );
    }

    #[test]
    fn a_diagonal_close_to_a_corner_is_turned() {
        // The first ear of this kite is its flat top, one pixel over the diagonal from left to right.
        let kite = [[50.0, 9.0], [100.0, 10.0], [50.0, 60.0], [0.0, 10.0]];
        let triangles = triangulate(&kite);
        assert_eq!(triangles.len(), 2);
        assert!(
            triangles.iter().all(|triangle| triangle.corners.contains(&kite[0])),
            "{triangles:?}"
        );
        assert!(
            triangles.iter().all(|triangle| triangle.corners.contains(&kite[2])),
            "{triangles:?}"
        );
    }

    #[test]
    fn a_corner_reaches_up_to_the_next_edge_that_is_not_its_own() {
        // A slab 5 pixels high: its corners reach to the other long edge.
        let slab = [[0.0, 0.0], [100.0, 0.0], [100.0, 5.0], [0.0, 5.0]];
        let edges = Edges::new(&slab);
        assert_eq!(
            (0..4).map(|at| edges.reach(at)).collect::<Vec<_>>(),
            [34.0; 4],
            "4.29 pixels"
        );
        let square = [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]];
        assert_eq!(
            Edges::new(&square).reach(0),
            122.0,
            "as far as a reach goes, less a pixel"
        );
        assert_eq!(turn([0.0, 9.0], [0.0, 0.0], [9.0, 0.0]), 1024.0 * DIRECTIONS);
    }
}
