//! The scenarios and what each shows: a million rows, a long file in the code editor, a wall of changing text,
//! boxes changing color, a moving chart and four video streams of 1080p60 or 2160p30. Animated ones change on every tick of the clock.

use zelazo_app::{Element, ViewCx};
use zelazo_ir::{
    Dimension, Display, Edges, FlexDirection, Grid, Justify, LayoutStyle, Position, Size, Style, Token, Track,
    tokens::color,
};
use zelazo_text_core::Editor;
use zelazo_widgets::{Series, code_editor, line_chart, progress_bar};

use crate::{
    Msg,
    cases::{self, Fixtures},
    video,
};

zelazo_ir::named_enum! {
    /// What one run measures, in the order they run.
    pub enum Scenario: "scenario" {
        WheelMillion => "wheel_million",
        EditorWheel => "editor_wheel",
        TextWall => "text_wall",
        Animation => "animation",
        Chart => "chart",
        Video1080p60 => "video_1080p60",
        Video2160p30 => "video_2160p30",
        Idle => "idle",
        ButtonsSpot => "buttons_spot",
        BigLabel => "big_label",
        TableWheel => "table_wheel",
        TreeWheel => "tree_wheel",
        Fade => "fade",
        Nested => "nested",
        UiSpot100 => "ui_spot_100",
        UiSpot5000 => "ui_spot_5000",
        UiSpot20000 => "ui_spot_20000",
        UiFull1000 => "ui_full_1000",
        UiProgress1000 => "ui_progress_1000",
        UiSwitch200 => "ui_switch_200",
        CostLabel => "cost_label",
        CostButton => "cost_button",
        CostCheckbox => "cost_checkbox",
        CostTextInput => "cost_text_input",
        CostSlider => "cost_slider",
        CostDropdown => "cost_dropdown",
        CostProgress => "cost_progress",
        CostSwitch => "cost_switch",
        PathLayoutBoxes => "path_layout_boxes",
        PathGrid => "path_grid",
        PathOpacityGroups => "path_opacity_groups",
        PathGradients => "path_gradients",
        PathScrollNested => "path_scroll_nested",
        CardSpot500 => "card_spot_500",
        CardSpot2000 => "card_spot_2000",
        CardFull500 => "card_full_500",
        UiSpotMemo5000 => "ui_spot_memo_5000",
        UiSpotMemo20000 => "ui_spot_memo_20000",
        CardSpotMemo2000 => "card_spot_memo_2000",
        UiPopup5000 => "ui_popup_5000",
        TwoWindows => "two_windows",
        EditorTyping => "editor_typing",
    }
}

pub const ROWS: usize = 1_000_000;
pub const LIST: &str = "million";
pub const EDITOR: &str = "long-file";
/// The editor typed into: another key than the scrolled one, so stepping from that page to this one changes the frame.
pub const TYPED: &str = "typed-file";
pub const STREAMS: usize = 4;
const TEXTS: usize = 2_000;
const BOXES: usize = 600;
const POINTS: usize = 20_000;
const LABEL: &str = "#ffff00";

impl Scenario {
    /// The page of the `ui` family this scenario shows: what changes, which widget, how many.
    pub const fn ui(self) -> Option<(cases::UiMode, cases::UiKind, usize)> {
        use cases::{UiKind, UiMode};
        match self {
            Self::UiSpot100 => Some((UiMode::Spot, UiKind::Button, 100)),
            Self::UiSpot5000 => Some((UiMode::Spot, UiKind::Button, 5000)),
            Self::UiSpot20000 => Some((UiMode::Spot, UiKind::Button, 20000)),
            Self::UiFull1000 => Some((UiMode::Full, UiKind::Button, 1000)),
            Self::UiProgress1000 => Some((UiMode::Progress, UiKind::Button, 1000)),
            Self::UiSwitch200 => Some((UiMode::Switch, UiKind::Button, 200)),
            Self::CostLabel => Some((UiMode::Spot, UiKind::Label, 1000)),
            Self::CostButton => Some((UiMode::Spot, UiKind::Button, 1000)),
            Self::CostCheckbox => Some((UiMode::Spot, UiKind::Checkbox, 1000)),
            Self::CostTextInput => Some((UiMode::Spot, UiKind::TextInput, 1000)),
            Self::CostSlider => Some((UiMode::Spot, UiKind::Slider, 1000)),
            Self::CostDropdown => Some((UiMode::Spot, UiKind::Dropdown, 1000)),
            Self::CostProgress => Some((UiMode::Spot, UiKind::Progress, 1000)),
            Self::CostSwitch => Some((UiMode::Spot, UiKind::Switch, 1000)),
            Self::CardSpot500 => Some((UiMode::Spot, UiKind::Card, 500)),
            Self::CardSpot2000 => Some((UiMode::Spot, UiKind::Card, 2000)),
            Self::CardFull500 => Some((UiMode::Full, UiKind::Card, 500)),
            Self::UiSpotMemo5000 => Some((UiMode::Remembered, UiKind::Button, 5000)),
            Self::UiSpotMemo20000 => Some((UiMode::Remembered, UiKind::Button, 20000)),
            Self::CardSpotMemo2000 => Some((UiMode::Remembered, UiKind::Card, 2000)),
            Self::UiPopup5000 => Some((UiMode::Popup, UiKind::Button, 5000)),
            _ => None,
        }
    }

    pub const fn describe(self) -> &'static str {
        match self {
            Self::WheelMillion => "fast mouse wheel over a list of 1 000 000 rows of five columns",
            Self::EditorWheel => "fast mouse wheel in a code editor of 5 MB (about 100 000 lines)",
            Self::TextWall => "2 000 labels, all changing every frame",
            Self::Animation => "600 boxes, all changing color every frame",
            Self::Chart => "a line chart of 20 000 points moving every frame",
            Self::Video1080p60 => "4 RGBA video streams of 1920x1080 at 60 fps",
            Self::Video2160p30 => "4 RGBA video streams of 3840x2160 at 30 fps",
            Self::Idle => "about 20 assorted widgets and nothing changes: no frames expected",
            Self::ButtonsSpot => "1 000 buttons, one counter changes every frame",
            Self::BigLabel => "one label of 100 000 characters in words wrapped over the page, changing every frame",
            Self::TableWheel => "fast mouse wheel over a table of 1 000 000 rows",
            Self::TreeWheel => "fast mouse wheel over a tree of 200 000 rows",
            Self::Fade => "600 nodes fading in and out every frame",
            Self::Nested => "a leaf changes under 45 nested padded containers, every fifth framed",
            Self::UiSpot100 => "100 buttons, only a counter in the header changes every frame",
            Self::UiSpot5000 => "5 000 buttons, only a counter in the header changes every frame",
            Self::UiSpot20000 => "20 000 buttons, only a counter in the header changes every frame",
            Self::UiFull1000 => "1 000 buttons, every text and the background change every frame",
            Self::UiProgress1000 => "1 000 buttons, only a progress bar advances",
            Self::UiSwitch200 => "200 buttons and 200 labels as two pages that flip every 300 ticks",
            Self::CostLabel => "1 000 labels, a counter changes every frame",
            Self::CostButton => "1 000 buttons, a counter changes every frame",
            Self::CostCheckbox => "1 000 checkboxes, a counter changes every frame",
            Self::CostTextInput => "1 000 text inputs, a counter changes every frame",
            Self::CostSlider => "1 000 sliders, a counter changes every frame",
            Self::CostDropdown => "1 000 dropdowns, a counter changes every frame",
            Self::CostProgress => "1 000 progress bars, a counter changes every frame",
            Self::CostSwitch => "1 000 switches, a counter changes every frame",
            Self::PathLayoutBoxes => {
                "3 000 filled boxes without text in a wrapping row, a counter changes (layout without text)"
            }
            Self::PathGrid => "a grid of 1 000 text cells, a counter changes",
            Self::PathOpacityGroups => "20 nested groups of 30 nodes, the opacity of every group changes every frame",
            Self::PathGradients => "200 gradients with three stops, their colors change every frame",
            Self::PathScrollNested => {
                "200 framed scroll containers of 20 rows in one scroll container, a counter changes"
            }
            Self::CardSpot500 => "500 framed cards of 8 elements each, only a counter in the header changes",
            Self::CardSpot2000 => {
                "2 000 framed cards of 8 elements each (16 000 nodes), only a counter in the header changes"
            }
            Self::CardFull500 => "500 framed cards of 8 elements each, the title of every card changes every frame",
            Self::UiSpotMemo5000 => "ui_spot_5000 with the buttons under one memo: the view says they stay",
            Self::UiSpotMemo20000 => "ui_spot_20000 with the buttons under one memo",
            Self::CardSpotMemo2000 => "card_spot_2000 with the cards under one memo",
            Self::UiPopup5000 => "5 000 buttons and a menu that opens and closes over them every frame",
            Self::TwoWindows => {
                "600 boxes changing color every frame in the main window and in a second one (egui #4963, #7885); \
                 the fps of the slower window"
            }
            Self::EditorTyping => "a letter typed into a code editor of 5 MB and taken back, one key a frame",
        }
    }

    /// Driven by the wheel, and which node it turns over; the others change on every tick.
    pub const fn wheel(self) -> Option<&'static str> {
        match self {
            Self::WheelMillion => Some(LIST),
            Self::EditorWheel => Some(EDITOR),
            Self::TableWheel => Some(cases::TABLE_BODY),
            Self::TreeWheel => Some(cases::TREE),
            _ => None,
        }
    }

    /// Driven by keys typed into this node.
    pub const fn typing(self) -> Option<&'static str> {
        match self {
            Self::EditorTyping => Some(TYPED),
            _ => None,
        }
    }

    /// The streams this scenario shows.
    pub const fn video(self) -> Option<video::Mode> {
        match self {
            Self::Video1080p60 => Some(video::Mode::Hd60),
            Self::Video2160p30 => Some(video::Mode::Uhd30),
            _ => None,
        }
    }

    /// Driven by the clock: everything that neither turns the wheel nor shows a still screen or the streams.
    pub const fn animated(self) -> bool {
        self.wheel().is_none() && self.typing().is_none() && self.video().is_none() && !matches!(self, Self::Idle)
    }

    /// The key of the page this scenario shows: the driver waits for it before it measures.
    pub fn page(self) -> String {
        format!("scene-{self}")
    }
}

pub fn video_source(index: usize) -> String {
    format!("stream-{index}")
}

pub fn grow() -> LayoutStyle {
    LayoutStyle {
        grow: 1.0,
        basis: Dimension::Px(0.0),
        direction: FlexDirection::Column,
        size: Size {
            width: Dimension::Percent(100.0),
            height: Dimension::Auto,
        },
        ..LayoutStyle::default()
    }
}

/// A row that wraps its children onto as many lines as the width needs, the lines packed at the top.
pub fn wrapped() -> LayoutStyle {
    LayoutStyle {
        direction: FlexDirection::Row,
        wrap: true,
        size: Size {
            width: Dimension::Percent(100.0),
            height: Dimension::Auto,
        },
        ..LayoutStyle::default()
    }
}

/// A progress bar `width` wide: on its own it is as wide as its content, which is nothing.
pub fn sized_bar(key: &str, value: f32, width: f32) -> Element<Msg> {
    Element::container(format!("{key}-box"))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            justify: Justify::Center,
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(progress_bar(key, "level", value))
}

pub fn fixed(width: f32, height: f32) -> Size<Dimension> {
    Size {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
    }
}

fn wall(tick: u64) -> Element<Msg> {
    Element::container("wall")
        .layout(LayoutStyle { gap: 4.0, ..wrapped() })
        .with_children((0..TEXTS).map(|index| {
            let value = (index as u64 * 7919 + tick * 31) % 100_000;
            Element::text(format!("label-{index}"), format!("{value:05}"))
        }))
}

pub fn boxes(tick: u64) -> Element<Msg> {
    Element::container("boxes")
        .layout(LayoutStyle { gap: 2.0, ..wrapped() })
        .with_children((0..BOXES).map(|index| {
            let shade = ((index as u64 * 13 + tick * 5) % 256) as u8;
            Element::container(format!("box-{index}"))
                .layout(LayoutStyle {
                    size: fixed(28.0, 28.0),
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    fill: Some(Token::new(format!("#{shade:02x}{:02x}{:02x}", 255 - shade, shade / 2))),
                    ..Style::default()
                })
        }))
}

fn chart(cx: &ViewCx, tick: u64) -> Element<Msg> {
    let points = (0..POINTS)
        .map(|index| {
            let x = index as f64;
            (
                x,
                ((x + tick as f64 * 40.0) / 300.0).sin() * 50.0 + ((x / 37.0).cos() * 8.0),
            )
        })
        .collect();
    line_chart(
        cx,
        "chart",
        "Moving chart",
        &[Series::new("wave", color::ACCENT, points)],
        1000.0,
        520.0,
    )
    .build()
}

/// The streams in a square grid that fills the page, each stretched over its cell with a label in
/// its corner, as the spikes lay them out.
fn streams(mode: video::Mode) -> Element<Msg> {
    let columns = STREAMS.isqrt() + usize::from(STREAMS.isqrt().pow(2) < STREAMS);
    let rows = STREAMS.div_ceil(columns);
    let fill = Size {
        width: Dimension::Percent(100.0),
        height: Dimension::Percent(100.0),
    };
    Element::container("streams")
        .layout(LayoutStyle {
            display: Display::Grid,
            grid: Grid {
                columns: vec![Track::Fr(1.0); columns],
                rows: vec![Track::Fr(1.0); rows],
                ..Grid::default()
            }
            .into(),
            gap: 4.0,
            grow: 1.0,
            basis: Dimension::Px(0.0),
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Auto,
            },
            ..LayoutStyle::default()
        })
        .with_children((0..STREAMS).map(|index| {
            Element::container(format!("tile-{index}"))
                .layout(LayoutStyle {
                    size: fill,
                    min_size: fixed(0.0, 0.0),
                    ..LayoutStyle::default()
                })
                .child(
                    Element::video(format!("video-{index}"), video_source(index)).layout(LayoutStyle {
                        size: fill,
                        ..LayoutStyle::default()
                    }),
                )
                .child(
                    Element::text(format!("video-label-{index}"), video::label(index, mode))
                        .layout(LayoutStyle {
                            position: Position::Absolute,
                            inset: Edges {
                                top: Some(4.0),
                                left: Some(6.0),
                                ..Edges::default()
                            },
                            ..LayoutStyle::default()
                        })
                        .style(Style {
                            foreground: Some(Token::new(LABEL)),
                            ..Style::default()
                        }),
                )
        }))
}

/// What the scenario shows; `height` is the height of the page.
pub fn view(
    cx: &ViewCx,
    scenario: Scenario,
    tick: u64,
    (fixtures, typed): (&Fixtures, Option<&Editor>),
    height: f32,
) -> Element<Msg> {
    if let Some((mode, kind, count)) = scenario.ui() {
        return Element::container(scenario.page())
            .layout(grow())
            .child(cases::ui_page(cx, mode, kind, count, tick));
    }
    let body = match scenario {
        Scenario::WheelMillion => crate::spike_data::million(cx, height),
        Scenario::EditorWheel => code_editor(cx, EDITOR, "A long file", fixtures.editor())
            .height(height)
            .build(|_| Msg::Ignore),
        Scenario::EditorTyping => code_editor(cx, TYPED, "A long file", typed.unwrap_or_else(|| fixtures.editor()))
            .height(height)
            .build(Msg::Edit),
        Scenario::TextWall => wall(tick),
        Scenario::Animation | Scenario::TwoWindows => boxes(tick),
        Scenario::Chart => chart(cx, tick),
        Scenario::Video1080p60 => streams(video::Mode::Hd60),
        Scenario::Video2160p30 => streams(video::Mode::Uhd30),
        Scenario::Idle => crate::spike_data::still(cx),
        Scenario::ButtonsSpot => cases::buttons_spot(cx, tick),
        Scenario::BigLabel => cases::big_label(tick),
        Scenario::TableWheel => cases::big_table(cx, fixtures, height),
        Scenario::TreeWheel => cases::big_tree(cx, fixtures, height),
        Scenario::Fade => cases::fade(tick),
        Scenario::Nested => cases::nested(tick),
        Scenario::PathLayoutBoxes => cases::path_layout_boxes(tick),
        Scenario::PathGrid => cases::path_grid(tick),
        Scenario::PathOpacityGroups => cases::path_opacity_groups(tick),
        Scenario::PathGradients => cases::path_gradients(tick),
        Scenario::PathScrollNested => cases::path_scroll_nested(tick),
        _ => Element::container("none"),
    };
    Element::container(scenario.page()).layout(grow()).child(body)
}
