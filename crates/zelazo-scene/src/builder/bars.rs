//! The scroll bars of a scene: where their thumbs go in the list and what the theme makes them look like.

use std::collections::HashMap;
use std::sync::Arc;

use zelazo_ir::Token;
use zelazo_ir::tokens::color;
use zelazo_layout::{Axis, Layout, NodeLayout, ScrollBarLook};
use zelazo_theme::{Color, Theme};

use crate::fade::Fade;
use crate::op::{Command, Op, Part};
use crate::turn::Turn;

/// A scroll bar goes over everything its node's subtree paints on the same layer: after the last command of the
/// subtree seen so far. A popup in the subtree paints later anyway, above the bar.
pub(super) fn note_scroll_bars(
    layout: &Layout,
    placed: &NodeLayout,
    end: usize,
    bars_after: &mut HashMap<usize, usize>,
) {
    let mut at = Some(placed.index);
    while let Some(index) = at {
        let Some(node) = layout.nodes().get(index) else {
            break;
        };
        if node.layer != placed.layer {
            break;
        }
        if node.shows_scroll_bar() {
            bars_after.insert(index, end);
        }
        at = node.parent;
    }
}

/// Optional theme tokens of the scroll bars: the thumb's color, its thickness and its distance from the node's edges.
pub const SCROLL_BAR_COLOR: &str = "color.scroll_bar";
pub const SCROLL_BAR_THICKNESS: &str = "space.scroll_bar";
pub const SCROLL_BAR_MARGIN: &str = "space.scroll_bar_margin";

/// What every scroll bar of a theme looks like: its geometry and the color of its thumb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BarLook {
    pub geometry: ScrollBarLook,
    pub thumb: Color,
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
    }
}

/// The thumbs of a node's scroll bars, the vertical one first.
/// The thumbs of a node's scroll bars; in a turned subtree (`turn`) they turn with it.
pub(crate) fn scroll_bar_commands<'a>(
    node: &'a NodeLayout,
    look: BarLook,
    turn: Option<&'a Arc<Turn>>,
) -> impl Iterator<Item = Arc<Command>> + 'a {
    node.scroll_bars(look.geometry).into_iter().map(move |bar| {
        let mut command = Command::new(
            node.key.clone(),
            match bar.axis {
                Axis::Vertical => Part::VerticalScrollBar,
                Axis::Horizontal => Part::HorizontalScrollBar,
            },
            crate::turn::inner_clip(node.clip, turn),
            Op::Fill {
                rect: bar.thumb,
                radii: crate::Radii::all(look.geometry.thickness / 2.0),
                color: look.thumb,
            },
        );
        command.turn = turn.cloned();
        Arc::new(command)
    })
}

pub(super) fn add_scroll_bars(
    layout: &Layout,
    theme: &Theme,
    (bars_after, fades): (&HashMap<usize, usize>, &[Fade]),
    commands: &mut Vec<Arc<Command>>,
) {
    let look = bar_look(theme);
    let mut places: Vec<(usize, usize)> = bars_after.iter().map(|(index, end)| (*end, *index)).collect();
    places.sort_unstable_by(|a, b| b.cmp(a));
    for (end, index) in places {
        let Some(node) = layout.nodes().get(index).filter(|node| node.visible) else {
            continue;
        };
        let turn = fades.get(index).and_then(|fade| fade.turn.as_ref());
        let bars: Vec<Arc<Command>> = scroll_bar_commands(node, look, turn).collect();
        let at = end.min(commands.len());
        commands.splice(at..at, bars);
    }
}
