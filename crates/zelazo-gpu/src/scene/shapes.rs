//! Lines and filled polygons as quads of the single scene pass: a capsule per line segment, a triangle per piece of a
//! polygon. Triangles are antialiased only along the polygon's own outline, so pieces meet without seams.

use std::sync::Arc;

use rustc_hash::FxHashMap;
use zelazo_ir::LineCap;
use zelazo_layout::Rect;
use zelazo_scene::{Capsule, Command, capsule_reach, line_capsules};
use zelazo_theme::Color;

use super::{
    instances::{Instance, KIND_SEGMENT, KIND_TRIANGLE, clip_array, premultiplied, rect_array, whole_pixels},
    triangles::{Triangle, triangulate},
};

/// One quad per triangle; the shader decides coverage from the corners and which edges are outline.
pub(super) fn fill_triangles(command: &Command, triangles: &[Triangle], color: Color, out: &mut Vec<Instance>) {
    for triangle in triangles {
        let [a, b, c] = triangle.corners;
        let [a_turn, b_turn, c_turn] = triangle.turns;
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
            radii: [a_turn, b_turn, c_turn, triangle.reach],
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
