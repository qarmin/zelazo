use std::mem::replace;

use zelazo_app::{Element, HintPoint, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, Layer, LayoutStyle, Node, NodeKey, Position, Primitive, Role, Size, Style,
    TextContent, TextOverflow, Token, WritingDirection,
    tokens::{color, elevation, motion, radius, typography},
};

use crate::{
    direction::under,
    style::{boxed, token},
};

const TOOLTIP_HEIGHT: f32 = 24.0;
const GAP: f32 = 4.0;
/// The text of a hint that would be wider goes on in the next line.
const WIDEST_TEXT: f32 = 480.0;
/// From the first and the last of several lines to the edge of the hint; one alone stands in the middle of its height.
const LINES_FROM_EDGE: f32 = 2.0;
/// Of an element higher than this the hint stands at the pointer: its edge may be far away.
const TALL: f32 = 64.0;
/// Of an element wider than this it begins near the pointer.
const WIDE: f32 = 240.0;
/// How far before the pointer it then begins.
const BEFORE_POINTER: f32 = 32.0;
/// How much narrower than its text a box may be that shows it whole.
const ROUNDING: f32 = 0.5;
/// What the arrow of the pointer covers under its tip.
const POINTER_HEIGHT: f32 = 20.0;

/// `element` with a short hint under it once the pointer has rested on it for [`zelazo_app::TOOLTIP_DELAY_MS`], or while
/// the keyboard has moved the focus to it, above everything else; see [`ViewCx::shows_hint`]. The box around both
/// stands where the element would alone, also when that is placed in its parent or takes the rest of it. The element may be anything:
/// a disabled button (why it is), a label, a box around other controls; under one that is wide or high (a row across the
/// window, a picture) the hint stands by the pointer. A long text is broken into lines. `key` names the nodes of the hint.
pub fn with_tooltip<Msg>(cx: &ViewCx, key: &str, element: Element<Msg>, text: impl Into<String>) -> Element<Msg> {
    let text = text.into();
    hinted(cx, key, element, &text, |text| {
        let layout = LayoutStyle {
            min_size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(cx.line_box(TOOLTIP_HEIGHT)),
            },
            max_size: Size {
                width: Dimension::Px(cx.window_size().0.min(cx.beside_text(WIDEST_TEXT))),
                height: Dimension::Auto,
            },
            padding: Edges::symmetric(LINES_FROM_EDGE, cx.space(Space::Sm)),
            align_items: Align::Center,
            ..LayoutStyle::default()
        };
        let caption = Style {
            typography: Some(token(typography::CAPTION)),
            ..Style::default()
        };
        let text = Element::text(NodeKey::joined(key, "-tooltip-text"), text.to_owned())
            .style(caption.text_overflow(TextOverflow::BreakWords));
        (layout, text)
    })
}

/// `element` with the whole of the text `rested` ([`ViewCx::rested_text`]) in it as its hint, when its box is too
/// narrow for it.
pub(crate) fn with_whole_text<Msg>(cx: &ViewCx, rested: Option<&str>, element: Element<Msg>) -> Element<Msg> {
    // In a scope of its own within this one the text has its whole key already.
    let names = rested.map(|key| [NodeKey::new(key), cx.key(key)]);
    let found = (names.iter().flatten()).find_map(|key| Some((key, shortened(cx, element.node().find(key)?)?)));
    let Some((key, whole)) = found else {
        return element;
    };
    element.map_node(|mut node| {
        if let Some(text) = node.find_mut(key) {
            let alone = Element::<()>::container(key.clone()).map_node(|empty| replace(text, empty));
            *text = with_tooltip(cx, key.as_str(), alone, whole).node().clone();
        }
        node
    })
}

/// The whole of a text of one line that the last layout had no room for.
fn shortened(cx: &ViewCx, text: &Node) -> Option<String> {
    let Primitive::Text(TextContent::Literal(whole)) = &text.kind else {
        return None;
    };
    let has_its_own = text.description.is_some();
    if has_its_own {
        return None;
    }
    let set_in = text.style.typography.as_ref().map_or(typography::BODY, Token::as_str);
    let room = cx.wrap_width(text.key.as_str())?;
    (cx.text_width(whole, set_in)? > room + ROUNDING).then(|| whole.clone())
}

/// [`with_tooltip`] with a view of its own in the hint, built only while it shows: a name with the keys of its
/// shortcut, a picture, a few lines. `description` says it to a screen reader. The pointer cannot go into the hint, so
/// nothing in it can be pressed.
pub fn with_rich_tooltip<Msg>(
    cx: &ViewCx,
    key: &str,
    element: Element<Msg>,
    description: impl Into<String>,
    content: impl FnOnce() -> Element<Msg>,
) -> Element<Msg> {
    let layout = LayoutStyle {
        padding: Edges::all(cx.space(Space::Sm)),
        ..LayoutStyle::default()
    };
    hinted(cx, key, element, &description.into(), |_| (layout, content()))
}

fn hinted<Msg>(
    cx: &ViewCx,
    key: &str,
    element: Element<Msg>,
    description: &str,
    content: impl FnOnce(&str) -> (LayoutStyle, Element<Msg>),
) -> Element<Msg> {
    let shows = cx.shows_hint(element.node().key.as_str());
    let spot = cx
        .hint_point(element.node().key.as_str())
        .and_then(|point| spot(cx, point));
    let mut place = LayoutStyle::default();
    let element = element.map_node(|mut node| {
        node.description = Some(Box::new(description.to_owned().into()));
        place = take_place(&mut node.layout);
        node
    });
    let anchor = Element::container(NodeKey::joined(key, "-tooltip-anchor"))
        .layout(place)
        .child(element);
    if !shows {
        return anchor;
    }
    let mut style = boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM);
    style.effects.elevation = Some(token(elevation::LOW));
    style.effects.motion = Some(token(motion::QUICK));
    let (layout, content) = content(description);
    let hint = Element::new(NodeKey::joined(key, "-tooltip"), Role::Tooltip)
        .layer(Layer::Tooltip)
        .layout(layout)
        .style(style)
        // Under what it is anchored to, or over it near the bottom of the window.
        .anchored(under(cx, GAP))
        .child(content);
    match spot {
        Some(spot) => anchor.child(
            Element::container(NodeKey::joined(key, "-tooltip-spot"))
                .layout(spot)
                .overhangs()
                .child(hint),
        ),
        None => anchor.child(hint),
    }
}

/// The layout of a box around an element that stands where the element would alone: what it says of its place in its
/// parent goes over to the box, which it then fills.
fn take_place(layout: &mut LayoutStyle) -> LayoutStyle {
    let LayoutStyle {
        position,
        inset,
        grow,
        shrink,
        basis,
        align_self,
        grid,
        ..
    } = LayoutStyle::default();
    let fills = layout.position == Position::Absolute || layout.grow > 0.0;
    let place = LayoutStyle {
        direction: FlexDirection::Column,
        position: replace(&mut layout.position, position),
        inset: replace(&mut layout.inset, inset),
        grow: replace(&mut layout.grow, if fills { 1.0 } else { grow }),
        shrink: replace(&mut layout.shrink, shrink),
        basis: replace(&mut layout.basis, basis),
        align_self: replace(&mut layout.align_self, align_self),
        grid: replace(&mut layout.grid, grid),
        size: Size {
            width: share_of_parent(&mut layout.size.width),
            height: share_of_parent(&mut layout.size.height),
        },
        ..LayoutStyle::default()
    };
    // A box that takes the rest of its parent may be smaller than what is in it.
    if place.grow > 0.0 {
        LayoutStyle {
            min_size: layout.min_size,
            ..place
        }
    } else {
        place
    }
}

/// A share of the parent is one of the box's parent, and the element is as large as the box.
fn share_of_parent(size: &mut Dimension) -> Dimension {
    match *size {
        Dimension::Percent(_) => replace(size, Dimension::Percent(100.0)),
        _ => Dimension::Auto,
    }
}

/// The part of a large element at the pointer that its hint is anchored to instead of the whole; `None` for one that is
/// small enough for the hint to be near anyway.
fn spot(cx: &ViewCx, point: HintPoint) -> Option<LayoutStyle> {
    let (tall, wide) = (point.height > TALL, point.width > WIDE);
    if !tall && !wide {
        return None;
    }
    // The box around the element may be wider than it, and the element stands where the box begins.
    let (left, right) = match cx.direction() {
        WritingDirection::Ltr if wide => (Some((point.x - BEFORE_POINTER).max(0.0)), None),
        WritingDirection::Rtl if wide => (None, Some((point.width - point.x - BEFORE_POINTER).max(0.0))),
        WritingDirection::Ltr => (Some(0.0), None),
        WritingDirection::Rtl => (None, Some(0.0)),
    };
    let (y, height) = if tall {
        (point.y, POINTER_HEIGHT)
    } else {
        (0.0, point.height)
    };
    Some(LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left,
            right,
            top: Some(y),
            ..Edges::default()
        },
        size: Size {
            width: Dimension::Px(0.0),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    })
}
