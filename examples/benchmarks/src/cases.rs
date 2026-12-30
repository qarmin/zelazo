//! Scenarios taken from what hurt in other toolkits: a still screen that must cost nothing (egui #1904, #4527), one
//! counter among a thousand buttons (`spot:1000`), a label of 100 000 characters changing every frame
//! (egui demo 13, egui #3086), a huge table and tree under the wheel (egui #1874), a fade of hundreds of nodes
//! and a deep nesting where one leaf changes (layout cost proportional to the whole tree).

use std::sync::OnceLock;

use zelazo_app::{Element, ViewCx};
use zelazo_ir::{
    Dimension, Edges, Effects, FlexDirection, LayoutStyle, Size, Style, Token,
    tokens::{color, radius},
};
use zelazo_text_core::Editor;
use zelazo_widgets::{
    DropdownState, TableColumn, TreeRow, button, checkbox, dropdown, progress_bar, slider, switch, table, text_input,
    tree_view,
};

use crate::{
    Msg,
    scenes::{fixed, grow, sized_bar, wrapped},
};

pub const TABLE: &str = "big-table";
pub const TABLE_BODY: &str = "big-table-body";
pub const TREE: &str = "big-tree";
pub const TABLE_ROWS: usize = 1_000_000;
pub const TREE_ROWS: usize = 200_000;
const SPOT_BUTTONS: usize = 1_000;
const BIG_LABEL: usize = 100_000;
const FADING: usize = 600;
const DEPTH: usize = 45;

/// What the scenarios keep between frames: the table's columns, the flattened tree and the editor's text, each made
/// when a scenario first shows it, so a process measuring one scenario does not hold the others' data.
#[derive(Default)]
pub struct Fixtures {
    editor: OnceLock<Editor>,
    columns: OnceLock<Vec<TableColumn>>,
    tree: OnceLock<Vec<TreeRow>>,
}

impl Fixtures {
    pub fn editor(&self) -> &Editor {
        self.editor
            .get_or_init(|| Editor::new(&crate::spike_data::text(crate::spike_data::TEXT_BYTES)))
    }

    fn columns(&self) -> &[TableColumn] {
        self.columns.get_or_init(|| {
            ["id", "name", "path", "size", "owner", "state"]
                .iter()
                .map(|name| TableColumn::new(*name, *name, 160.0))
                .collect()
        })
    }

    fn tree(&self) -> &[TreeRow] {
        self.tree.get_or_init(|| {
            (0..TREE_ROWS)
                .map(|index| TreeRow {
                    id: format!("node-{index}"),
                    label: format!("node {index}"),
                    depth: index % 5,
                    has_children: index % 5 != 4,
                    expanded: index % 5 != 4,
                })
                .collect()
        })
    }
}

pub fn buttons_spot(cx: &ViewCx, tick: u64) -> Element<Msg> {
    let buttons = (0..SPOT_BUTTONS).map(|index| {
        let key = format!("spot-{index}");
        button(cx, &key, format!("Button {index}")).on_press(Msg::Ignore)
    });
    Element::container("buttons")
        .layout(grow())
        .child(Element::text("counter", format!("changes: {tick}")))
        .child(
            Element::container("buttons-flow")
                .layout(LayoutStyle { gap: 4.0, ..wrapped() })
                .with_children(buttons),
        )
}

/// Words of seven letters, so the label wraps over the page; it starts with the tick, so no two frames look alike.
pub fn big_label(tick: u64) -> Element<Msg> {
    let mut text = format!("change {tick}:");
    let letters = (text.len()..BIG_LABEL).map(|index| match index % 8 {
        0 => ' ',
        _ => char::from(b'a' + ((index as u64 + tick) % 26) as u8),
    });
    text.extend(letters);
    Element::text("big-label", text)
}

pub fn big_table(cx: &ViewCx, fixtures: &Fixtures, height: f32) -> Element<Msg> {
    table(cx, TABLE, "A million rows", fixtures.columns(), TABLE_ROWS, height)
        .build(|row, column| format!("r{row}c{column}"), |_| Msg::Ignore)
}

pub fn big_tree(cx: &ViewCx, fixtures: &Fixtures, height: f32) -> Element<Msg> {
    tree_view(cx, TREE, "A big tree", fixtures.tree())
        .height(height)
        .build(|_| Msg::Ignore)
}

pub fn fade(tick: u64) -> Element<Msg> {
    Element::container("fade")
        .layout(LayoutStyle { gap: 2.0, ..wrapped() })
        .with_children((0..FADING).map(|index| {
            let phase = (index as u64 * 7 + tick * 3) % 200;
            let percent = if phase < 100 { phase } else { 200 - phase };
            Element::container(format!("fade-{index}"))
                .layout(LayoutStyle {
                    size: fixed(28.0, 28.0),
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    fill: Some(zelazo_ir::Token::new("#4488ff")),
                    effects: Effects {
                        opacity: Some(percent as u8),
                        ..Effects::default()
                    }
                    .into(),
                    ..Style::default()
                })
        }))
}

/// Every level is padded, so the leaf sits as deep as it is nested; only every fifth level is framed, since 45 frames
/// around the leaf would make painting them, not the depth, the cost of a frame.
pub fn nested(tick: u64) -> Element<Msg> {
    let leaf = Element::text("leaf", format!("deepest leaf under {DEPTH} containers, change {tick}"));
    (0..DEPTH).fold(leaf, |inner, level| {
        let framed = level % 5 == 4;
        Element::container(format!("level-{level}"))
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                padding: Edges::all(3.0),
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            })
            .style(Style {
                border: framed.then(|| Token::new(color::BORDER)),
                ..Style::default()
            })
            .child(inner)
    })
}

/// What changes while the page stays: the counter in the header (`Spot`), every widget and the background (`Full`),
/// the progress bar (`Progress`), or the page itself, which flips between two (`Switch`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiMode {
    Spot,
    Full,
    Progress,
    Switch,
    /// `Spot` with the widgets under one `ViewCx::memo`: the view says they stay, so they are not built again.
    Remembered,
    /// `Spot` with a small menu over the page on every other tick: the tree has another shape every frame.
    Popup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiKind {
    Label,
    Button,
    Checkbox,
    TextInput,
    Slider,
    Dropdown,
    Progress,
    Switch,
    /// A framed card of eight elements: a swatch, a title, a description, a checkbox, a button and a progress bar.
    Card,
}

impl UiKind {
    /// What the spikes call it, the start of every widget's text.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::Button => "button",
            Self::Checkbox => "checkbox",
            Self::TextInput => "textedit",
            Self::Slider => "slider",
            Self::Dropdown => "combo",
            Self::Progress => "progress",
            Self::Switch => "switch",
            Self::Card => "card",
        }
    }
}

/// How many ticks (about a millisecond each) a page of `Switch` mode stays before it flips.
const SWITCH_TICKS: u64 = 300;

pub fn widget(cx: &ViewCx, kind: UiKind, index: usize, label: String, options: &[String]) -> Element<Msg> {
    let key = format!("w-{index}");
    match kind {
        UiKind::Card => card(cx, &key, label, index),
        UiKind::Label => Element::text(key, label),
        UiKind::Button => button(cx, &key, label).on_press(Msg::Ignore),
        UiKind::Checkbox => checkbox(cx, &key, label, index.is_multiple_of(2)).on_toggle(|_| Msg::Ignore),
        UiKind::TextInput => text_input(cx, &key, "field", label).build(),
        UiKind::Progress => sized_bar(&key, (index % 10) as f32 / 10.0, 100.0),
        UiKind::Switch => switch(cx, &key, label, index.is_multiple_of(2)).on_toggle(|_| Msg::Ignore),
        UiKind::Slider => slider(key, "level", 30.0, 0.0..=100.0).on_change(|_| Msg::Ignore),
        UiKind::Dropdown => dropdown(
            cx,
            &key,
            "choice",
            options,
            &DropdownState {
                open: false,
                selected: Some(index % 3),
                ..DropdownState::default()
            },
            110.0,
            |_| Msg::Ignore,
        ),
    }
}

fn card(cx: &ViewCx, key: &str, label: String, index: usize) -> Element<Msg> {
    let swatch = Element::container(format!("{key}-swatch"))
        .layout(LayoutStyle {
            size: fixed(12.0, 12.0),
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(format!(
                "#{:02x}{:02x}a0",
                index * 37 % 255,
                index * 91 % 255
            ))),
            radius: Some(Token::new(radius::SM)),
            ..Style::default()
        });
    let title = Element::container(format!("{key}-title"))
        .layout(LayoutStyle {
            gap: 6.0,
            ..LayoutStyle::default()
        })
        .child(swatch)
        .child(Element::text(format!("{key}-name"), label));
    let actions = Element::container(format!("{key}-actions"))
        .layout(LayoutStyle {
            gap: 6.0,
            ..LayoutStyle::default()
        })
        .child(checkbox(cx, &format!("{key}-on"), "on".to_owned(), index.is_multiple_of(2)).on_toggle(|_| Msg::Ignore))
        .child(button(cx, format!("{key}-open"), "open".to_owned()).on_press(Msg::Ignore));
    Element::container(key.to_owned())
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: 4.0,
            padding: Edges::all(6.0),
            size: Size {
                width: Dimension::Px(210.0),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(format!("#{:02x}2a30", 40 + index % 8 * 4))),
            border: Some(Token::new(color::BORDER)),
            radius: Some(Token::new(radius::SM)),
            ..Style::default()
        })
        .child(title)
        .child(Element::text(format!("{key}-about"), "a short description of the card"))
        .child(actions)
        .child(progress_bar(
            &format!("{key}-level"),
            "level",
            (index % 10) as f32 / 10.0,
        ))
}

/// A page of `count` widgets of one kind under a header with a counter and a progress bar, see [`UiMode`].
pub fn ui_page(cx: &ViewCx, mode: UiMode, kind: UiKind, count: usize, tick: u64) -> Element<Msg> {
    let second_page = mode == UiMode::Switch && (tick / SWITCH_TICKS) % 2 == 1;
    let kind = if second_page { UiKind::Label } else { kind };
    let options: Vec<String> = (0..3).map(|choice| format!("choice {choice}")).collect();
    let progress = if mode == UiMode::Progress {
        (tick % 2000) as f32 / 2000.0
    } else {
        0.4
    };
    let widgets = || {
        let widgets = (0..count).map(|index| {
            let label = match mode {
                UiMode::Full => format!("{} {index} f{tick}", kind.name()),
                UiMode::Spot | UiMode::Progress | UiMode::Switch | UiMode::Remembered | UiMode::Popup => {
                    format!("{} {index}", kind.name())
                }
            };
            widget(cx, kind, index, label, &options)
        });
        Element::container("ui-flow")
            .layout(LayoutStyle { gap: 6.0, ..wrapped() })
            .with_children(widgets)
    };
    let flow = if mode == UiMode::Remembered {
        cx.memo("ui-flow", &(kind as u8, count), widgets)
    } else {
        widgets()
    };
    let shade = if mode == UiMode::Full { (tick * 5 % 60) as u8 } else { 0 };
    Element::container("ui-page")
        .layout(grow())
        .style(Style {
            fill: Some(zelazo_ir::Token::new(format!("#{:02x}1820", 20 + shade))),
            ..Style::default()
        })
        .child(
            Element::container("ui-header")
                .layout(LayoutStyle {
                    gap: 12.0,
                    ..LayoutStyle::default()
                })
                .child(Element::text("ui-counter", format!("frame {tick}")))
                .child(sized_bar("ui-progress", progress, 200.0)),
        )
        .child(flow)
        .with_children((mode == UiMode::Popup && tick % 2 == 1).then(popup))
}

fn popup() -> Element<Msg> {
    let rows = (0..4).map(|row| Element::text(format!("ui-popup-{row}"), format!("entry {row}")));
    Element::container("ui-popup")
        .layer(zelazo_ir::Layer::Popup)
        .layout(LayoutStyle {
            position: zelazo_ir::Position::Absolute,
            direction: FlexDirection::Column,
            padding: zelazo_ir::Edges::all(8.0),
            inset: zelazo_ir::Edges {
                top: Some(60.0),
                left: Some(80.0),
                ..zelazo_ir::Edges::default()
            },
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(zelazo_ir::Token::new(color::SURFACE_VARIANT)),
            border: Some(zelazo_ir::Token::new(color::ACCENT)),
            ..Style::default()
        })
        .with_children(rows)
}

fn counter(tick: u64) -> Element<Msg> {
    Element::text("counter", format!("frame {tick}"))
}

fn page(tick: u64, body: Element<Msg>) -> Element<Msg> {
    Element::container("path-page")
        .layout(grow())
        .child(counter(tick))
        .child(body)
}

/// 3 000 filled boxes with no text: what the layout costs without shaping, when only a counter above them changes.
pub fn path_layout_boxes(tick: u64) -> Element<Msg> {
    let boxes = (0..3000).map(|index| {
        Element::container(format!("b-{index}"))
            .layout(LayoutStyle {
                size: fixed(20.0, 20.0),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(Token::new("#3d5a80")),
                ..Style::default()
            })
    });
    page(
        tick,
        Element::container("boxes")
            .layout(LayoutStyle { gap: 2.0, ..wrapped() })
            .with_children(boxes),
    )
}

pub fn path_grid(tick: u64) -> Element<Msg> {
    let cells = (0..1000).map(|index| Element::text(format!("c-{index}"), format!("cell {index}")));
    let grid = Element::container("grid").layout(LayoutStyle {
        display: zelazo_ir::Display::Grid,
        grid: zelazo_ir::Grid {
            columns: vec![zelazo_ir::Track::Fr(1.0); 10],
            ..zelazo_ir::Grid::default()
        }
        .into(),
        gap: 4.0,
        size: Size {
            width: Dimension::Percent(100.0),
            height: Dimension::Auto,
        },
        ..LayoutStyle::default()
    });
    page(tick, grid.with_children(cells))
}

/// 20 groups of 30 nodes whose opacity changes every frame: layers inside a page.
pub fn path_opacity_groups(tick: u64) -> Element<Msg> {
    let groups = (0..20).map(|group| {
        let phase = (group as u64 * 11 + tick * 3) % 200;
        let percent = if phase < 100 { phase } else { 200 - phase };
        let nodes = (0..30).map(move |node| {
            Element::container(format!("g{group}-n{node}"))
                .layout(LayoutStyle {
                    size: fixed(24.0, 24.0),
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    fill: Some(zelazo_ir::Token::new("#ff8844")),
                    ..Style::default()
                })
        });
        Element::container(format!("group-{group}"))
            .layout(LayoutStyle { gap: 2.0, ..wrapped() })
            .style(Style {
                effects: Effects {
                    opacity: Some(percent as u8),
                    ..Effects::default()
                }
                .into(),
                ..Style::default()
            })
            .with_children(nodes)
    });
    page(
        tick,
        Element::container("groups")
            .layout(LayoutStyle { gap: 6.0, ..grow() })
            .with_children(groups),
    )
}

pub fn path_gradients(tick: u64) -> Element<Msg> {
    let gradients = (0..200).map(|index| {
        let shade = ((index as u64 * 7 + tick * 4) % 200 + 20) as u8;
        let stops = vec![
            zelazo_ir::Token::new(format!("#{shade:02x}2040")),
            zelazo_ir::Token::new("#204080"),
            zelazo_ir::Token::new(format!("#40{shade:02x}c0")),
        ];
        Element::gradient_through(format!("grad-{index}"), stops, (index * 5) as f32).layout(LayoutStyle {
            size: fixed(60.0, 40.0),
            shrink: 0.0,
            ..LayoutStyle::default()
        })
    });
    page(
        tick,
        Element::container("gradients")
            .layout(LayoutStyle { gap: 4.0, ..wrapped() })
            .with_children(gradients),
    )
}

/// A scroll container in a scroll container: 200 inner ones of 20 rows.
pub fn path_scroll_nested(tick: u64) -> Element<Msg> {
    let inner = (0..200).map(|outer| {
        let rows = (0..20).map(move |row| Element::text(format!("r{outer}-{row}"), format!("row {row} of {outer}")));
        Element::container(format!("inner-{outer}"))
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(120.0),
                },
                overflow_y: zelazo_ir::Overflow::Scroll,
                padding: Edges::all(4.0),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                border: Some(Token::new(color::BORDER)),
                ..Style::default()
            })
            .with_children(rows)
    });
    let outer = Element::container("outer").layout(LayoutStyle {
        overflow_y: zelazo_ir::Overflow::Scroll,
        gap: 6.0,
        ..wrapped()
    });
    page(tick, outer.with_children(inner))
}
