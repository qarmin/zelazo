use std::{ops::Range, sync::Arc};

use zelazo_ir::TextOverflow;
use zelazo_layout::Rect;
use zelazo_scene::{Command, DisplayList, Op, next_unshared};

/// The bounds of the commands of the list drawn last, by place: a command that is still at its place is told to be
/// out of a region without being read, which in a long list is most commands of most frames.
#[derive(Default)]
pub(crate) struct KeptBounds {
    /// The commands of that list, apart from what is known of them so the shared ones are found many at a time.
    commands: Vec<Arc<Command>>,
    kept: Vec<Kept>,
    /// The bounds of each as left, top, right and bottom edges, side by side so a run of commands far from a region
    /// is passed over in one sweep; a command without bounds is everywhere left of nothing.
    edges: Vec<[f32; 4]>,
}

const NOWHERE: [f32; 4] = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];

fn edges_of(bounds: Option<Rect>) -> [f32; 4] {
    bounds.map_or(NOWHERE, |bounds| [bounds.x, bounds.y, bounds.right(), bounds.bottom()])
}

/// Whether bounds with these edges may reach `reach`: `false` only where `reach.intersect(bounds)` is `None` too
/// (a NaN edge is never far), for a finite `reach`.
fn may_reach(reach: [f32; 4], [left, top, right, bottom]: [f32; 4]) -> bool {
    let [reach_left, reach_top, reach_right, reach_bottom] = reach;
    !(right <= reach_left || bottom <= reach_top || left >= reach_right || top >= reach_bottom)
}

struct Kept {
    bounds: Option<Rect>,
    /// Where it paints every pixel with one opaque colour (a fill without rounded corners, cut by its clip and the corners of a rounded one), as the
    /// left, top, right and bottom edges, each taken from the rect or the clip as they are.
    covers: Option<[f32; 4]>,
}

impl Kept {
    fn of(command: &Command) -> Self {
        let covers = match command.op {
            Op::Fill { rect, radii, color } if color.a == u8::MAX && radii.is_square() => {
                let clip = command.clip.unwrap_or(rect);
                // A rounded clip leaves its corners out; what is that far inside the clip's edges is never in one.
                let inset = command.clip_radii.array().into_iter().fold(0.0, f32::max);
                Some([
                    rect.x.max(clip.x) + inset,
                    rect.y.max(clip.y) + inset,
                    rect.right().min(clip.right()) - inset,
                    rect.bottom().min(clip.bottom()) - inset,
                ])
            }
            _ => None,
        };
        Self {
            bounds: command.bounds(),
            covers,
        }
    }
}

/// `region` a pixel wider: the cut of a clip by the region may round an edge past it.
pub(crate) fn reach_of(region: Rect) -> Rect {
    Rect::new(region.x - 1.0, region.y - 1.0, region.width + 2.0, region.height + 2.0)
}

impl KeptBounds {
    /// Brings the bounds up to `list`; only a command that is not the one kept at its place is read.
    pub(crate) fn note(&mut self, list: &DisplayList) {
        self.kept.truncate(list.commands.len());
        self.edges.truncate(list.commands.len());
        self.commands.truncate(list.commands.len());
        let mut index = next_unshared(&self.commands, &list.commands, 0);
        while let (Some(kept), Some(edges), Some(command), Some(seen)) = (
            self.kept.get_mut(index),
            self.edges.get_mut(index),
            list.commands.get(index),
            self.commands.get_mut(index),
        ) {
            *kept = Kept::of(command);
            *edges = edges_of(kept.bounds);
            *seen = Arc::clone(command);
            index = next_unshared(&self.commands, &list.commands, index + 1);
        }
        for command in list.commands.get(self.kept.len()..).unwrap_or_default() {
            let kept = Kept::of(command);
            self.edges.push(edges_of(kept.bounds));
            self.kept.push(kept);
            self.commands.push(Arc::clone(command));
        }
    }

    /// Whether the command at `index` of the noted list may reach `reach` (`reach_of` the region, anywhere when
    /// `None`): `false` only for a command that certainly draws nothing there.
    pub(crate) fn near(&self, index: usize, reach: Option<Rect>) -> bool {
        self.kept.get(index).is_some_and(|kept| {
            kept.bounds
                .is_some_and(|bounds| reach.is_none_or(|reach| reach.intersect(bounds).is_some()))
        })
    }

    /// The last command of the noted list that paints every pixel of `region` (whole pixels) with one opaque
    /// colour. What comes before it does not show there.
    pub(crate) fn covering_fill(&self, region: Rect) -> Option<usize> {
        let holds = |[left, top, right, bottom]: [f32; 4]| {
            left <= region.x && top <= region.y && right >= region.right() && bottom >= region.bottom()
        };
        self.kept.iter().rposition(|kept| kept.covers.is_some_and(holds))
    }

    /// The first index of `range` whose command may be `near` `reach`, or the range's end: every command passed over
    /// is not. Without a finite reach, the range's start.
    pub(crate) fn next_near(&self, range: Range<usize>, reach: Option<Rect>) -> usize {
        const LANES: usize = 16;
        let Some(reach) = reach
            .map(|reach| edges_of(Some(reach)))
            .filter(|edges| edges.iter().all(|edge| edge.is_finite()))
        else {
            return range.start;
        };
        let start = range.start;
        let edges = self
            .edges
            .get(start..range.end.min(self.edges.len()))
            .unwrap_or_default();
        // Where the commands are drawn, the next one is near too.
        if edges.first().is_some_and(|&edges| may_reach(reach, edges)) {
            return start;
        }
        let mut passed = start;
        for chunk in edges.chunks(LANES) {
            if chunk
                .iter()
                .fold(false, |found, &edges| found | may_reach(reach, edges))
            {
                return passed + chunk.iter().position(|&edges| may_reach(reach, edges)).unwrap_or(0);
            }
            passed += chunk.len();
        }
        range.end
    }
}

/// The clip a command is drawn under: its own clip, not cut by the repaint region (the picture of a region is the part
/// of a full render, so a clip that the region cut would add edges the full render does not have); `None` when nothing
/// of it is left in the region.
/// A text is also cut to its bounds: its lines may reach past its box (a label squeezed narrower than it was
/// measured wraps into one line more), and what a command paints outside its bounds no repaint of a region knows of.
/// Not a text whose bounds come from its measured ink: it cannot paint past them, and texts side by side under one
/// clip then share it instead of each pushing a clip layer of its own.
pub(crate) fn effective_clip(command: &Command, region: Option<Rect>) -> Option<Option<Rect>> {
    let clip = match command.op {
        Op::Text {
            ink: Some(_),
            placement,
            ..
        } if placement.overflow != TextOverflow::Clip => command.clip,
        Op::Text { .. } => Some(command.bounds()?),
        _ => command.clip,
    };
    match (clip, region) {
        (Some(clip), Some(region)) => clip.intersect(region).map(|_| Some(clip)),
        (clip, _) => Some(clip),
    }
}

/// Outward to whole pixels and inside the frame, so a region never splits a pixel.
pub(crate) fn pixel_aligned(region: Rect, width: u32, height: u32) -> Option<Rect> {
    let left = region.x.floor().max(0.0);
    let top = region.y.floor().max(0.0);
    let right = region.right().ceil().min(width as f32);
    let bottom = region.bottom().ceil().min(height as f32);
    let aligned = Rect::new(left, top, right - left, bottom - top);
    (!aligned.is_empty()).then_some(aligned)
}

#[cfg(test)]
mod tests {
    use zelazo_ir::NodeKey;
    use zelazo_scene::{Part, Radii};
    use zelazo_theme::Color;

    use super::*;

    fn fill(rect: Rect, clip: Option<Rect>) -> Arc<Command> {
        let op = Op::Fill {
            rect,
            radii: Radii::ZERO,
            color: Color::rgb(1, 2, 3),
        };
        Arc::new(Command::new(NodeKey::new("fill"), Part::Fill, clip, op))
    }

    #[test]
    fn the_commands_passed_over_on_the_way_to_the_next_near_one_are_all_far() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut below = move |bound: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % bound
        };
        let mut odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.0]
            .into_iter()
            .cycle();
        let mut commands = Vec::new();
        for _ in 0..600 {
            let mut edge = |bound: u64| match below(12) {
                0 => odd.next().unwrap_or(0.0),
                _ => below(bound) as f32 * 0.75 - 20.0,
            };
            let rect = Rect::new(edge(400), edge(400), edge(40), edge(40));
            let clip = Rect::new(edge(400), edge(400), edge(200), edge(200));
            let clipped = edge(3) < 0.0;
            commands.push(fill(rect, clipped.then_some(clip)));
        }
        let regions = [
            Rect::new(100.0, 120.0, 30.0, 20.0),
            Rect::new(0.0, 0.0, 400.0, 400.0),
            Rect::new(-50.0, 290.0, 8.0, 1.0),
        ];
        // Just inside and just outside each edge of each reach.
        for reach in regions.into_iter().map(reach_of) {
            for by in [-0.25, 0.25] {
                commands.push(fill(Rect::new(reach.right() + by, reach.y, 4.0, 4.0), None));
                commands.push(fill(Rect::new(reach.x - 4.0 + by, reach.y, 4.0, 4.0), None));
                commands.push(fill(Rect::new(reach.x, reach.bottom() + by, 4.0, 4.0), None));
                commands.push(fill(Rect::new(reach.x, reach.y - 4.0 + by, 4.0, 4.0), None));
            }
        }
        let list = DisplayList::from_iter(commands.iter().map(|command| Command::clone(command)));
        let mut kept = KeptBounds::default();
        kept.note(&list);
        for region in regions {
            let reach = Some(reach_of(region));
            let mut start = 0;
            while start < commands.len() {
                let next = kept.next_near(start..commands.len(), reach);
                assert!(
                    (start..next).all(|index| !kept.near(index, reach)),
                    "{region:?} {start}..{next}"
                );
                assert!(next == commands.len() || kept.near(next, reach) || next == start);
                start = next + 1;
            }
            assert_eq!(kept.next_near(5..5, reach), 5);
            assert_eq!(kept.next_near(0..commands.len(), None), 0);
        }
    }
}
