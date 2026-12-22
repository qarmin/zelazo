use zelazo_app::{Element, Space, ViewCx};
use zelazo_widgets::{ElementExt, WindowOptions, checkbox, column, label, muted, row_wrap, text_input};

pub const DEFAULT_TITLE: &str = "Window Options";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Title(String),
    TitleBar(bool),
    Closable(bool),
    Collapsible(bool),
    Movable(bool),
    Resizable(bool),
}

pub struct State {
    title: String,
    options: WindowOptions,
}

impl Default for State {
    fn default() -> Self {
        Self {
            title: DEFAULT_TITLE.to_owned(),
            options: WindowOptions::default(),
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
                muted(
                    "wo-note",
                    "Without a title bar, drag the window by its body; without a close button, use the list.",
                ),
            ],
        )
    }
}
