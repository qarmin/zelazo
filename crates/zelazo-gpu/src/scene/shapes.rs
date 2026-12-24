//! Lines and filled polygons as quads of the single scene pass: a capsule per line segment, a triangle per piece of a
//! polygon. Triangles are antialiased only along the polygon's own outline, so pieces meet without seams.

use std::sync::Arc;

use rustc_hash::FxHashMap;
use zelazo_ir::LineCap;
use zelazo_layout::Rect;
use zelazo_scene::{Capsule, Command, capsule_reach, line_capsules};
use zelazo_theme::Color;

use super::instances::{Instance, KIND_SEGMENT, KIND_TRIANGLE, clip_array, premultiplied, rect_array, whole_pixels};

/// One piece of a polygon; `outline[i]` says whether the edge from corner `i` to the next is the polygon's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Triangle {
    pub corners: [[f32; 2]; 3],
    pub outline: [bool; 3],
}

fn cross(o: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

fn inside(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0
}

/// Ear clipping of a simple polygon (one that does not cross itself), in either winding. Repeated points are dropped;
/// a polygon with no ear left (it crossed itself) stops there rather than looping.
pub(crate) fn triangulate(points: &[[f32; 2]]) -> Vec<Triangle> {
    let mut ring: Vec<Corner> = Vec::with_capacity(points.len());
    for &point in points {
        if ring.last().map(|corner| corner.point) != Some(point) {
            ring.push(Corner {
                point,
                outline_after: true,
            });
        }
    }
    if ring.len() > 1 && ring.first().map(|c| c.point) == ring.last().map(|c| c.point) {
        ring.pop();
    }
    if ring.len() < 3 {
        return Vec::new();
    }
    let area: f32 = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| a.point[0] * b.point[1] - b.point[0] * a.point[1])
        .sum();
    // Counter-clockwise in the maths sense, so an ear's corner turns left.
    if area < 0.0 {
        ring.reverse();
        ring.rotate_left(1);
    }
    let mut triangles = Vec::with_capacity(ring.len() - 2);
    // A sharp corner is cut off whole, before anything else can part its two edges between triangles: each would
    // then draw its own edge on past the corner.
    let mut corner = 0;
    while corner < ring.len() && ring.len() > 3 {
        if is_sharp(&ring, corner) && is_ear(&ring, corner) {
            triangles.extend(cut(&mut ring, corner));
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
        triangles.extend(cut(&mut ring, ear));
        start = ear.saturating_sub(1);
    }
    if let [p, c, q] = ring[..]
        && cross(p.point, c.point, q.point) != 0.0
    {
        triangles.push(Triangle {
            corners: [p.point, c.point, q.point],
            outline: [p.outline_after, c.outline_after, q.outline_after],
        });
    }
    triangles
}

/// A remaining corner, and whether the edge from it to the next is still the polygon's own (not a cut diagonal).
#[derive(Clone, Copy)]
struct Corner {
    point: [f32; 2],
    outline_after: bool,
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
    let blocked = ring
        .iter()
        .enumerate()
        .filter(|(j, _)| ![(i + n - 1) % n, i, (i + 1) % n].contains(j))
        .any(|(_, other)| inside(other.point, a, b, d));
    cross(a, b, d) > 0.0 && !blocked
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
fn cut(ring: &mut Vec<Corner>, i: usize) -> Option<Triangle> {
    let (p, c, q) = around(ring, i)?;
    let before = (i + ring.len() - 1) % ring.len();
    ring.get_mut(before)?.outline_after = false;
    ring.remove(i);
    Some(Triangle {
        corners: [p.point, c.point, q.point],
        outline: [p.outline_after, c.outline_after, false],
    })
}

/// One quad per triangle; the shader decides coverage from the corners and which edges are outline.
pub(super) fn fill_triangles(command: &Command, triangles: &[Triangle], color: Color, out: &mut Vec<Instance>) {
    for triangle in triangles {
        let [a, b, c] = triangle.corners;
        let (left, top) = (a[0].min(b[0]).min(c[0]) - 1.0, a[1].min(b[1]).min(c[1]) - 1.0);
        let (right, bottom) = (a[0].max(b[0]).max(c[0]) + 1.0, a[1].max(b[1]).max(c[1]) + 1.0);
        let mask = triangle
            .outline
            .iter()
            .enumerate()
            .map(|(edge, &outer)| if outer { 1 << edge } else { 0 })
            .sum::<u32>();
        out.push(Instance {
            bounds: rect_array(whole_pixels(Rect::new(left, top, right - left, bottom - top))),
            shape: [a[0], a[1], b[0], b[1]],
            clip: clip_array(command.clip),
            color: premultiplied(color),
            params: [c[0], c[1], KIND_TRIANGLE, mask as f32],
            radii: [0.0; 4],
            clip_radii: command.clip_radii.array(),
        });
    }
}

/// Triangulations by the hash of their command: a polygon is cut up once, not every frame it is drawn.
#[derive(Default)]
pub(crate) struct PolygonCache {
    entries: FxHashMap<u64, (Arc<[Triangle]>, u64)>,
    frame: u64,
}

impl PolygonCache {
    pub fn begin_frame(&mut self) {
        let last = self.frame;
        self.entries.retain(|_, (_, used)| *used == last);
        self.frame += 1;
    }

    pub fn triangles(&mut self, hash: u64, points: &[[f32; 2]]) -> Arc<[Triangle]> {
        let frame = self.frame;
        let entry = self
            .entries
            .entry(hash)
            .or_insert_with(|| (triangulate(points).into(), frame));
        entry.1 = frame;
        Arc::clone(&entry.0)
    }
}

/// One capsule per segment of a line (`zelazo_scene::line_capsules`), so a line of any length stays in the single pass.
/// A capsule that starts where the one before it ends carries that one's start and cut in `radii`, and covers only
/// what lifts the joint to the larger of the two coverages, as the reference covers a line by the most any segment
/// does; a joint of three segments (one shorter than the width) is still darker than the reference draws it.
pub(super) fn segments(
    command: &Command,
    line: (&[[f32; 2]], &[u32], bool),
    stroke: (f32, LineCap, Option<[f32; 2]>),
    color: Color,
    out: &mut Vec<Instance>,
) {
    let width = stroke.0;
    let reach = capsule_reach(width);
    let cut_of = |capsule: &Capsule| f32::from(u8::from(capsule.cut_start) + 2 * u8::from(capsule.cut_end));
    let mut before: Option<Capsule> = None;
    line_capsules(line, stroke, |capsule| {
        let (a, b) = (capsule.from, capsule.to);
        let (left, top) = (a[0].min(b[0]) - reach, a[1].min(b[1]) - reach);
        let (right, bottom) = (a[0].max(b[0]) + reach, a[1].max(b[1]) + reach);
        let same = |p: [f32; 2], q: [f32; 2]| p.map(f32::to_bits) == q.map(f32::to_bits);
        let joint = match &before {
            Some(last) if same(last.to, a) && !same(last.from, a) => {
                [last.from[0], last.from[1], 1.0 + cut_of(last), 0.0]
            }
            _ => [0.0; 4],
        };
        out.push(Instance {
            bounds: rect_array(whole_pixels(Rect::new(left, top, right - left, bottom - top))),
            shape: [a[0], a[1], b[0], b[1]],
            clip: clip_array(command.clip),
            color: premultiplied(color),
            params: [width, cut_of(&capsule), KIND_SEGMENT, 0.0],
            radii: joint,
            clip_radii: command.clip_radii.array(),
        });
        before = Some(capsule);
    });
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
}
