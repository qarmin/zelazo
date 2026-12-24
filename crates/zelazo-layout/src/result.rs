use std::sync::{Arc, OnceLock};

use rustc_hash::FxHashMap;
use serde::Serialize;
use zelazo_ir::{Diagnostics, Layer, NodeKey, NodePath, Size};

use crate::geometry::{Point, Rect};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NodeLayout {
    pub index: usize,
    pub key: NodeKey,
    /// Shared: a frame makes one per node and a layout of thousands of nodes would copy every path twice.
    pub path: Arc<NodePath>,
    pub parent: Option<usize>,
    /// Absolute position in the window, in logical pixels.
    pub rect: Rect,
    /// The gap to its anchor that the pointer finds it in as well (`Anchor::bridge`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridge: Option<Box<Rect>>,
    /// The width before its edges were rounded to whole pixels: what a text was measured and wrapped at.
    #[serde(skip)]
    pub exact_width: f32,
    /// Region the node may paint into after the clips of its ancestors; `None` means unclipped.
    pub clip: Option<Rect>,
    /// How far the content reaches beyond the box on each axis, zero when it fits; what scrolls of it is
    /// `NodeLayout::scroll_range`.
    pub max_scroll: Size<f32>,
    /// Where its content is scrolled to, inside `max_scroll`: from the left and the top end of the content, also where
    /// that end lies before the box (`lead`). In f64, as a list of millions of rows is longer than an f32 counts pixels.
    pub scroll: Size<f64>,
    /// How far the content that scrolls begins before the box: a row laid from the right (`FlexDirection::RowReverse`)
    /// or a column laid from the bottom has there what does not fit, and its first child shows at the end of the scroll.
    #[serde(skip_serializing_if = "is_zero")]
    pub lead: Size<f32>,
    /// Which axes scroll (`Overflow::Scroll` and `Overflow::ScrollHidden`).
    pub scrolls: Size<bool>,
    /// Which axes get a scroll bar when there is something to scroll (`Overflow::Scroll`).
    pub bars: Size<bool>,
    /// The vertical one stands at the left, where the lines of a text that runs from the right end.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bar_at_left: bool,
    /// The node's layer raised to the highest layer of its ancestors.
    pub layer: Layer,
    /// How many ancestors of the node (itself too) float in a layer no higher than that of what holds them (a popup
    /// list in a dialog): within one layer these are painted after what does not float, so the list is not covered by
    /// the dialog's later rows.
    pub lift: u8,
    pub visible: bool,
    /// Paints something that hides what is below it (a fill, an image, a video or a canvas).
    pub opaque: bool,
    /// Rank in paint order, higher is drawn later and is hit first; zero for hidden nodes.
    pub z: usize,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde calls it with a reference")]
fn is_zero(size: &Size<f32>) -> bool {
    size.width == 0.0 && size.height == 0.0
}

/// Which way a scroll bar runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// A scroll bar of a node: the track along its edge, the thumb in it, and how far the content scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollBar {
    pub axis: Axis,
    pub track: Rect,
    pub thumb: Rect,
    pub max: f32,
    /// How far the track stands from the node's edge; a press this far and 2 px more beside the track still grabs it.
    pub margin: f32,
}

/// How thick a scroll bar is and how far from the node's edges its track runs (theme tokens `space.scroll_bar` and
/// `space.scroll_bar_margin`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollBarLook {
    pub thickness: f32,
    pub margin: f32,
}

impl Default for ScrollBarLook {
    fn default() -> Self {
        Self {
            thickness: SCROLL_BAR,
            margin: 2.0,
        }
    }
}

/// How thick a scroll bar is when the theme does not say.
pub const SCROLL_BAR: f32 = 6.0;
/// How short a thumb can get.
const MIN_THUMB: f32 = 24.0;

impl ScrollBar {
    /// Where a press grabs the bar: the track, a little wider so a thin bar is easy to hit.
    pub fn hit_area(&self) -> Rect {
        let grow = self.margin + 2.0;
        match self.axis {
            Axis::Vertical => Rect::new(
                self.track.x - grow,
                self.track.y,
                self.track.width + 2.0 * grow,
                self.track.height,
            ),
            Axis::Horizontal => Rect::new(
                self.track.x,
                self.track.y - grow,
                self.track.width,
                self.track.height + 2.0 * grow,
            ),
        }
    }

    /// The scroll offset that puts the thumb's start at `along` (a position on the axis, in window pixels).
    pub fn offset_at(&self, along: f32) -> f32 {
        let (start, room) = match self.axis {
            Axis::Vertical => (self.track.y, self.track.height - self.thumb.height),
            Axis::Horizontal => (self.track.x, self.track.width - self.thumb.width),
        };
        if room <= 0.0 {
            return 0.0;
        }
        ((along - start) / room).clamp(0.0, 1.0) * self.max
    }

    /// Where the thumb starts on the axis.
    pub fn thumb_start(&self) -> f32 {
        match self.axis {
            Axis::Vertical => self.thumb.y,
            Axis::Horizontal => self.thumb.x,
        }
    }
}

impl NodeLayout {
    /// How far the node scrolls on each axis: `max_scroll` where the axis scrolls (`scrolls`), zero where it only
    /// clips its content or lets it show, so a wheel or a drag never moves a box that is not meant to scroll that way.
    pub fn scroll_range(&self) -> Size<f32> {
        crate::place::scroll_range(self.max_scroll, self.scrolls)
    }

    /// Whether the node shows a scroll bar on some axis now.
    pub fn shows_scroll_bar(&self) -> bool {
        (self.bars.width && self.max_scroll.width > 0.0) || (self.bars.height && self.max_scroll.height > 0.0)
    }

    /// The scroll bars the node shows: one per axis that scrolls and has something to scroll.
    pub fn scroll_bars(&self, look: ScrollBarLook) -> Vec<ScrollBar> {
        let ScrollBarLook { thickness, margin } = look;
        let rect = self.rect;
        let vertical = self.bars.height && self.max_scroll.height > 0.0;
        let horizontal = self.bars.width && self.max_scroll.width > 0.0;
        // Where both run, each stops short of the corner the other one passes.
        let corner = thickness + margin;
        let mut bars = Vec::new();
        if vertical {
            let length = rect.height - 2.0 * margin - if horizontal { corner } else { 0.0 };
            let x = if self.bar_at_left {
                rect.x + margin
            } else {
                rect.x + rect.width - margin - thickness
            };
            let track = Rect::new(x, rect.y + margin, thickness, length.max(0.0));
            let thumb = (track.height * rect.height / (rect.height + self.max_scroll.height))
                .max(MIN_THUMB)
                .min(track.height);
            let start =
                track.y + (track.height - thumb) * (self.scroll.height as f32 / self.max_scroll.height).clamp(0.0, 1.0);
            bars.push(ScrollBar {
                axis: Axis::Vertical,
                track,
                thumb: Rect::new(track.x, start, thickness, thumb),
                max: self.max_scroll.height,
                margin,
            });
        }
        if horizontal {
            let length = rect.width - 2.0 * margin - if vertical { corner } else { 0.0 };
            let before = if vertical && self.bar_at_left { corner } else { 0.0 };
            let track = Rect::new(
                rect.x + margin + before,
                rect.y + rect.height - margin - thickness,
                length.max(0.0),
                thickness,
            );
            let thumb = (track.width * rect.width / (rect.width + self.max_scroll.width))
                .max(MIN_THUMB)
                .min(track.width);
            let start =
                track.x + (track.width - thumb) * (self.scroll.width as f32 / self.max_scroll.width).clamp(0.0, 1.0);
            bars.push(ScrollBar {
                axis: Axis::Horizontal,
                track,
                thumb: Rect::new(start, track.y, thumb, thickness),
                max: self.max_scroll.width,
                margin,
            });
        }
        bars
    }

    /// The part of the node that can actually be seen: its rect cut by every clip above it.
    pub fn visible_rect(&self) -> Option<Rect> {
        if !self.visible {
            return None;
        }
        match self.clip {
            Some(clip) => self.rect.intersect(clip),
            None => (!self.rect.is_empty()).then_some(self.rect),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LayoutStats {
    pub nodes: usize,
    /// Times a leaf was asked for its size.
    pub measured_leaves: usize,
    /// Nodes whose box was worked out in this frame; the rest kept the box they had.
    pub solved: usize,
    /// Nodes whose place was worked out in this frame; the rest kept the place they had.
    pub placed: usize,
}

/// Cheap to clone: the nodes, the paint order and the key index are shared with the memory the layout came from.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Layout {
    nodes: Arc<Vec<NodeLayout>>,
    paint_order: Arc<Vec<usize>>,
    #[serde(skip)]
    by_key: Arc<FxHashMap<NodeKey, usize>>,
    #[serde(skip)]
    scrolling: Arc<Vec<usize>>,
    #[serde(skip)]
    hits: Hits,
    #[serde(skip)]
    drawn: DrawnNodes,
    pub stats: LayoutStats,
    pub diagnostics: Diagnostics,
}

/// The visible rectangles of the nodes, topmost first, made by the first hit test of a layout. A pointer event asks
/// several times (the chain under it, the cursor, the hover) and a scan of the whole `NodeLayout`s reads a cache line
/// per node, most of them rows scrolled out of sight.
#[derive(Clone, Debug, Default)]
struct Hits(OnceLock<Arc<[Hit]>>);

#[derive(Clone, Copy, Debug)]
struct Hit {
    visible: Rect,
    index: usize,
    layer: Layer,
    /// Where a node drawn away from its box is drawn; `visible` is then in the node's own coordinates.
    drawn: Option<Drawn>,
}

impl Hit {
    fn contains(&self, point: Point) -> bool {
        match self.drawn {
            None => self.visible.contains(point),
            Some(drawn) => {
                drawn.clip_above.is_none_or(|clip| clip.contains(point)) && self.visible.contains(drawn.back(point))
            }
        }
    }
}

impl PartialEq for Hits {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Where a node is drawn against its box: a point `p` of the box at `p * scale` turned by `angle` degrees clockwise
/// about the origin, plus `(x, y)` (`Style::translate`, `scale` and `rotate` of it and the nodes above), and the clip
/// that holds the moved subtree from outside, which does not move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub scale: f32,
    pub angle: f32,
    pub x: f32,
    pub y: f32,
    pub clip_above: Option<Rect>,
}

impl Drawn {
    pub fn point(&self, point: Point) -> Point {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (x, y) = (point.x * self.scale, point.y * self.scale);
        Point {
            x: x * cos - y * sin + self.x,
            y: x * sin + y * cos + self.y,
        }
    }

    /// The point of the box drawn at `point`.
    pub fn back(&self, point: Point) -> Point {
        let scale = if self.scale == 0.0 { 1.0 } else { self.scale };
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (x, y) = (point.x - self.x, point.y - self.y);
        Point {
            x: (x * cos + y * sin) / scale,
            y: (-x * sin + y * cos) / scale,
        }
    }
}

/// The nodes drawn away from their boxes, by index, once whoever paints the layout said; two layouts of one tree are
/// equal whatever they were told.
#[derive(Clone, Debug, Default)]
struct DrawnNodes(OnceLock<FxHashMap<usize, Drawn>>);

impl PartialEq for DrawnNodes {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Layout {
    pub(crate) fn new(
        nodes: Arc<Vec<NodeLayout>>,
        paint_order: Arc<Vec<usize>>,
        by_key: Arc<FxHashMap<NodeKey, usize>>,
        scrolling: Arc<Vec<usize>>,
        stats: LayoutStats,
        diagnostics: Diagnostics,
    ) -> Self {
        Self {
            nodes,
            paint_order,
            by_key,
            scrolling,
            hits: Hits::default(),
            drawn: DrawnNodes::default(),
            stats,
            diagnostics,
        }
    }

    pub(crate) fn failed(diagnostics: Diagnostics) -> Self {
        Self {
            diagnostics,
            ..Self::default()
        }
    }

    pub fn nodes(&self) -> &[NodeLayout] {
        &self.nodes
    }

    /// No key of the laid out tree is used twice; false for a failed layout, which has no nodes.
    pub fn has_unique_keys(&self) -> bool {
        !self.nodes.is_empty() && self.by_key.len() == self.nodes.len()
    }

    pub fn at(&self, index: usize) -> Option<&NodeLayout> {
        self.nodes.get(index)
    }

    pub fn get(&self, key: &NodeKey) -> Option<&NodeLayout> {
        self.by_key.get(key).and_then(|&index| self.nodes.get(index))
    }

    /// The nodes that scroll on some axis (`Overflow::Scroll`), in tree order.
    pub fn scrolling(&self) -> impl Iterator<Item = &NodeLayout> {
        self.scrolling.iter().filter_map(|&index| self.nodes.get(index))
    }

    /// The indices of the visible nodes from the first painted to the last; the same list for as long as the
    /// order stays, so whoever kept it sees that without reading it.
    pub fn paint_order_indices(&self) -> &Arc<Vec<usize>> {
        &self.paint_order
    }

    /// Visible nodes from the first painted to the last painted.
    pub fn paint_order(&self) -> impl Iterator<Item = &NodeLayout> {
        self.paint_order.iter().filter_map(|&index| self.nodes.get(index))
    }

    /// Every node under the point that the pointer reaches, topmost first. An opaque node (a fill, an image) hides every
    /// node below it except its own ancestors. A popup, a modal (a dialog's backdrop) or
    /// an on-screen keyboard hides every node of a lower layer under it, its own ancestors too: a press or hover on
    /// its background lands on nothing rather than on what lies below.
    pub fn hit_chain(&self, point: Point) -> Vec<&NodeLayout> {
        let mut floor = Layer::Base;
        let mut cover: Option<usize> = None;
        self.hits_under(point)
            .filter(|hit| {
                if hit.layer < floor {
                    return false;
                }
                // What an opaque node paints over is not under the pointer, whatever its layer; only the node's own
                // ancestors stay, so a card with a fill never lets a hover or press through to what lies below it.
                match cover {
                    Some(top) if !self.is_ancestor(hit.index, top) => return false,
                    Some(_) => {}
                    None => {
                        cover = self
                            .nodes
                            .get(hit.index)
                            .filter(|node| node.opaque)
                            .map(|node| node.index);
                    }
                }
                if matches!(hit.layer, Layer::Popup | Layer::Modal | Layer::Keyboard) {
                    floor = floor.max(hit.layer);
                }
                true
            })
            .filter_map(|hit| self.nodes.get(hit.index))
            .collect()
    }

    /// Makes the pointer find the nodes `find` returns where they are drawn rather than in their boxes; asked once,
    /// before the first hit test that needs it. A layout never told finds every node in its box.
    pub fn find_drawn(&self, find: impl FnOnce(&Self) -> Vec<(usize, Drawn)>) -> &Self {
        if self.drawn.0.get().is_none() && self.hits.0.get().is_none() {
            self.drawn.0.get_or_init(|| find(self).into_iter().collect());
        }
        self
    }

    /// Where the node at `index` is drawn against its box, when it is drawn away from it.
    pub fn drawn(&self, index: usize) -> Option<&Drawn> {
        self.drawn.0.get().and_then(|drawn| drawn.get(&index))
    }

    pub fn hit_test(&self, point: Point) -> Option<&NodeLayout> {
        self.hits_under(point).next().and_then(|hit| self.nodes.get(hit.index))
    }

    fn hits_under(&self, point: Point) -> impl Iterator<Item = &Hit> {
        let hits = self.hits.0.get_or_init(|| {
            // Most layouts draw no node away from its box: then no node looks itself up.
            let drawn_nodes = self.drawn.0.get().filter(|drawn| !drawn.is_empty());
            let mut hits = Vec::new();
            for &index in self.paint_order.iter().rev() {
                let Some(node) = self.nodes.get(index) else {
                    continue;
                };
                let drawn = drawn_nodes.and_then(|drawn| drawn.get(&index)).copied();
                let visible = match drawn {
                    // The clip holding the subtree from outside is tested where it stays.
                    Some(drawn) if node.clip == drawn.clip_above => {
                        (node.visible && !node.rect.is_empty()).then_some(node.rect)
                    }
                    _ => node.visible_rect(),
                };
                let Some(visible) = visible else {
                    continue;
                };
                let hit = |visible| Hit {
                    visible,
                    index,
                    layer: node.layer,
                    drawn,
                };
                hits.push(hit(visible));
                let bridge = node
                    .bridge
                    .as_deref()
                    .and_then(|&bridge| node.clip.map_or(Some(bridge), |clip| bridge.intersect(clip)));
                if let Some(bridge) = bridge {
                    hits.push(hit(bridge));
                }
            }
            hits.into()
        });
        hits.iter().filter(move |hit| hit.contains(point))
    }

    /// The topmost node painted over `node` that is neither its ancestor nor its descendant and hides part of it.
    pub fn covered_by(&self, node: &NodeLayout) -> Option<&NodeLayout> {
        let visible = node.visible_rect()?;
        self.paint_order
            .iter()
            .rev()
            .filter_map(|&index| self.nodes.get(index))
            .take_while(|other| other.z > node.z)
            .find(|other| {
                other.opaque
                    && !self.related(node.index, other.index)
                    && other.visible_rect().and_then(|rect| rect.intersect(visible)).is_some()
            })
    }

    fn related(&self, a: usize, b: usize) -> bool {
        self.is_ancestor(a, b) || self.is_ancestor(b, a)
    }

    fn is_ancestor(&self, ancestor: usize, of: usize) -> bool {
        let mut current = self.nodes.get(of).and_then(|node| node.parent);
        while let Some(index) = current {
            if index == ancestor {
                return true;
            }
            current = self.nodes.get(index).and_then(|node| node.parent);
        }
        false
    }
}
