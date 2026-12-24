//! A scrolling widget whose edges fade out where there is more to scroll to.

use zelazo_app::{Element, ViewCx};
use zelazo_ir::{
    BORDER_WIDTH, Dimension, Display, Edges, LayoutStyle, NodeKey, Overflow, Position, REVEAL_ROOM, RevealFocus, Role,
    Size,
};
use zelazo_layout::SCROLL_BAR;

/// How far from its edge the content fades, in a widget large enough: what is revealed stands clear of it.
const REACH: f32 = REVEAL_ROOM;
/// The most of the widget that one edge fades.
const MOST_OF_WIDGET: f32 = 1.0 / 3.0;
const SCROLL_BAR_ROOM: f32 = SCROLL_BAR + 4.0;

#[derive(Clone, Copy)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    const fn suffix(self) -> &'static str {
        match self {
            Self::Left => "-fade-left",
            Self::Right => "-fade-right",
            Self::Top => "-fade-top",
            Self::Bottom => "-fade-bottom",
        }
    }

    const fn vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }

    const fn at_start(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }
}

/// `scrolled` (a node that scrolls: a bar of tabs, a `virtual_list`) in the box `<key>-edges`, which paints `background`, the
/// color token of what lies under the content, over each edge that hides more of it. The nearer the end, the fainter the
/// fade, so the last step of a scroll uncovers the edge without a jump. A node
/// it scrolls to (`Element::reveals_focus`) comes clear of the fade. Made for a band without a scroll bar, where nothing
/// else says that it goes on.
///
/// The view is built again on every step of the scroll, as by any reader of [`ViewCx::scroll`].
pub fn fading_edges<Msg>(cx: &ViewCx, scrolled: Element<Msg>, background: &str) -> Element<Msg> {
    let layout = &scrolled.node().layout;
    if layout.display == Display::Hidden {
        return scrolled;
    }
    let key = scrolled.node().key.clone();
    let border = if scrolled.node().style.border.is_some() {
        BORDER_WIDTH
    } else {
        0.0
    };
    let (across, down) = (layout.overflow_x, layout.overflow_y);
    let outer = outer_layout(layout);
    let fades = fades(cx, &key, (across, down), border, background);
    let scrolled = scrolled.map_node(|mut node| {
        node.layout = inner_layout(node.layout);
        if node.reveal_focus == RevealFocus::Nearest {
            node.reveal_focus = RevealFocus::NearestWithRoom;
        }
        node
    });
    Element::container(NodeKey::joined(key.as_str(), "-edges"))
        .layout(outer)
        .child(scrolled)
        .with_children(fades)
}

const fn scrolls(overflow: Overflow) -> bool {
    matches!(overflow, Overflow::Scroll | Overflow::ScrollHidden)
}

/// The place and the size of the widget, taken over by the box around it.
fn outer_layout(layout: &LayoutStyle) -> LayoutStyle {
    let least = |size: Dimension, overflow: Overflow| match size {
        // What scrolls may be smaller than its content, and so may the box around it.
        Dimension::Auto if scrolls(overflow) => Dimension::Px(0.0),
        size => size,
    };
    LayoutStyle {
        margin: layout.margin,
        size: layout.size,
        min_size: Size {
            width: least(layout.min_size.width, layout.overflow_x),
            height: least(layout.min_size.height, layout.overflow_y),
        },
        max_size: layout.max_size,
        grow: layout.grow,
        shrink: layout.shrink,
        basis: layout.basis,
        align_self: layout.align_self,
        position: layout.position,
        inset: layout.inset,
        aspect_ratio: layout.aspect_ratio,
        ..LayoutStyle::default()
    }
}

/// The widget filling that box.
fn inner_layout(layout: LayoutStyle) -> LayoutStyle {
    let plain = LayoutStyle::default();
    LayoutStyle {
        margin: plain.margin,
        size: plain.size,
        min_size: Size {
            width: Dimension::Px(0.0),
            height: plain.min_size.height,
        },
        max_size: plain.max_size,
        grow: 1.0,
        shrink: 1.0,
        basis: plain.basis,
        align_self: None,
        position: plain.position,
        inset: plain.inset,
        aspect_ratio: None,
        ..layout
    }
}

fn fades<Msg>(
    cx: &ViewCx,
    key: &NodeKey,
    (across, down): (Overflow, Overflow),
    border: f32,
    background: &str,
) -> Vec<Element<Msg>> {
    let (Some(shown), Some(content)) = (cx.viewport(key.as_str()), cx.content(key.as_str())) else {
        return Vec::new();
    };
    let offset = cx.scroll(key.as_str());
    let axes = [
        (
            across,
            [Edge::Left, Edge::Right],
            offset.x as f32,
            shown.width,
            content.width,
        ),
        (
            down,
            [Edge::Top, Edge::Bottom],
            offset.y as f32,
            shown.height,
            content.height,
        ),
    ];
    let bar = |overflow: Overflow, beyond: bool| {
        if overflow == Overflow::Scroll && beyond {
            SCROLL_BAR_ROOM
        } else {
            0.0
        }
    };
    let bars = (
        bar(across, content.width > shown.width),
        bar(down, content.height > shown.height),
    );
    axes.into_iter()
        .filter(|(overflow, ..)| scrolls(*overflow))
        .flat_map(|(_, edges, offset, shown, content)| {
            let reach = REACH.min(shown * MOST_OF_WIDGET);
            let hidden = [offset, content - shown - offset];
            edges.into_iter().zip(hidden).filter_map(move |(edge, hidden)| {
                let strength = (hidden / reach).clamp(0.0, 1.0);
                let percent = (strength * 100.0).round() as u8;
                (percent > 0).then_some((edge, percent, reach))
            })
        })
        .map(|(edge, percent, reach)| fade(key, edge, (percent, reach), (border, bars), background))
        .collect()
}

fn fade<Msg>(
    key: &NodeKey,
    edge: Edge,
    (percent, reach): (u8, f32),
    (border, (bar_below, bar_beside)): (f32, (f32, f32)),
    background: &str,
) -> Element<Msg> {
    let (covering, clear) = (format!("{background}/{percent}"), format!("{background}/0"));
    let (from, to) = if edge.at_start() {
        (covering, clear)
    } else {
        (clear, covering)
    };
    let along = Dimension::Px(reach);
    let inset = Edges {
        left: (!matches!(edge, Edge::Right)).then_some(border),
        right: (!matches!(edge, Edge::Left)).then_some(if edge.vertical() { border + bar_beside } else { border }),
        top: (!matches!(edge, Edge::Bottom)).then_some(border),
        bottom: (!matches!(edge, Edge::Top)).then_some(if edge.vertical() { border } else { border + bar_below }),
    };
    let size = if edge.vertical() {
        Size {
            width: Dimension::Auto,
            height: along,
        }
    } else {
        Size {
            width: along,
            height: Dimension::Auto,
        }
    };
    Element::gradient(NodeKey::joined(key.as_str(), edge.suffix()), from, to, edge.vertical())
        .role(Role::Group)
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset,
            size,
            ..LayoutStyle::default()
        })
}
