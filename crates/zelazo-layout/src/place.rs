//! Where one node goes in the window, given its solved box and what its parent hands down.

use std::{collections::BTreeMap, sync::Arc};

use zelazo_ir::{
    Anchor, AnchorAlign, AnchorSide, BORDER_WIDTH, Display, Layer, Node, NodeKey, NodePath, Overflow, Placement,
    Position, Primitive, Size, WritingDirection,
};

use crate::{
    engine::{Flat, RawBox},
    geometry::{Rect, UNBOUNDED, round, round_f32},
    result::NodeLayout,
};

/// What placing reads from a node besides its key and its solved box.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Traits {
    /// Bits of the width of the border, zero without one: children that are clipped stay off it.
    border: u32,
    layer: Layer,
    overflow_x: Overflow,
    overflow_y: Overflow,
    hidden: bool,
    faded: bool,
    paints: bool,
    placement: Placement,
    /// `Position::Fixed`: taffy solved its box against the root.
    fixed: bool,
    overhangs: bool,
    shows_overflow: bool,
    direction: Option<WritingDirection>,
}

impl Traits {
    pub(crate) fn of(node: &Node) -> Self {
        Self {
            overhangs: node.overhangs,
            shows_overflow: crate::quality::shows_its_overflow(node),
            direction: node.style.effects.direction,
            layer: node.layer,
            overflow_x: node.layout.overflow_x,
            overflow_y: node.layout.overflow_y,
            hidden: node.layout.display == Display::Hidden,
            border: border_width(node).to_bits(),
            faded: node.style.effects.opacity.is_some_and(|percent| percent < 100),
            paints: node.style.fill.is_some()
                || matches!(
                    node.kind,
                    Primitive::Image(_) | Primitive::Video(_) | Primitive::Canvas(_)
                ),
            placement: node.placement,
            fixed: node.layout.position == Position::Fixed,
        }
    }

    /// What `check_quality` reads of every node under a box that overflows, so it does not fetch the nodes again.
    pub(crate) fn clips(self) -> bool {
        self.overflow_x != Overflow::Visible || self.overflow_y != Overflow::Visible
    }

    pub(crate) fn overhangs(self) -> bool {
        self.overhangs
    }

    pub(crate) fn shows_overflow(self) -> bool {
        self.shows_overflow
    }
}

fn border_width(node: &Node) -> f32 {
    match (&node.style.border, node.style.effects.border_width) {
        (None, _) => 0.0,
        (Some(_), None) => BORDER_WIDTH,
        (Some(_), Some(width)) => width.0.max(0.0),
    }
}

/// What a node hands down to its children besides its own `NodeLayout`: where its content starts (unrounded and
/// unscrolled), how far the scrolling of it and its ancestors moved it, its own clip and whether it is seen through.
#[derive(Clone, Copy, Default)]
pub(crate) struct Context {
    x: f64,
    y: f64,
    scroll_x: f64,
    scroll_y: f64,
    own_clip: Option<Rect>,
    /// Its own or an ancestor's opacity is under 100, so it hides nothing behind it.
    faded: bool,
    /// Its text runs from the right, by its own direction or an ancestor's.
    from_right: bool,
    /// The rectangle of the root: what `Placement::KeptInWindow` keeps a node in.
    window: Rect,
    /// The solved size of the node, which a child anchored to it is placed by.
    size: Size<f32>,
}

pub(crate) fn rect_bits(rect: Rect) -> [u32; 4] {
    [
        rect.x.to_bits(),
        rect.y.to_bits(),
        rect.width.to_bits(),
        rect.height.to_bits(),
    ]
}

impl Context {
    pub(crate) fn same(&self, other: &Self) -> bool {
        self.x.to_bits() == other.x.to_bits()
            && self.y.to_bits() == other.y.to_bits()
            && self.scroll_x.to_bits() == other.scroll_x.to_bits()
            && self.scroll_y.to_bits() == other.scroll_y.to_bits()
            && self.own_clip.map(rect_bits) == other.own_clip.map(rect_bits)
            && self.faded == other.faded
            && self.from_right == other.from_right
            && rect_bits(self.window) == rect_bits(other.window)
            && self.size.width.to_bits() == other.size.width.to_bits()
            && self.size.height.to_bits() == other.size.height.to_bits()
    }

    /// The two differ at most in how far the scrolling above moved them.
    pub(crate) fn same_but_scroll(&self, other: &Self) -> bool {
        Self {
            scroll_x: other.scroll_x,
            scroll_y: other.scroll_y,
            ..*self
        }
        .same(other)
    }
}

pub(crate) fn has_range(range: Size<f32>) -> bool {
    range.width > 0.0 || range.height > 0.0
}

/// How far a node scrolls: its overflow along the axes that scroll, none along those that only clip or show it.
pub(crate) fn scroll_range(max_scroll: Size<f32>, scrolls: Size<bool>) -> Size<f32> {
    Size {
        width: if scrolls.width { max_scroll.width } else { 0.0 },
        height: if scrolls.height { max_scroll.height } else { 0.0 },
    }
}

fn clamp_scroll(offset: f64, max: f32) -> f64 {
    if offset.is_finite() {
        offset.clamp(0.0, f64::from(max.max(0.0)))
    } else {
        0.0
    }
}

/// How far a span of `size` from `start` moves to lie in `low..low + length`; one longer than that keeps its start in.
fn into_window(start: f64, size: f32, low: f32, length: f32) -> f64 {
    let (size, low, high) = (f64::from(size), f64::from(low), f64::from(low + length));
    if start + size > high {
        (high - size).max(low) - start
    } else if start < low {
        low - start
    } else {
        0.0
    }
}

/// Where a box of `size` floating against `around` starts in the window: on the anchor's side, or the opposite one
/// when the window cuts it there and leaves more room on the other, slid along the side into the window; one that
/// fits on neither side is slid into the window over the anchor, or cut to the larger room with `Anchor::fit`; the
/// size it takes.
fn anchored(anchor: Anchor, around: Rect, size: Size<f32>, window: Rect) -> ((f64, f64), Size<f32>) {
    let margin = anchor.margin.max(0.0);
    let area = Rect::new(
        window.x + margin,
        window.y + margin,
        (window.width - 2.0 * margin).max(0.0),
        (window.height - 2.0 * margin).max(0.0),
    );
    let vertical = anchor.side.is_vertical();
    let pick = |rect: Rect| {
        if vertical {
            (rect.y, rect.height, rect.x, rect.width)
        } else {
            (rect.x, rect.width, rect.y, rect.height)
        }
    };
    let (start, length, cross, cross_length) = pick(around);
    let (area_start, area_length, area_cross, area_cross_length) = pick(area);
    let (along, across) = if vertical {
        (size.height, size.width)
    } else {
        (size.width, size.height)
    };
    let (start, length, along) = (f64::from(start), f64::from(length), f64::from(along));
    let (area_start, area_end, gap) = (
        f64::from(area_start),
        f64::from(area_start + area_length),
        f64::from(anchor.gap),
    );
    let after = area_end - (start + length + gap);
    let before = start - gap - area_start;
    let after_side = matches!(anchor.side, AnchorSide::Bottom | AnchorSide::Right);
    let (room, other_room) = if after_side { (after, before) } else { (before, after) };
    let (along, across) = if anchor.fit {
        (along.min(room.max(other_room).max(0.0)), across.min(area_cross_length))
    } else {
        (along, across)
    };
    let flips = along > room && other_room > room;
    let main = if after_side == flips {
        start - gap - along
    } else {
        start + length + gap
    };
    let main = if along > room.max(other_room) {
        main + into_window(main, along as f32, area_start as f32, area_length)
    } else {
        main
    };
    let free = f64::from(cross_length) - f64::from(across);
    let cross = f64::from(cross)
        + match anchor.align {
            AnchorAlign::Start => 0.0,
            AnchorAlign::Center => free / 2.0,
            AnchorAlign::End => free,
        };
    let cross = cross + into_window(cross, across, area_cross, area_cross_length);
    let along = along as f32;
    if vertical {
        (
            (cross, main),
            Size {
                width: across,
                height: along,
            },
        )
    } else {
        (
            (main, cross),
            Size {
                width: along,
                height: across,
            },
        )
    }
}

fn merge_clips(inherited: Option<Rect>, parent_own: Option<Rect>) -> Option<Rect> {
    match (inherited, parent_own) {
        (Some(a), Some(b)) => Some(a.intersect(b).unwrap_or_default()),
        (a, b) => a.or(b),
    }
}

/// Where a clipping node lets its children paint: its rectangle without the border, like the padding box in CSS.
fn own_clip(rect: Rect, inset: f32, overflow_x: Overflow, overflow_y: Overflow) -> Option<Rect> {
    let (clip_x, clip_y) = (overflow_x != Overflow::Visible, overflow_y != Overflow::Visible);
    if !clip_x && !clip_y {
        return None;
    }
    let (x, width) = if clip_x {
        (rect.x + inset, (rect.width - 2.0 * inset).max(0.0))
    } else {
        (-UNBOUNDED / 2.0, UNBOUNDED)
    };
    let (y, height) = if clip_y {
        (rect.y + inset, (rect.height - 2.0 * inset).max(0.0))
    } else {
        (-UNBOUNDED / 2.0, UNBOUNDED)
    };
    Some(Rect::new(x, y, width, height))
}

pub(crate) struct Input<'a> {
    pub(crate) index: usize,
    pub(crate) entry: &'a Flat<'a>,
    pub(crate) traits: Traits,
    pub(crate) raw: &'a RawBox,
    pub(crate) path: Arc<NodePath>,
    pub(crate) z: usize,
}

/// Everything of a `NodeLayout` that its box and its parent decide, the node's own name and rank aside.
struct Spot {
    rect: Rect,
    bridge: Option<Box<Rect>>,
    clip: Option<Rect>,
    max_scroll: Size<f32>,
    scroll: Size<f32>,
    lead: Size<f32>,
    scrolls: Size<bool>,
    bars: Size<bool>,
    bar_at_left: bool,
    layer: Layer,
    lift: u8,
    visible: bool,
    opaque: bool,
}

pub(crate) fn place(
    input: Input<'_>,
    parent: Option<(&NodeLayout, &Context)>,
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
) -> (NodeLayout, Context) {
    let Input {
        index,
        entry,
        traits,
        raw,
        path,
        z,
    } = input;
    let (spot, context) = spot(&entry.node.key, traits, raw, parent, scroll);
    let placed = NodeLayout {
        index,
        key: entry.node.key.clone(),
        path,
        parent: entry.parent,
        rect: spot.rect,
        bridge: spot.bridge,
        exact_width: raw.size.width,
        clip: spot.clip,
        max_scroll: spot.max_scroll,
        scroll: spot.scroll,
        lead: spot.lead,
        scrolls: spot.scrolls,
        bars: spot.bars,
        bar_at_left: spot.bar_at_left,
        layer: spot.layer,
        lift: spot.lift,
        visible: spot.visible,
        opaque: spot.opaque,
        z,
    };
    (placed, context)
}

/// Places again a node that is what it was, under the same parent, with the same box: only what its parent hands
/// down changed (mostly a scroll above it). Its key, path and rank stay; the rest comes out as `place` makes it.
pub(crate) fn place_again(
    node: &mut NodeLayout,
    traits: Traits,
    raw: &RawBox,
    parent: Option<(&NodeLayout, &Context)>,
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
) -> Context {
    let (spot, context) = spot(&node.key, traits, raw, parent, scroll);
    node.rect = spot.rect;
    node.bridge = spot.bridge;
    node.exact_width = raw.size.width;
    node.clip = spot.clip;
    node.max_scroll = spot.max_scroll;
    node.scroll = spot.scroll;
    node.lead = spot.lead;
    node.scrolls = spot.scrolls;
    node.bars = spot.bars;
    node.bar_at_left = spot.bar_at_left;
    node.layer = spot.layer;
    node.lift = spot.lift;
    node.visible = spot.visible;
    node.opaque = spot.opaque;
    context
}

/// Places again a node that is what it was, under a parent whose place only the scrolling above it moved: the node
/// moves by the same scroll, keeps its clip, layer and visibility, and hands down the context `spot` would. `None`
/// for a node kept in the window or anchored, whose place the scroll also decides, else whether the clip it hands down stayed.
/// Only for a node with nowhere to scroll.
pub(crate) fn shift(node: &mut NodeLayout, traits: Traits, context: &mut Context, above: &Context) -> Option<bool> {
    if !traits.placement.is_flow() || traits.fixed {
        return None;
    }
    let rect = Rect::new(
        (round(context.x) - above.scroll_x) as f32,
        (round(context.y) - above.scroll_y) as f32,
        node.rect.width,
        node.rect.height,
    );
    node.rect = rect;
    context.scroll_x = above.scroll_x;
    context.scroll_y = above.scroll_y;
    let clip = own_clip(
        rect,
        f32::from_bits(traits.border),
        traits.overflow_x,
        traits.overflow_y,
    );
    let same_clip = clip.map(rect_bits) == context.own_clip.map(rect_bits);
    context.own_clip = clip;
    Some(same_clip)
}

fn spot(
    key: &NodeKey,
    traits: Traits,
    raw: &RawBox,
    parent: Option<(&NodeLayout, &Context)>,
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
) -> (Spot, Context) {
    let above = parent.map_or_default(|(_, context)| *context);
    let parent = parent.map(|(node, _)| node);
    // Taffy's rounding: edges rounded where they are in the whole unscrolled content, so sizes stay whole and
    // neighbours never overlap; scrolling then moves everything by the same amount.
    let (mut x, mut y) = (above.x + f64::from(raw.location.x), above.y + f64::from(raw.location.y));
    if traits.fixed && parent.is_some() {
        x = f64::from(above.window.x) + f64::from(raw.location.x) + above.scroll_x;
        y = f64::from(above.window.y) + f64::from(raw.location.y) + above.scroll_y;
    }
    let mut size = raw.size;
    // A box floating against an anchor that scrolled out of its clip goes with it, as a popup of a list row does.
    let mut anchor_out_of_view = false;
    match (traits.placement, parent) {
        (Placement::KeptInWindow, Some(_)) => {
            let window = above.window;
            // Bigger than the window, it is cut to it and its content scrolls (with `Overflow::Scroll`): a long menu.
            size.width = raw.size.width.min(window.width.max(0.0));
            size.height = raw.size.height.min(window.height.max(0.0));
            x += into_window(x - above.scroll_x, size.width, window.x, window.width);
            y += into_window(y - above.scroll_y, size.height, window.y, window.height);
        }
        (Placement::Anchored(anchor), Some(around)) => {
            let ((screen_x, screen_y), fitted) = anchored(anchor, around.rect, raw.size, above.window);
            size = fitted;
            anchor_out_of_view = around.clip.is_some_and(|clip| around.rect.intersect(clip).is_none());
            x = screen_x + above.scroll_x;
            y = screen_y + above.scroll_y;
        }
        _ => {}
    }
    let (left, top) = (round(x), round(y));
    let right = round(x + f64::from(size.width));
    let bottom = round(y + f64::from(size.height));
    let rect = Rect::new(
        (left - above.scroll_x) as f32,
        (top - above.scroll_y) as f32,
        (right - left) as f32,
        (bottom - top) as f32,
    );
    let clip = if traits.layer == Layer::Base {
        merge_clips(parent.and_then(|p| p.clip), above.own_clip)
    } else {
        None
    };
    let mut max_scroll = Size {
        width: round_f32(raw.max_scroll.width),
        height: round_f32(raw.max_scroll.height),
    };
    if size != raw.size {
        // A box `Anchor::fit` or the window cut scrolls by what it lost.
        max_scroll.width += (round(x + f64::from(raw.size.width)) - right) as f32;
        max_scroll.height += (round(y + f64::from(raw.size.height)) - bottom) as f32;
    }
    let scrolls = Size {
        width: matches!(traits.overflow_x, Overflow::Scroll | Overflow::ScrollHidden),
        height: matches!(traits.overflow_y, Overflow::Scroll | Overflow::ScrollHidden),
    };
    let range = scroll_range(max_scroll, scrolls);
    // Only a node with somewhere to scroll looks its offset up: any offset of the others clamps to zero.
    let own_scroll = if has_range(range) {
        let (scroll_x, scroll_y) = scroll.get(key).copied().unwrap_or_default();
        (
            clamp_scroll(scroll_x, range.width),
            clamp_scroll(scroll_y, range.height),
        )
    } else {
        (0.0, 0.0)
    };
    let before = |reversed: bool, scrolls: bool, reach: f32| if reversed && scrolls { round_f32(reach) } else { 0.0 };
    let lead = Size {
        width: before(raw.reversed.width, scrolls.width, raw.max_scroll.width),
        height: before(raw.reversed.height, scrolls.height, raw.max_scroll.height),
    };
    let inset = f32::from_bits(traits.border);
    let faded = above.faded || traits.faded;
    let from_right = traits
        .direction
        .map_or(above.from_right, |direction| direction == WritingDirection::Rtl);
    let context = Context {
        x,
        y,
        scroll_x: above.scroll_x + own_scroll.0 - f64::from(lead.width),
        scroll_y: above.scroll_y + own_scroll.1 - f64::from(lead.height),
        own_clip: own_clip(rect, inset, traits.overflow_x, traits.overflow_y),
        faded,
        from_right,
        window: if parent.is_some() { above.window } else { rect },
        size,
    };
    let bridge = match (traits.placement, parent) {
        (Placement::Anchored(anchor), Some(around)) if anchor.bridge => {
            between(rect, around.rect, anchor.side.is_vertical()).map(Box::new)
        }
        _ => None,
    };
    let spot = Spot {
        rect,
        bridge,
        clip,
        max_scroll,
        scroll: Size {
            width: own_scroll.0 as f32,
            height: own_scroll.1 as f32,
        },
        lead,
        scrolls,
        bars: Size {
            width: traits.overflow_x == Overflow::Scroll,
            height: traits.overflow_y == Overflow::Scroll,
        },
        bar_at_left: from_right,
        layer: parent.map_or(traits.layer, |p| p.layer.max(traits.layer)),
        lift: parent.map_or(0, |p| {
            p.lift
                .saturating_add(u8::from(traits.layer != Layer::Base && traits.layer <= p.layer))
        }),
        visible: parent.is_none_or(|p| p.visible) && !traits.hidden && !anchor_out_of_view,
        opaque: !faded && traits.paints,
    };
    (spot, context)
}

/// The strip between a box and its anchor across the box's side facing it, when they lie apart on the anchor's axis.
fn between(rect: Rect, anchor: Rect, vertical: bool) -> Option<Rect> {
    let strip = if vertical {
        if rect.y >= anchor.bottom() {
            Rect::new(rect.x, anchor.bottom(), rect.width, rect.y - anchor.bottom())
        } else {
            Rect::new(rect.x, rect.bottom(), rect.width, anchor.y - rect.bottom())
        }
    } else if rect.x >= anchor.right() {
        Rect::new(anchor.right(), rect.y, rect.x - anchor.right(), rect.height)
    } else {
        Rect::new(rect.right(), rect.y, anchor.x - rect.right(), rect.height)
    };
    (strip.width > 0.0 && strip.height > 0.0).then_some(strip)
}
