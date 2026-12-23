use zelazo_app::{Element, Space, ViewCx};
use zelazo_widgets::{
    ElementExt, WindowAnchor, WindowCorner, WindowOptions, checkbox, column, label, muted, radio_group, row_wrap,
    text_input,
};

/// The corners a window can be anchored to, as the choice names them.
const CORNERS: [(&str, WindowCorner); 4] = [
    ("top left", WindowCorner::TopLeft),
    ("top right", WindowCorner::TopRight),
    ("bottom left", WindowCorner::BottomLeft),
    ("bottom right", WindowCorner::BottomRight),
];
const ANCHOR_MARGIN: (f32, f32) = (12.0, 12.0);

pub const DEFAULT_TITLE: &str = "Window Options";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Title(String),
    TitleBar(bool),
    Closable(bool),
    Collapsible(bool),
    Movable(bool),
    Resizable(bool),
    Anchored(bool),
    Corner(usize),
}

pub struct State {
    title: String,
    options: WindowOptions,
    corner: usize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            title: DEFAULT_TITLE.to_owned(),
            options: WindowOptions::default(),
            corner: 1,
        }
    }
}

impl State {
    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn options(&self) -> WindowOptions {
        self.options
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Title(title) => self.title = title,
            Msg::TitleBar(on) => self.options.title_bar = on,
            Msg::Closable(on) => self.options.closable = on,
            Msg::Collapsible(on) => self.options.collapsible = on,
            Msg::Movable(on) => self.options.movable = on,
            Msg::Resizable(on) => self.options.resizable = on,
            Msg::Anchored(on) => self.options.anchor = on.then(|| self.anchor()),
            Msg::Corner(corner) => {
                self.corner = corner;
                self.options.anchor = Some(self.anchor());
            }
        }
    }

    fn anchor(&self) -> WindowAnchor {
        WindowAnchor {
            corner: CORNERS
                .get(self.corner)
                .map_or(WindowCorner::TopLeft, |(_, corner)| *corner),
            margin: ANCHOR_MARGIN,
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let options = self.options;
        column(
            cx,
            "window-options",
            Space::Sm,
            [
                row_wrap(
                    cx,
                    "wo-title-row",
                    Space::Sm,
                    [
                        label("wo-title-label", "title:"),
                        text_input(cx, "wo-title", "Title", self.title.clone())
                            .build()
                            .on_input(Msg::Title),
                    ],
                ),
                checkbox(cx, "wo-title-bar", "title_bar", options.title_bar).on_toggle(Msg::TitleBar),
                checkbox(cx, "wo-closable", "closable", options.closable).on_toggle(Msg::Closable),
                checkbox(cx, "wo-collapsible", "collapsible", options.collapsible).on_toggle(Msg::Collapsible),
                checkbox(cx, "wo-movable", "movable", options.movable).on_toggle(Msg::Movable),
                checkbox(cx, "wo-resizable", "resizable", options.resizable).on_toggle(Msg::Resizable),
                checkbox(cx, "wo-anchored", "anchored", options.anchor.is_some()).on_toggle(Msg::Anchored),
                radio_group(
                    cx,
                    "wo-corner",
                    "Corner",
                    CORNERS.map(|(name, _)| name),
                    options.anchor.map(|_| self.corner),
                )
                .horizontal()
                .on_select(Msg::Corner),
                muted(
                    "wo-note",
                    "Without a title bar, drag the window by its body; without a close button, use the list.",
                ),
            ],
        )
    }
}
