//! Fewer draw calls for OpenGL ES 2.0. Runs of one class alternate where an interface interleaves kinds of quads (a
//! rounded row, its text, the next row), and on a Vivante GC2000 every draw call with its program switch costs the
//! driver about a tenth of a millisecond: a scrolled list of 30 runs spent a fifth of a core on them. A run whose
//! pixels no run between it and an earlier run of its class touches can be drawn with that run: the order of quads
//! that overlap stays, so the pixels do too. The quads keep their place in the buffer; an index buffer lists them in
//! the new order.

use std::ops::Range;
use std::sync::OnceLock;

use super::kinds::{Class, Run};
use crate::rects::PixelRect;
use crate::scene::instances::Instance;

/// How many groups back a run looks for one of its class: the merging stays linear in the runs.
const LOOK_BACK: usize = 32;

/// Off with `ZELAZO_GL_MERGE=0`: a draw call per run as the quads lie, to tell a wrong picture from a wrong order.
pub(super) fn merging() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("ZELAZO_GL_MERGE").as_deref() != Ok("0"))
}

/// Which quads a draw call takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Span {
    /// Those at these places of the buffer.
    Quads(Range<u32>),
    /// Those listed at these places of the index buffer (`Merged::order`).
    Listed(Range<u32>),
}

/// One draw call: quads of one class and one media texture.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Draw {
    pub class: Class,
    pub texture: Option<u32>,
    pub span: Span,
    /// What its quads can paint, all of it; `None` when nothing.
    pub area: Option<Area>,
}

impl Draw {
    /// Whether the call can paint a pixel of `region`: a repaint of the region leaves out the calls that cannot.
    pub fn touches(&self, region: &PixelRect) -> bool {
        let pixels = [
            region.x as f32,
            region.y as f32,
            (region.x + region.width) as f32,
            (region.y + region.height) as f32,
        ];
        overlap(self.area, Some(pixels))
    }
}

fn run_area(run: &Run, instances: &[Instance]) -> Option<Area> {
    let quads = instances
        .get(run.quads.start as usize..run.quads.end as usize)
        .unwrap_or_default();
    quads.iter().map(area).fold(None, union)
}

/// A draw call per run, as the quads lie in the buffer.
pub(super) fn unmerged(runs: Vec<Run>, instances: &[Instance]) -> Vec<Draw> {
    runs.into_iter()
        .map(|run| Draw {
            class: run.class,
            texture: run.texture,
            area: run_area(&run, instances),
            span: Span::Quads(run.quads),
        })
        .collect()
}

/// The draw calls of a frame and the quads in the order they draw them.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Merged {
    pub draws: Vec<Draw>,
    pub order: Vec<u32>,
}

/// Left, top, right, bottom of what a quad can paint: its bounds cut by its clip.
pub(super) type Area = [f32; 4];

fn area(quad: &Instance) -> Option<Area> {
    let [x, y, width, height] = quad.bounds;
    let [left, top, right, bottom] = quad.clip;
    let cut = [
        x.max(left),
        y.max(top),
        (x + width).min(right),
        (y + height).min(bottom),
    ];
    (cut[0] < cut[2] && cut[1] < cut[3]).then_some(cut)
}

fn union(a: Option<Area>, b: Option<Area>) -> Option<Area> {
    match (a, b) {
        (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
        (a, b) => a.or(b),
    }
}

/// Touching counts: a pixel on the shared edge may be painted by both.
fn overlap(a: Option<Area>, b: Option<Area>) -> bool {
    a.zip(b)
        .is_some_and(|(a, b)| a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3])
}

struct Group {
    class: Class,
    texture: Option<u32>,
    area: Option<Area>,
    runs: Vec<Range<u32>>,
}

/// The runs drawn in as few calls as the overlaps allow.
pub(super) fn merge(runs: &[Run], instances: &[Instance]) -> Merged {
    let mut groups: Vec<Group> = Vec::new();
    for run in runs {
        let quads = instances
            .get(run.quads.start as usize..run.quads.end as usize)
            .unwrap_or_default();
        let area = quads.iter().map(area).fold(None, union);
        let mut target = None;
        for (at, group) in groups.iter().enumerate().rev().take(LOOK_BACK) {
            if group.class == run.class && group.texture == run.texture {
                target = Some(at);
                break;
            }
            if overlap(group.area, area) {
                break;
            }
        }
        match target.and_then(|at| groups.get_mut(at)) {
            Some(group) => {
                group.area = union(group.area, area);
                match group.runs.last_mut() {
                    Some(last) if last.end == run.quads.start => last.end = run.quads.end,
                    _ => group.runs.push(run.quads.clone()),
                }
            }
            None => groups.push(Group {
                class: run.class,
                texture: run.texture,
                area,
                runs: vec![run.quads.clone()],
            }),
        }
    }
    let mut merged = Merged::default();
    let at = |order: &[u32]| u32::try_from(order.len()).unwrap_or(u32::MAX);
    for group in groups {
        let start = at(&merged.order);
        merged.order.extend(group.runs.into_iter().flatten());
        merged.draws.push(Draw {
            class: group.class,
            texture: group.texture,
            span: Span::Listed(start..at(&merged.order)),
            area: group.area,
        });
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::instances::{KIND_FILL, KIND_GLYPH};

    fn quad(x: f32, y: f32, kind: f32) -> Instance {
        Instance {
            bounds: [x, y, 10.0, 10.0],
            shape: [x, y, 10.0, 10.0],
            clip: [0.0, 0.0, 1000.0, 1000.0],
            color: [1.0; 4],
            params: [0.0, 0.0, kind, 0.0],
            radii: [0.0; 4],
            clip_radii: [0.0; 4],
        }
    }

    fn run(at: u32, class: Class) -> Run {
        Run {
            quads: at..at + 1,
            texture: None,
            class,
        }
    }

    #[test]
    fn rows_of_a_list_take_one_call_per_class() {
        // Row backgrounds with their text, row under row: nothing of one row touches another.
        let instances: Vec<Instance> = [0.0, 20.0, 40.0, 60.0]
            .into_iter()
            .flat_map(|y| [quad(0.0, y, KIND_FILL), quad(2.0, y, KIND_GLYPH)])
            .collect();
        let runs: Vec<Run> = (0..8)
            .map(|at| run(at, if at % 2 == 0 { Class::Plain } else { Class::Fast }))
            .collect();
        let merged = merge(&runs, &instances);
        assert_eq!(merged.order, [0, 2, 4, 6, 1, 3, 5, 7]);
        assert_eq!(
            merged.draws,
            [
                Draw {
                    class: Class::Plain,
                    texture: None,
                    span: Span::Listed(0..4),
                    area: Some([0.0, 0.0, 10.0, 70.0]),
                },
                Draw {
                    class: Class::Fast,
                    texture: None,
                    span: Span::Listed(4..8),
                    area: Some([2.0, 0.0, 12.0, 70.0]),
                },
            ]
        );
    }

    #[test]
    fn a_quad_never_moves_under_one_it_was_painted_over() {
        // A box, text on it, another box over the text: the second box must stay after the text.
        let instances = [
            quad(0.0, 0.0, KIND_FILL),
            quad(2.0, 2.0, KIND_GLYPH),
            quad(5.0, 5.0, KIND_FILL),
        ];
        let runs = [run(0, Class::Plain), run(1, Class::Fast), run(2, Class::Plain)];
        let merged = merge(&runs, &instances);
        assert_eq!(merged.order, [0, 1, 2]);
        assert_eq!(merged.draws.len(), 3);
    }

    #[test]
    fn touching_edges_count_as_overlap_and_other_textures_stay_apart() {
        let runs = [run(0, Class::Plain), run(1, Class::Fast), run(2, Class::Plain)];
        let apart = [
            quad(0.0, 0.0, KIND_FILL),
            quad(10.0, 0.0, KIND_GLYPH),
            quad(21.0, 0.0, KIND_FILL),
        ];
        assert_eq!(merge(&runs, &apart).draws.len(), 2);
        let touching = [
            quad(0.0, 0.0, KIND_FILL),
            quad(10.0, 0.0, KIND_GLYPH),
            quad(20.0, 0.0, KIND_FILL),
        ];
        assert_eq!(merge(&runs, &touching).draws.len(), 3);
        let textured = [
            run(0, Class::Media),
            Run {
                texture: Some(1),
                ..run(1, Class::Media)
            },
        ];
        let apart = [quad(0.0, 0.0, KIND_FILL), quad(100.0, 0.0, KIND_FILL)];
        assert_eq!(merge(&textured, &apart).draws.len(), 2);
    }
}
