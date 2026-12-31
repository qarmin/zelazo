//! Docking: groups of tabbed panels in resizable splits. A tab is dragged to a place among the tabs of a group, its own
//! or another, or onto an edge of a group to split it; Ctrl+Shift+PageUp and `PageDown` move a focused tab along its
//! group. Closing the last tab of a group removes the group.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use zelazo_app::{Element, Key, Space, ViewCx};
use zelazo_ir::{
    Align, Cursor, Dimension, Edges, Extent, FlexDirection, LayoutStyle, Limits, NodeKey, Overflow, PanAxis, Position,
    RevealFocus, Role, Size, State, Style, TextOverflow, Token, Value, key_part,
    tokens::{color, radius, typography},
};
use zelazo_layout::{Point, Rect};

use crate::{
    dock_state::{DockInput, DockState, DockZone, GroupPlace, LEAST_SHARE, place},
    dock_tabs::{DOCK_TAB_HEIGHT, DockTabs, TAB_GAP, drop_zone, on_own_bar, preview, tab_width},
    fading_edges::fading_edges,
    icons::{Glyph, glyph},
    split::{DIVIDER, Split},
    style::{boxed, token},
};

const CLOSE: f32 = 20.0;
const CLOSE_GLYPH: f32 = 14.0;

type OnInput<Msg> = Arc<dyn Fn(DockInput) -> Msg + Send + Sync>;
/// The groups, their tabs and the dock's own box, in the dock's coordinates.
type Places = Arc<(Vec<GroupPlace>, DockTabs, Rect)>;

fn absolute(rect: Rect) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(rect.y),
            left: Some(rect.x),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(rect.width),
            height: Dimension::Px(rect.height),
        },
        ..LayoutStyle::default()
    }
}

/// To a tenth: a drag that is taken back sets the percentage shown, which has to be the same place on a wide dock.
fn percent(fraction: f32) -> f64 {
    (f64::from(fraction) * 1000.0).round() / 10.0
}

/// Where a key moves a divider standing at `fraction` of its split: arrows by a twentieth, pages by a quarter, Home and
/// End to the ends the dock allows.
fn divider_key(key: Key, fraction: f32) -> Option<f32> {
    Some(match key {
        Key::Left | Key::Up => fraction - 0.05,
        Key::Right | Key::Down => fraction + 0.05,
        Key::PageUp => fraction - 0.25,
        Key::PageDown => fraction + 0.25,
        Key::Home => 0.0,
        Key::End => 1.0,
        _ => return None,
    })
}

/// The dock in a `width` by `height` box: `title` names a panel on its tab, `content` builds the shown panel of each
/// group (the others are not built).
pub fn dock<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    state: &DockState,
    (width, height): (f32, f32),
    title: impl Fn(&str) -> String,
    content: impl Fn(&str) -> Element<Msg>,
    on_input: impl Fn(DockInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let on_input: OnInput<Msg> = Arc::new(on_input);
    let (groups, dividers) = place(
        &state.root,
        Rect::new(0.0, 0.0, width, height),
        DIVIDER,
        &mut String::new(),
    );
    let tabs = DockTabs::new(
        &groups,
        cx.direction(),
        cx.line_box(DOCK_TAB_HEIGHT),
        |panel| tab_width(cx, &title(panel), CLOSE),
        |group| cx.scroll(bar_key(key, &group.path).as_str()).x as f32,
    );
    let places = Arc::new((groups, tabs, Rect::new(0.0, 0.0, width, height)));
    let mut children = Vec::new();
    for group in &places.0 {
        children.push(group_view(cx, key, group, &places, &title, &content, &on_input));
    }
    for divider in dividers {
        let on_resize = Arc::clone(&on_input);
        let on_step = Arc::clone(&on_input);
        let on_set = Arc::clone(&on_input);
        let (step_path, set_path) = (divider.path.clone(), divider.path.clone());
        let (path, line, room, split) = (divider.path.clone(), divider.rect, divider.room, divider.split);
        let fraction = match split {
            Split::Horizontal => (line.x - room.x) / (room.width - DIVIDER).max(1.0),
            Split::Vertical => (line.y - room.y) / (room.height - DIVIDER).max(1.0),
        };
        children.push(
            Element::new(
                NodeKey::formatted(format_args!("{key}-divider-{}", divider.path)),
                Role::Slider,
            )
            .named("Resize")
            .state(State {
                value: Some(Value::Number(percent(fraction))),
                extent: Some(Box::new(Extent::Number(Limits::new(
                    percent(LEAST_SHARE),
                    percent(1.0 - LEAST_SHARE),
                    0.0,
                )))),
                ..State::default()
            })
            .layout(absolute(line))
            .style(boxed(color::BORDER, None, radius::SM))
            .cursor(if split == Split::Horizontal {
                Cursor::ColResize
            } else {
                Cursor::RowResize
            })
            .drags_along(if split == Split::Horizontal {
                PanAxis::Horizontal
            } else {
                PanAxis::Vertical
            })
            .on_drag(move |drag| {
                let fraction = match split {
                    Split::Horizontal => (line.x + drag.x - DIVIDER / 2.0 - room.x) / (room.width - DIVIDER).max(1.0),
                    Split::Vertical => (line.y + drag.y - DIVIDER / 2.0 - room.y) / (room.height - DIVIDER).max(1.0),
                };
                on_resize(DockInput::Resize {
                    path: path.clone(),
                    fraction,
                })
            })
            .on_key(move |key, _| {
                let fraction = divider_key(key, fraction)?;
                Some(on_step(DockInput::Resize {
                    path: step_path.clone(),
                    fraction,
                }))
            })
            .on_set_value(move |value| {
                on_set(DockInput::Resize {
                    path: set_path.clone(),
                    fraction: value as f32 / 100.0,
                })
            }),
        );
    }
    if let Some((moving, x, y)) = &state.dragging
        && let Some((onto, zone)) = drop_zone(&places.0, &places.1, moving, *x, *y)
        && let Some(target) = preview(&places.0, &places.1, &onto, zone)
    {
        children.push(
            Element::container(NodeKey::formatted(format_args!("{key}-drop")))
                .layout(absolute(target))
                .style(match zone {
                    DockZone::Before | DockZone::After => boxed(color::ACCENT, None, radius::SM),
                    _ => Style {
                        fill: Some(Token::new("color.accent/25")),
                        border: Some(token(color::ACCENT)),
                        radius: Some(token(radius::SM)),
                        ..Style::default()
                    },
                }),
        );
    }
    Element::new(key, Role::Group)
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(height),
            },
            shrink: 0.0,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .with_children(children)
}

fn group_view<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    group: &GroupPlace,
    places: &Places,
    title: &impl Fn(&str) -> String,
    content: &impl Fn(&str) -> Element<Msg>,
    on_input: &OnInput<Msg>,
) -> Element<Msg> {
    let bar = tab_bar(cx, key, group, places, title, on_input);
    let shown = group.panels.get(group.active);
    let panel = Element::new(
        NodeKey::formatted(format_args!("{key}-panel-{}", group.path)),
        Role::TabPanel,
    )
    .named(shown.map_or_default(|panel| title(panel)))
    .layout(LayoutStyle {
        direction: FlexDirection::Column,
        padding: Edges::all(cx.space(Space::Md)),
        grow: 1.0,
        overflow_x: Overflow::Clip,
        overflow_y: Overflow::Clip,
        ..LayoutStyle::default()
    })
    .style(boxed(color::SURFACE, Some(color::BORDER), radius::SM))
    .with_children(shown.map(|panel| content(panel)));
    Element::container(NodeKey::formatted(format_args!("{key}-group-{}", group.path)))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..absolute(group.rect)
        })
        .child(bar)
        .child(panel)
}

fn bar_key(key: &str, path: &str) -> NodeKey {
    NodeKey::formatted(format_args!("{key}-tabs-{path}"))
}

fn tab_key(key: &str, panel: &str) -> NodeKey {
    NodeKey::formatted(format_args!("{key}-tab-{}", key_part(panel)))
}

/// Tells a tab moved to another place, or in a row of another width, from one that stayed, for
/// `ViewCx::reveal_on_request`.
fn place_number(group: &GroupPlace) -> u64 {
    let mut hasher = DefaultHasher::new();
    (&group.path, group.active, group.rect.width.to_bits()).hash(&mut hasher);
    hasher.finish()
}

fn tab_bar<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    group: &GroupPlace,
    places: &Places,
    title: &impl Fn(&str) -> String,
    on_input: &OnInput<Msg>,
) -> Element<Msg> {
    let bar = bar_key(key, &group.path);
    if let Some(active) = group.panels.get(group.active) {
        cx.reveal_on_request(tab_key(key, active).as_str(), place_number(group));
    }
    let tabs: Vec<Element<Msg>> = (0..group.panels.len())
        .map(|index| tab(cx, key, (group, index), places, title, on_input))
        .collect();
    let list = Element::new(bar, Role::TabList)
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            gap: TAB_GAP,
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(cx.line_box(DOCK_TAB_HEIGHT)),
            },
            shrink: 0.0,
            overflow_x: Overflow::ScrollHidden,
            ..LayoutStyle::default()
        })
        .style(boxed(color::BACKGROUND, None, radius::SM))
        .reveals_focus(RevealFocus::Nearest)
        .with_children(tabs);
    fading_edges(cx, list, color::BACKGROUND)
}

fn tab<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    (group, index): (&GroupPlace, usize),
    places: &Places,
    title: &impl Fn(&str) -> String,
    on_input: &OnInput<Msg>,
) -> Element<Msg> {
    let panel = group.panels.get(index).map_or("", String::as_str);
    let (title, active) = (title(panel), index == group.active);
    let place = places.1.get(panel).unwrap_or_default();
    let (left, top) = (place.x, place.y);
    let (on_press, on_drag, on_drop, on_close, on_middle, on_step) = (
        Arc::clone(on_input),
        Arc::clone(on_input),
        Arc::clone(on_input),
        Arc::clone(on_input),
        Arc::clone(on_input),
        Arc::clone(on_input),
    );
    let (pressed, dragged, dropped, closed) = (panel.to_owned(), panel.to_owned(), panel.to_owned(), panel.to_owned());
    let steps = [index.checked_sub(1), Some(index + 1)].map(|to| to.and_then(|to| group.panels.get(to)).cloned());
    let (stepped, middle) = (panel.to_owned(), panel.to_owned());
    let places = Arc::clone(places);
    let mut style = if active {
        boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM)
    } else {
        boxed(color::BACKGROUND, None, radius::SM)
    };
    style.foreground = Some(token(if active {
        color::ON_SURFACE
    } else {
        color::ON_SURFACE_MUTED
    }));
    let close = Element::new(
        NodeKey::formatted(format_args!("{key}-close-{}", key_part(panel))),
        Role::Button,
    )
    .named(format!("Close {title}"))
    .layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(CLOSE),
            height: Dimension::Px(CLOSE),
        },
        shrink: 0.0,
        justify: zelazo_ir::Justify::Center,
        align_items: Align::Center,
        ..LayoutStyle::default()
    })
    .child(glyph(
        &format!("{key}-close-{}-mark", key_part(panel)),
        Glyph::Close,
        CLOSE_GLYPH,
    ))
    .on_press(on_close(DockInput::Close(closed)));
    Element::new(tab_key(key, panel), Role::Tab)
        .named(title.clone())
        .state(State {
            selected: active,
            ..State::default()
        })
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            gap: cx.space(Space::Xs),
            padding: Edges::symmetric(0.0, cx.space(Space::Sm)),
            size: Size {
                width: Dimension::Px(place.width),
                height: Dimension::Px(cx.line_box(DOCK_TAB_HEIGHT)),
            },
            shrink: 0.0,
            align_items: Align::Center,
            justify: zelazo_ir::Justify::SpaceBetween,
            overflow_x: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .style(style)
        .cursor(Cursor::Move)
        .child(
            Element::text(
                NodeKey::formatted(format_args!("{key}-tab-{}-label", key_part(panel))),
                title,
            )
            .layout(LayoutStyle {
                min_size: Size {
                    width: Dimension::Px(0.0),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            })
            .style(
                Style {
                    typography: Some(token(typography::BODY)),
                    ..Style::default()
                }
                .text_overflow(TextOverflow::Ellipsis),
            ),
        )
        .child(close)
        .on_press(on_press(DockInput::Activate(pressed)))
        .on_middle_press(move |_| on_middle(DockInput::Close(middle.clone())))
        .on_drag(move |drag| {
            on_drag(DockInput::Drag {
                panel: dragged.clone(),
                x: left + drag.x,
                y: top + drag.y,
            })
        })
        .drag_scrolls_at_edges()
        .on_drop(move |drop| {
            let panel = dropped.clone();
            let (x, y) = (left + drop.x, top + drop.y);
            let input = match drop_zone(&places.0, &places.1, &panel, x, y) {
                Some((onto, zone)) => DockInput::Move { panel, onto, zone },
                None if on_own_bar(&places.0, &places.1, &panel, x, y) => DockInput::Activate(panel),
                None if places.2.contains(Point { x, y }) => DockInput::Cancel,
                // Let go outside the dock: the panel goes into a window of its own.
                None => DockInput::Undock(panel),
            };
            on_drop(input)
        })
        .on_drag_cancel(on_input(DockInput::Cancel))
        .on_key(move |key, modifiers| {
            let [before, after] = &steps;
            let (onto, zone) = match key {
                Key::PageUp => (before, DockZone::Before),
                Key::PageDown => (after, DockZone::After),
                _ => return None,
            };
            let onto = onto.clone().filter(|_| modifiers.ctrl && modifiers.shift)?;
            Some(on_step(DockInput::Move {
                panel: stepped.clone(),
                onto,
                zone,
            }))
        })
}
