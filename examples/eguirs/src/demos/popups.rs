use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Dimension, Edges, FlexDirection, Layer, LayoutStyle, Position, Size, Style,
    tokens::{color, elevation, radius},
};
use zelazo_widgets::{
    ButtonKind, MenuItem, button, checkbox, column, context_menu, label, muted, radio_group, row_wrap, slider,
};

const ANCHOR: (f32, f32) = (130.0, 32.0);
const POPUP: (f32, f32) = (190.0, 120.0);
const SIDES: [&str; 4] = ["Top", "Bottom", "Left", "Right"];
const ALIGNS: [&str; 3] = ["Start", "Center", "End"];
const CLOSES: [&str; 3] = ["Close on click", "Close on click outside", "Ignore clicks"];
const MENU_AREA: (f32, f32) = (260.0, 70.0);
const MENU_ITEMS: [&str; 4] = ["Open...", "Rename", "Delete", "Properties"];
const SIDE_VALUES: [Side; 4] = [Side::Top, Side::Bottom, Side::Left, Side::Right];
const ALIGN_VALUES: [Align; 3] = [Align::Start, Align::Center, Align::End];
const CLOSE_VALUES: [Close; 3] = [Close::OnClick, Close::OnClickOutside, Close::Ignore];
const DEFAULT_GAP: f64 = 4.0;
const MAX_GAP: f64 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Align {
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Close {
    OnClick,
    OnClickOutside,
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Toggle,
    Side(usize),
    Align(usize),
    Gap(f64),
    Close(usize),
    Inside,
    Outside,
    Checked(bool),
    Menu(f32, f32),
    Pick(usize),
    CloseMenu,
}

pub struct State {
    open: bool,
    side: Side,
    align: Align,
    gap: f32,
    close: Close,
    checked: bool,
    menu: Option<(f32, f32)>,
    picked: Option<usize>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            open: false,
            side: Side::Bottom,
            align: Align::Start,
            gap: DEFAULT_GAP as f32,
            close: Close::OnClick,
            checked: true,
            menu: None,
            picked: None,
        }
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Toggle => self.open = !self.open,
            Msg::Side(index) => self.side = SIDE_VALUES.get(index).copied().unwrap_or(self.side),
            Msg::Align(index) => self.align = ALIGN_VALUES.get(index).copied().unwrap_or(self.align),
            Msg::Gap(gap) => self.gap = gap as f32,
            Msg::Close(index) => self.close = CLOSE_VALUES.get(index).copied().unwrap_or(self.close),
            Msg::Inside => self.open &= self.close != Close::OnClick,
            Msg::Outside => self.open &= self.close == Close::Ignore,
            Msg::Checked(checked) => self.checked = checked,
            Msg::Menu(x, y) => self.menu = Some((x, y)),
            Msg::Pick(index) => {
                self.picked = Some(index);
                self.menu = None;
            }
            Msg::CloseMenu => self.menu = None,
        }
    }

    /// Where the popup's corner lies from the anchor's, on the side and alignment chosen, `gap` away from it.
    fn inset(&self) -> Edges<Option<f32>> {
        let across = |anchor: f32, popup: f32| match self.align {
            Align::Start => 0.0,
            Align::Center => (anchor - popup) / 2.0,
            Align::End => anchor - popup,
        };
        let none = Edges {
            top: None,
            left: None,
            right: None,
            bottom: None,
        };
        match self.side {
            Side::Top => Edges {
                bottom: Some(ANCHOR.1 + self.gap),
                left: Some(across(ANCHOR.0, POPUP.0)),
                ..none
            },
            Side::Bottom => Edges {
                top: Some(ANCHOR.1 + self.gap),
                left: Some(across(ANCHOR.0, POPUP.0)),
                ..none
            },
            Side::Left => Edges {
                right: Some(ANCHOR.0 + self.gap),
                top: Some(across(ANCHOR.1, POPUP.1)),
                ..none
            },
            Side::Right => Edges {
                left: Some(ANCHOR.0 + self.gap),
                top: Some(across(ANCHOR.1, POPUP.1)),
                ..none
            },
        }
    }

    fn popup(&self, cx: &ViewCx) -> Element<Msg> {
        let mut style = Style {
            fill: Some(color::SURFACE.into()),
            border: Some(color::BORDER.into()),
            radius: Some(radius::SM.into()),
            ..Style::default()
        };
        style.effects.elevation = Some(elevation::HIGH.into());
        column(
            cx,
            "pop-popup",
            Space::Sm,
            [
                label("pop-popup-text", "This is a popup"),
                checkbox(cx, "pop-popup-check", "Checkbox", self.checked).on_toggle(Msg::Checked),
                button(cx, "pop-popup-open", "Open...").on_press(Msg::Inside),
            ],
        )
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: self.inset(),
            direction: FlexDirection::Column,
            padding: Edges::all(cx.space(Space::Md)),
            gap: cx.space(Space::Sm),
            size: Size {
                width: Dimension::Px(POPUP.0),
                height: Dimension::Px(POPUP.1),
            },
            ..LayoutStyle::default()
        })
        .style(style)
        .layer(Layer::Popup)
        .on_press_outside(Msg::Outside)
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let anchor = Element::container("pop-anchor")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(ANCHOR.0),
                    height: Dimension::Px(ANCHOR.1),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(
                button(cx, "pop-open", if self.open { "Close popup" } else { "Open popup" })
                    .kind(ButtonKind::Primary)
                    .on_press(Msg::Toggle),
            )
            .with_children(self.open.then(|| self.popup(cx)));
        let menu_area = Element::container("pop-area")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(MENU_AREA.0),
                    height: Dimension::Auto,
                },
                min_size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(MENU_AREA.1),
                },
                padding: Edges::all(cx.space(Space::Md)),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                border: Some(color::BORDER.into()),
                radius: Some(radius::SM.into()),
                ..Style::default()
            })
            .named("Context menu area")
            .child(muted("pop-area-text", "Right-click (or long press) for a context menu"))
            .on_context_menu(|press| Msg::Menu(press.x, press.y))
            .with_children(self.menu.map(|at| {
                context_menu(
                    cx,
                    "pop-menu",
                    at,
                    MENU_ITEMS.map(MenuItem::new),
                    Msg::Pick,
                    Msg::CloseMenu,
                )
            }));
        let picked = self
            .picked
            .and_then(|index| MENU_ITEMS.get(index))
            .map_or_else(|| "Nothing picked yet".to_owned(), |item| format!("Picked: {item}"));
        column(
            cx,
            "popups",
            Space::Md,
            [
                label(
                    "pop-note",
                    "A popup opens next to its anchor; the options say where and when it closes.",
                ),
                row_wrap(
                    cx,
                    "pop-side-row",
                    Space::Md,
                    [
                        muted("pop-side-name", "Side"),
                        radio_group(cx, "pop-side", "Side", SIDES, Some(self.side as usize))
                            .horizontal()
                            .on_select(Msg::Side),
                    ],
                ),
                row_wrap(
                    cx,
                    "pop-align-row",
                    Space::Md,
                    [
                        muted("pop-align-name", "Align"),
                        radio_group(cx, "pop-align", "Align", ALIGNS, Some(self.align as usize))
                            .horizontal()
                            .on_select(Msg::Align),
                    ],
                ),
                row_wrap(
                    cx,
                    "pop-gap-row",
                    Space::Md,
                    [
                        muted("pop-gap-name", "Gap"),
                        slider("pop-gap", "Gap", f64::from(self.gap), 0.0..=MAX_GAP)
                            .width(160.0)
                            .on_change(Msg::Gap),
                        muted("pop-gap-value", format!("{:.0}", self.gap)),
                    ],
                ),
                radio_group(cx, "pop-close", "Close behavior", CLOSES, Some(self.close as usize))
                    .horizontal()
                    .on_select(Msg::Close),
                row_wrap(
                    cx,
                    "pop-anchor-row",
                    Space::Lg,
                    [
                        anchor,
                        label(
                            "pop-state",
                            if self.open {
                                "The popup is open"
                            } else {
                                "The popup is closed"
                            },
                        ),
                    ],
                ),
                menu_area,
                muted("pop-picked", picked),
            ],
        )
    }
}
