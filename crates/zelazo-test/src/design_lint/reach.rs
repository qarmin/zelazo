//! What of a node a user can bring into sight: the boxes above it that only clip and the window cut it for good, a box
//! that scrolls shows every part of it in turn.

use zelazo_app::Driven;
use zelazo_ir::{EventKind, Layer, Node, NodeKey, Overflow, Position, Role};
use zelazo_layout::{Axis, Layout, NodeLayout, Rect};

/// Less than this is lost to rounding and anti-aliasing.
pub(super) const SLACK: f32 = 1.0;
/// A clipping box this thin is closed on purpose: a folded section, a bar at nought percent.
const FOLDED: f32 = 1.0;
/// A subtree with less opacity than this is hidden on purpose, or on its way in or out.
const FAINT_PERCENT: u8 = 12;
/// What an application that moves the content of a clipping box itself listens for there: a map, a node editor.
const MOVES_CONTENT: [EventKind; 4] = [EventKind::Scroll, EventKind::Drag, EventKind::Pinch, EventKind::Slide];

/// The tree of the frame by the index both its nodes and their places are kept under.
pub(super) struct Survey<'a> {
    pub(super) nodes: Vec<&'a Node>,
    pub(super) layout: &'a Layout,
    /// In units of layout.
    pub(super) window: Rect,
    /// Whether the user drags the node about (a window in the window): what covers it now or where it is cut is up to them.
    movable: Vec<bool>,
    runtime: &'a dyn Driven,
}

/// How much of a stretch is out of reach at either end, and the box that cuts it there (`None` for the window).
#[derive(Clone, Copy, Debug, Default)]
struct Cut {
    before: f32,
    after: f32,
    by: Option<usize>,
    folded: bool,
}

/// How much of a rect no scrolling can show, on each side.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Lost {
    pub(super) left: f32,
    pub(super) top: f32,
    pub(super) right: f32,
    pub(super) bottom: f32,
    /// The box that cuts most of it; `None` for the window.
    pub(super) by: Option<NodeKey>,
    /// It is in a box that is closed on purpose.
    pub(super) folded: bool,
}

impl Lost {
    pub(super) fn any(&self) -> bool {
        self.across().max(self.down()) > 0.0
    }

    pub(super) fn across(&self) -> f32 {
        self.left + self.right
    }

    pub(super) fn down(&self) -> f32 {
        self.top + self.bottom
    }

    /// The share of a `rect` that can still be seen.
    pub(super) fn share_left(&self, rect: Rect) -> f32 {
        let share = |lost: f32, whole: f32| {
            if whole > 0.0 {
                1.0 - (lost / whole).min(1.0)
            } else {
                1.0
            }
        };
        share(self.across(), rect.width) * share(self.down(), rect.height)
    }
}

pub(super) const fn start_of(rect: Rect, axis: Axis) -> f32 {
    match axis {
        Axis::Horizontal => rect.x,
        Axis::Vertical => rect.y,
    }
}

pub(super) const fn length_of(rect: Rect, axis: Axis) -> f32 {
    match axis {
        Axis::Horizontal => rect.width,
        Axis::Vertical => rect.height,
    }
}

pub(super) fn along<T>(axis: Axis, size: zelazo_ir::Size<T>) -> T {
    match axis {
        Axis::Horizontal => size.width,
        Axis::Vertical => size.height,
    }
}

/// The nodes placed freely (`Position::Absolute`) that have something to drag them by: a listener for a drag that is no
/// slider's, itself or below it with no other such node between.
fn movable(nodes: &[&Node], layout: &Layout) -> Vec<bool> {
    let mut dragged: Vec<bool> = nodes
        .iter()
        .map(|node| node.listens.contains(EventKind::Drag) && node.role != Role::Slider)
        .collect();
    let mut movable = vec![false; nodes.len()];
    for (index, node) in nodes.iter().enumerate().rev() {
        if dragged.get(index) != Some(&true) {
            continue;
        }
        if node.layout.position == Position::Absolute
            && let Some(own) = movable.get_mut(index)
        {
            *own = true;
        } else if let Some(above) = layout.at(index).and_then(|node| node.parent)
            && let Some(above) = dragged.get_mut(above)
        {
            *above = true;
        }
    }
    movable
}

impl<'a> Survey<'a> {
    pub(super) fn new(runtime: &'a dyn Driven, layout: &'a Layout, window: Rect) -> Self {
        let root = runtime.node();
        let nodes = root.preorder(layout.nodes().len());
        let movable = movable(&nodes, layout);
        Self {
            nodes,
            layout,
            window,
            movable,
            runtime,
        }
    }

    /// Whether the text at `index` gets a tooltip with the whole of it from a node it is in when it is shortened.
    pub(super) fn has_hint_of_shortened(&self, index: usize) -> bool {
        let mut line: Vec<&Node> = self
            .upwards(index)
            .filter_map(|at| self.nodes.get(at).copied())
            .collect();
        line.reverse();
        self.runtime.tells_whole_text(&line)
    }

    /// The innermost node around the one at `index`, or itself, that the user drags about.
    pub(super) fn movable_around(&self, index: usize) -> Option<usize> {
        self.upwards(index).find(|&at| self.movable.get(at) == Some(&true))
    }

    pub(super) fn parent(&self, index: usize) -> Option<usize> {
        self.layout.at(index).and_then(|node| node.parent)
    }

    /// The node and the ones it is in, the innermost first.
    pub(super) fn upwards(&self, index: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(Some(index), |&at| self.parent(at))
    }

    /// Whether the node or one it is in is drawn away from its box, so its box says nothing about what is seen.
    pub(super) fn is_moved(&self, index: usize) -> bool {
        self.upwards(index).any(|at| {
            self.layout.drawn(at).is_some()
                || self
                    .nodes
                    .get(at)
                    .is_some_and(|node| node.style.effects.transform.is_some())
        })
    }

    /// Whether the node or one it is in is as good as transparent.
    pub(super) fn is_faded(&self, index: usize) -> bool {
        self.upwards(index).any(|at| {
            self.nodes
                .get(at)
                .and_then(|node| node.style.effects.opacity)
                .is_some_and(|percent| percent < FAINT_PERCENT)
        })
    }

    pub(super) fn is_disabled(&self, index: usize) -> bool {
        self.upwards(index)
            .any(|at| self.nodes.get(at).is_some_and(|node| node.state.disabled))
    }

    /// The scrolling node that takes what is in the node at `index` along (`Element::scrolls_with`), as the rows of a
    /// table do its header, when it can scroll.
    fn scroller_beside(&self, index: usize, axis: Axis) -> Option<&NodeLayout> {
        let scroller = self
            .nodes
            .get(index)?
            .scrolls_with()
            .filter(|_| axis == Axis::Horizontal)?;
        self.layout
            .get(scroller)
            .filter(|scroller| scroller.scroll_range().width > f64::from(SLACK))
    }

    /// What of `rect`, drawn by the node at `index`, nobody can bring into sight.
    pub(super) fn lost(&self, index: usize, rect: Rect) -> Lost {
        let across = self.cut(index, rect, Axis::Horizontal);
        let down = self.cut(index, rect, Axis::Vertical);
        let main = if across.before + across.after >= down.before + down.after {
            across
        } else {
            down
        };
        Lost {
            left: across.before,
            right: across.after,
            top: down.before,
            bottom: down.after,
            by: main.by.and_then(|by| self.nodes.get(by)).map(|node| node.key.clone()),
            folded: across.folded || down.folded,
        }
    }

    fn cut(&self, index: usize, rect: Rect, axis: Axis) -> Cut {
        let mut cut = Cut::default();
        let mut worst = SLACK;
        let start = start_of(rect, axis);
        let mut seen = (start, start + length_of(rect, axis));
        let mut clip = |seen: &mut (f32, f32), (from, to): (f32, f32), by: Option<usize>| {
            let before = (from - seen.0).clamp(0.0, seen.1 - seen.0);
            let after = (seen.1 - to).clamp(0.0, seen.1 - seen.0 - before);
            if before > SLACK {
                cut.before += before;
            }
            if after > SLACK {
                cut.after += after;
            }
            if before.max(after) > worst {
                worst = before.max(after);
                cut.by = by;
            }
            *seen = (seen.0 + before, seen.1 - after);
        };
        let mut folded = false;
        let mut at = index;
        while let (Some(source), Some(parent)) = (self.nodes.get(at), self.parent(at)) {
            if source.layer != Layer::Base {
                break;
            }
            if self.movable.get(at) == Some(&true) {
                cut.folded = folded;
                return cut;
            }
            at = parent;
            let (Some(holder), Some(placed)) = (self.nodes.get(parent), self.layout.at(parent)) else {
                break;
            };
            let overflow = match axis {
                Axis::Horizontal => holder.layout.overflow_x,
                Axis::Vertical => holder.layout.overflow_y,
            };
            let (from, room) = (start_of(placed.rect, axis), length_of(placed.rect, axis));
            let scrolled_by = match overflow {
                Overflow::Scroll | Overflow::ScrollHidden => Some(placed),
                Overflow::Clip => {
                    folded |= room <= FOLDED;
                    let moves = MOVES_CONTENT.iter().any(|kind| holder.listens.contains(*kind));
                    moves.then_some(placed).or_else(|| self.scroller_beside(parent, axis))
                }
                _ => continue,
            };
            if let Some(scrolled) = scrolled_by {
                // What lies before the first place it scrolls to never shows.
                let offset = match axis {
                    Axis::Horizontal => scrolled.scroll.width,
                    Axis::Vertical => scrolled.scroll.height,
                };
                let first = (f64::from(from) - offset) as f32;
                clip(&mut seen, (first, f32::INFINITY), Some(parent));
                // Scrolled there, it shows as much of itself as the box has room for.
                let length = (seen.1 - seen.0).min(room);
                let start = seen.0.clamp(from, from + room - length);
                seen = (start, start + length);
            } else {
                clip(&mut seen, (from, from + room), Some(parent));
            }
        }
        let from = start_of(self.window, axis);
        clip(&mut seen, (from, from + length_of(self.window, axis)), None);
        cut.folded = folded;
        cut
    }
}
