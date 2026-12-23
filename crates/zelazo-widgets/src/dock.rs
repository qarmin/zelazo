//! Docking: groups of tabbed panels in resizable splits. A tab is dragged onto another group's tabs to join it, or
//! onto one of its edges to split it; closing the last tab of a group removes the group. A tab is as wide as its
//! title, within limits, measured in the view, so the dock knows where each tab is without the layout.

use std::{collections::BTreeMap, sync::Arc};

use zelazo_app::{Element, Key, Space, ViewCx};
use zelazo_ir::{
    Align, Cursor, Dimension, Edges, FlexDirection, LayoutStyle, NodeKey, Overflow, Position, Role, Size, State, Style,
    TextOverflow, Token, Value, WritingDirection,
    tokens::{color, radius, typography},
};
use zelazo_layout::Rect;

use crate::{
    dock_state::{DockInput, DockState, DockZone, GroupPlace, place},
    icons::{Glyph, glyph},
    split::{DIVIDER, Split},
    style::{boxed, token},
};

pub const DOCK_TAB_HEIGHT: f32 = 30.0;
/// The narrowest and widest tab (Qt `QTabBar`, VS Code); a longer title ends in an ellipsis.
pub const DOCK_TAB_WIDTHS: (f32, f32) = (64.0, 200.0);
/// The width of a tab when the runtime has no text engine to measure its title.
const UNMEASURED_TAB: f32 = 120.0;
const TAB_GAP: f32 = 2.0;
const CLOSE: f32 = 20.0;
const CLOSE_GLYPH: f32 = 14.0;
/// How far into a group, as a share of its size, a drop still splits it rather than joining its tabs.
const EDGE: f32 = 0.25;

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

/// Where the tab of every panel stands, in dock coordinates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DockTabs(BTreeMap<String, Rect>);

impl DockTabs {
    /// The tabs of `groups` side by side from each group's left edge, `width` giving each panel's tab width.
    pub fn new(groups: &[GroupPlace], width: impl Fn(&str) -> f32) -> Self {
        let mut tabs = BTreeMap::new();
        for group in groups {
            let mut left = group.rect.x;
            for panel in &group.panels {
                let width = width(panel);
                tabs.insert(panel.clone(), Rect::new(left, group.rect.y, width, DOCK_TAB_HEIGHT));
                left += width + TAB_GAP;
            }
        }
        Self(tabs)
    }

    /// The same tabs side by side from each group's right edge.
    fn turned_round(mut self, groups: &[GroupPlace]) -> Self {
        for group in groups {
            for panel in &group.panels {
                if let Some(tab) = self.0.get_mut(panel) {
                    tab.x = group.rect.x + group.rect.right() - tab.right();
                }
            }
        }
        self
    }

    pub fn get(&self, panel: &str) -> Option<Rect> {
        self.0.get(panel).copied()
    }

    /// Whether `x`, `y` is still on the tab of `panel`: a press that jittered, not a drag yet.
    fn on(&self, panel: &str, x: f32, y: f32) -> bool {
        self.get(panel)
            .is_some_and(|r| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
    }
}

/// How wide the tab of a title is: the title, the close button and the padding, within [`DOCK_TAB_WIDTHS`].
fn tab_width(cx: &ViewCx, title: &str) -> f32 {
    let Some(text) = cx
        .caret_offsets(title, typography::BODY)
        .and_then(|offsets| offsets.last().copied())
    else {
        return UNMEASURED_TAB;
    };
    let room = 2.0 * cx.space(Space::Sm) + cx.space(Space::Xs) + CLOSE;
    (text + room).ceil().clamp(DOCK_TAB_WIDTHS.0, DOCK_TAB_WIDTHS.1)
}

/// Where a tab dropped at `x`, `y` (dock coordinates) lands: the group under the point, named by a panel of it
/// other than `moving`, and the zone. `None` where nothing can take it, such as the tab's own group alone, or on the
/// tab itself.
pub fn drop_zone(groups: &[GroupPlace], tabs: &DockTabs, moving: &str, x: f32, y: f32) -> Option<(String, DockZone)> {
    if tabs.on(moving, x, y) {
        return None;
    }
    let group = groups.iter().find(|group| {
        let r = group.rect;
        x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
    })?;
    let onto = group.panels.iter().find(|panel| *panel != moving)?.clone();
    let r = group.rect;
    if y < r.y + DOCK_TAB_HEIGHT {
        return Some((onto, DockZone::Center));
    }
    let (u, v) = ((x - r.x) / r.width.max(1.0), (y - r.y) / r.height.max(1.0));
    let edges = [
        (u, DockZone::Left),
        (1.0 - u, DockZone::Right),
        (v, DockZone::Top),
        (1.0 - v, DockZone::Bottom),
    ];
    let (distance, zone) =
        edges.into_iter().fold(
            (f32::MAX, DockZone::Center),
            |best, edge| if edge.0 < best.0 { edge } else { best },
        );
    Some((onto, if distance < EDGE { zone } else { DockZone::Center }))
}

/// The part of `group` a drop in `zone` would fill.
fn preview(group: Rect, zone: DockZone) -> Rect {
    let (half_w, half_h) = (group.width / 2.0, group.height / 2.0);
    match zone {
        DockZone::Center => group,
        DockZone::Left => Rect::new(group.x, group.y, half_w, group.height),
        DockZone::Right => Rect::new(group.x + half_w, group.y, half_w, group.height),
        DockZone::Top => Rect::new(group.x, group.y, group.width, half_h),
        DockZone::Bottom => Rect::new(group.x, group.y + half_h, group.width, half_h),
    }
}

/// The dock in a `width` by `height` box: `title` names a panel on its tab, `content` builds the shown panel of each
/// group (the others are not built).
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
    let tabs = DockTabs::new(&groups, |panel| tab_width(cx, &title(panel)));
    let tabs = match cx.direction() {
        WritingDirection::Ltr => tabs,
        WritingDirection::Rtl => tabs.turned_round(&groups),
    };
    let places = Arc::new((groups, tabs, Rect::new(0.0, 0.0, width, height)));
    let mut children = Vec::new();
    for group in &places.0 {
        children.push(group_view(cx, key, group, &places, &title, &content, &on_input));
    }
    for divider in dividers {
        let on_resize = Arc::clone(&on_input);
        let on_step = Arc::clone(&on_input);
        let step_path = divider.path.clone();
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
                value: Some(Value::Number(f64::from((fraction * 100.0).round()))),
                ..State::default()
            })
            .layout(absolute(line))
            .style(boxed(color::BORDER, None, radius::SM))
            .cursor(if split == Split::Horizontal {
                Cursor::ColResize
            } else {
                Cursor::RowResize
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
            }),
        );
    }
    if let Some((moving, x, y)) = &state.dragging
        && let Some((onto, zone)) = drop_zone(&places.0, &places.1, moving, *x, *y)
        && let Some(target) = places.0.iter().find(|group| group.panels.contains(&onto))
    {
        children.push(
            Element::container(NodeKey::formatted(format_args!("{key}-drop")))
                .layout(absolute(preview(target.rect, zone)))
                .style(Style {
                    fill: Some(Token::new("color.accent/25")),
                    border: Some(token(color::ACCENT)),
                    radius: Some(token(radius::SM)),
                    ..Style::default()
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
    let tabs = group.panels.iter().enumerate().map(|(index, panel)| {
        let place = places.1.get(panel).unwrap_or_default();
        tab(
            cx,
            key,
            panel,
            &title(panel),
            index == group.active,
            place,
            places,
            on_input,
        )
    });
    let bar = Element::new(
        NodeKey::formatted(format_args!("{key}-tabs-{}", group.path)),
        Role::TabList,
    )
    .layout(LayoutStyle {
        direction: cx.row_direction(),
        gap: TAB_GAP,
        size: Size {
            width: Dimension::Auto,
            height: Dimension::Px(DOCK_TAB_HEIGHT),
        },
        shrink: 0.0,
        overflow_x: Overflow::Clip,
        ..LayoutStyle::default()
    })
    .style(boxed(color::BACKGROUND, None, radius::SM))
    .with_children(tabs);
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

#[expect(clippy::too_many_arguments)]
fn tab<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    panel: &str,
    title: &str,
    active: bool,
    place: Rect,
    places: &Places,
    on_input: &OnInput<Msg>,
) -> Element<Msg> {
    let (left, top) = (place.x, place.y);
    let (on_press, on_drag, on_drop, on_close) = (
        Arc::clone(on_input),
        Arc::clone(on_input),
        Arc::clone(on_input),
        Arc::clone(on_input),
    );
    let (pressed, dragged, dropped, closed) = (panel.to_owned(), panel.to_owned(), panel.to_owned(), panel.to_owned());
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
    let close = Element::new(NodeKey::formatted(format_args!("{key}-close-{panel}")), Role::Button)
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
        .child(glyph(&format!("{key}-close-{panel}-mark"), Glyph::Close, CLOSE_GLYPH))
        .on_press(on_close(DockInput::Close(closed)));
    Element::new(NodeKey::formatted(format_args!("{key}-tab-{panel}")), Role::Tab)
        .named(title.to_owned())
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
                height: Dimension::Px(DOCK_TAB_HEIGHT),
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
                NodeKey::formatted(format_args!("{key}-tab-{panel}-label")),
                title.to_owned(),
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
        .on_drag(move |drag| {
            on_drag(DockInput::Drag {
                panel: dragged.clone(),
                x: left + drag.x,
                y: top + drag.y,
            })
        })
        .on_drop(
            move |drop| match drop_zone(&places.0, &places.1, &dropped, left + drop.x, top + drop.y) {
                _ if places.1.on(&dropped, left + drop.x, top + drop.y) => {
                    on_drop(DockInput::Activate(dropped.clone()))
                }
                // Let go outside the dock: the panel goes into a window of its own.
                _ if !places.2.contains(zelazo_layout::Point {
                    x: left + drop.x,
                    y: top + drop.y,
                }) =>
                {
                    on_drop(DockInput::Undock(dropped.clone()))
                }
                Some((onto, zone)) => on_drop(DockInput::Move {
                    panel: dropped.clone(),
                    onto,
                    zone,
                }),
                None => on_drop(DockInput::Cancel),
            },
        )
}
