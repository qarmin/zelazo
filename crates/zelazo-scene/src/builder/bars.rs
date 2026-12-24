//! What goes over a node's subtree, its scroll bars and the focus ring of a node that clips: where they go in the list, and what the theme makes the bars look like.

use std::{collections::HashMap, sync::Arc};

use zelazo_ir::{Interaction, Token, tokens::color};
use zelazo_layout::{Axis, Layout, NodeLayout, ScrollBarLook};
use zelazo_theme::{Color, Theme};

use crate::{
    fade::Fade,
    op::{Command, Op, Part},
    turn::Turn,
};

/// The focus ring of a node that clips its content.
pub(crate) struct Ring {
    pub index: usize,
    pub commands: Vec<Arc<Command>>,
}

/// In the order they are painted where they go to the same place: a ring under every scroll bar.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum OverlayKind {
    Ring,
    Bars,
}

/// An overlay goes over everything its node's subtree paints on the same layer: after the last command of the
/// subtree seen so far. A popup in the subtree paints later anyway, above it.
pub(super) fn note_overlays(
    layout: &Layout,
    placed: &NodeLayout,
    end: usize,
    rings: &[Ring],
    overlays_after: &mut HashMap<usize, usize>,
) {
    let mut at = Some(placed.index);
    while let Some(index) = at {
        let Some(node) = layout.nodes().get(index) else {
            break;
        };
        if (node.layer, node.lift) != (placed.layer, placed.lift) {
            break;
        }
        if node.shows_scroll_bar() || rings.iter().any(|ring| ring.index == index) {
            overlays_after.insert(index, end);
        }
        at = node.parent;
    }
}

/// Optional theme tokens of the scroll bars: the thumb's color, its thickness and its distance from the node's edges.
pub const SCROLL_BAR_COLOR: &str = "color.scroll_bar";
pub const SCROLL_BAR_THICKNESS: &str = "space.scroll_bar";
pub const SCROLL_BAR_MARGIN: &str = "space.scroll_bar_margin";
/// Optional: the thumb's color while the pointer is not over the node (its bar or anything inside it); fully transparent hides it.
pub const SCROLL_BAR_IDLE_COLOR: &str = "color.scroll_bar_idle";
/// Optional: the thumb's thickness while the pointer is over the node (a bar that widens when approached).
pub const SCROLL_BAR_HOVER_THICKNESS: &str = "space.scroll_bar_hover";

/// What every scroll bar of a theme looks like: its geometry and the color of its thumb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BarLook {
    pub geometry: ScrollBarLook,
    pub thumb: Color,
    pub idle: Option<Color>,
    pub hover_thickness: Option<f32>,
}

/// Where the theme's scroll bars run and how thick they are; a token the theme does not define keeps the default.
pub fn scroll_bar_look(theme: &Theme) -> ScrollBarLook {
    let default = ScrollBarLook::default();
    let space = |name: &'static str, fallback: f32| {
        theme
            .optional_space(&Token::new(name))
            .filter(|value| value.is_finite() && *value >= 0.0)
            .unwrap_or(fallback)
    };
    ScrollBarLook {
        thickness: space(SCROLL_BAR_THICKNESS, default.thickness),
        margin: space(SCROLL_BAR_MARGIN, default.margin),
    }
}

/// The theme's `color.scroll_bar`, or its text color at 38% without one.
pub(crate) fn bar_look(theme: &Theme) -> BarLook {
    let thumb = theme.optional_color(&Token::new(SCROLL_BAR_COLOR)).unwrap_or_else(|| {
        let base = theme
            .optional_color(&Token::new(color::ON_SURFACE))
            .unwrap_or_else(Color::white);
        Color { a: 96, ..base }
    });
    BarLook {
        geometry: scroll_bar_look(theme),
        thumb,
        idle: theme.optional_color(&Token::new(SCROLL_BAR_IDLE_COLOR)),
        hover_thickness: theme
            .optional_space(&Token::new(SCROLL_BAR_HOVER_THICKNESS))
            .filter(|value| value.is_finite() && *value > 0.0),
    }
}

/// The thumbs of a node's scroll bars, the vertical one first; in a turned subtree (`turn`) they turn with it.
pub(crate) fn scroll_bar_commands<'a>(
    node: &'a NodeLayout,
    look: BarLook,
    turn: Option<&'a Arc<Turn>>,
    hovered: bool,
) -> impl Iterator<Item = Arc<Command>> + 'a {
    let thumb = if hovered {
        look.thumb
    } else {
        look.idle.unwrap_or(look.thumb)
    };
    let geometry = match look.hover_thickness {
        Some(thickness) if hovered => ScrollBarLook {
            thickness,
            ..look.geometry
        },
        _ => look.geometry,
    };
    let bars = if thumb.a == 0 {
        Vec::new()
    } else {
        node.scroll_bars(geometry)
    };
    bars.into_iter().map(move |bar| {
        let mut command = Command::new(
            node.key.clone(),
            match bar.axis {
                Axis::Vertical => Part::VerticalScrollBar,
                Axis::Horizontal => Part::HorizontalScrollBar,
            },
            crate::turn::inner_clip(node.clip, turn),
            Op::Fill {
                rect: bar.thumb,
                radii: crate::Radii::all(geometry.thickness / 2.0),
                color: thumb,
            },
        );
        command.turn = turn.cloned();
        Arc::new(command)
    })
}

/// Whether the bars of a theme look different while the pointer is over their node.
pub fn scroll_bars_follow_pointer(theme: &Theme) -> bool {
    let look = bar_look(theme);
    look.idle.is_some() || look.hover_thickness.is_some()
}

/// The nodes that hold the pointer: the node it scrolls or hovers and everything above it.
pub(crate) fn hover_chain(layout: &Layout, interaction: &Interaction) -> std::collections::HashSet<usize> {
    let mut chain = std::collections::HashSet::new();
    let Some(hover) = interaction.scroller.as_ref().or(interaction.hover.as_ref()) else {
        return chain;
    };
    let mut at = layout.nodes().iter().position(|node| &node.key == hover);
    while let Some(index) = at {
        chain.insert(index);
        at = layout.nodes().get(index).and_then(|node| node.parent);
    }
    chain
}

pub(super) fn add_overlays(
    layout: &Layout,
    theme: &Theme,
    interaction: &Interaction,
    (overlays_after, rings, fades): (&HashMap<usize, usize>, &[Ring], &[Fade]),
    commands: &mut Vec<Arc<Command>>,
) {
    let look = bar_look(theme);
    let chain = hover_chain(layout, interaction);
    let mut places: Vec<(usize, OverlayKind, usize)> = overlays_after
        .iter()
        .flat_map(|(&index, &end)| [(end, OverlayKind::Ring, index), (end, OverlayKind::Bars, index)])
        .collect();
    places.sort_unstable_by(|a, b| b.cmp(a));
    for (end, kind, index) in places {
        let Some(node) = layout.nodes().get(index).filter(|node| node.visible) else {
            continue;
        };
        let over: Vec<Arc<Command>> = match kind {
            OverlayKind::Ring => rings
                .iter()
                .filter(|ring| ring.index == index)
                .flat_map(|ring| ring.commands.iter().cloned())
                .collect(),
            OverlayKind::Bars => {
                let turn = fades.get(index).and_then(|fade| fade.turn.as_ref());
                scroll_bar_commands(node, look, turn, chain.contains(&index)).collect()
            }
        };
        let at = end.min(commands.len());
        commands.splice(at..at, over);
    }
}
