//! The demo of egui.rs rebuilt with zelazo widgets: the list of demos on the right, the open ones as tabs of a dock on
//! the left. Every demo is a module of `demos`, ported from `egui_demo_lib` so that the two can be compared side by side.

mod cli;
pub mod demos;

pub use cli::{USAGE, run};
use demos::{
    Demo, about, code_example, modals, panels, password, scrolling, sliders, table_demo, text_edit, tooltips,
    widget_gallery,
};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Size};
pub use zelazo_shell::cli::CliError;
use zelazo_theme::{Builtin, Theme};
use zelazo_widgets::{
    ButtonKind, DockInput, DockNode, DockState, button, column, dock, heading, muted, row, separator,
};

const SIDE_WIDTH: f32 = 210.0;
const TOP_BAR_HEIGHT: f32 = 56.0;
const MIN_DOCK: (f32, f32) = (320.0, 240.0);
const DEFAULT_OPEN: [Demo; 2] = [Demo::WidgetGallery, Demo::About];

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Open(Demo),
    Dock(DockInput),
    Theme(Builtin),
    Reset,
    Gallery(widget_gallery::Msg),
    Sliders(sliders::Msg),
    TextEdit(text_edit::Msg),
    Table(table_demo::Msg),
    Modals(modals::Msg),
    Panels(panels::Msg),
    Password(password::Msg),
    Scrolling(scrolling::Msg),
    Tooltips(tooltips::Msg),
    CodeExample(code_example::Msg),
}

pub struct EguiRs {
    dock: DockState,
    gallery: widget_gallery::State,
    sliders: sliders::State,
    text_edit: text_edit::State,
    table: table_demo::State,
    modals: modals::State,
    panels: panels::State,
    password: password::State,
    scrolling: scrolling::State,
    tooltips: tooltips::State,
    code_example: code_example::State,
}

impl Default for EguiRs {
    fn default() -> Self {
        Self::new()
    }
}

impl EguiRs {
    pub fn new() -> Self {
        Self {
            dock: Self::first_dock(),
            gallery: widget_gallery::State::default(),
            sliders: sliders::State::default(),
            text_edit: text_edit::State::default(),
            table: table_demo::State::default(),
            modals: modals::State::default(),
            panels: panels::State::default(),
            password: password::State::default(),
            scrolling: scrolling::State::default(),
            tooltips: tooltips::State::default(),
            code_example: code_example::State::default(),
        }
    }

    /// The app with only `demo` open.
    pub fn showing(demo: Demo) -> Self {
        let mut app = Self::new();
        app.dock = DockState::new(DockNode::tabs([demo.key()]));
        app
    }

    pub fn is_open(&self, demo: Demo) -> bool {
        self.dock.contains(demo.key())
    }

    fn first_dock() -> DockState {
        DockState::new(DockNode::tabs(DEFAULT_OPEN.map(Demo::key)))
    }

    fn content(&self, cx: &ViewCx, panel: &str) -> Element<Msg> {
        match Demo::from_key(panel) {
            Some(Demo::About) => about::view(cx),
            Some(Demo::WidgetGallery) => self.gallery.view(cx).map(Msg::Gallery),
            Some(Demo::Sliders) => self.sliders.view(cx).map(Msg::Sliders),
            Some(Demo::TextEdit) => self.text_edit.view(cx).map(Msg::TextEdit),
            Some(Demo::Table) => self.table.view(cx).map(Msg::Table),
            Some(Demo::Modals) => self.modals.view(cx).map(Msg::Modals),
            Some(Demo::Panels) => self.panels.view(cx).map(Msg::Panels),
            Some(Demo::Password) => self.password.view(cx).map(Msg::Password),
            Some(Demo::Scrolling) => self.scrolling.view(cx).map(Msg::Scrolling),
            Some(Demo::Tooltips) => self.tooltips.view(cx).map(Msg::Tooltips),
            Some(Demo::CodeExample) => self.code_example.view(cx).map(Msg::CodeExample),
            None => muted("missing", format!("no demo {panel}")),
        }
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(cx.space(Space::Md)),
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Percent(100.0),
            },
            overflow_y: Overflow::ScrollHidden,
            ..LayoutStyle::default()
        })
        .drag_scrolls(None)
    }

    fn side(&self, cx: &ViewCx) -> Element<Msg> {
        let demos = Demo::ALL.map(|demo| {
            let kind = if self.dock.contains(demo.key()) {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            button(cx, format!("open-{}", demo.key()), demo.name())
                .kind(kind)
                .on_press(Msg::Open(demo))
        });
        column(
            cx,
            "side",
            Space::Sm,
            [heading("side-title", "egui demos")].into_iter().chain(demos).chain([
                separator("side-rule"),
                button(cx, "reset", "Reset egui").on_press(Msg::Reset),
            ]),
        )
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Sm),
            size: Size {
                width: Dimension::Px(SIDE_WIDTH),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
    }

    fn dock_size(cx: &ViewCx) -> (f32, f32) {
        let (width, height) = cx.window_size();
        let padding = 4.0 * cx.space(Space::Md);
        (
            (width - SIDE_WIDTH - padding).max(MIN_DOCK.0),
            (height - TOP_BAR_HEIGHT - padding).max(MIN_DOCK.1),
        )
    }
}

impl App for EguiRs {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open(demo) if self.dock.contains(demo.key()) => {
                self.dock.apply(DockInput::Close(demo.key().to_owned()));
            }
            Msg::Open(demo) => self.dock.open(demo.key()),
            Msg::Dock(input) => self.dock.apply(input),
            Msg::Theme(theme) => return Task::set_theme(Theme::builtin(theme)),
            Msg::Reset => *self = Self::new(),
            Msg::Gallery(msg) => self.gallery.update(msg),
            Msg::Sliders(msg) => self.sliders.update(msg),
            Msg::TextEdit(msg) => return self.text_edit.update(msg).map(Msg::TextEdit),
            Msg::Table(msg) => self.table.update(msg),
            Msg::Modals(msg) => self.modals.update(msg),
            Msg::Panels(msg) => self.panels.update(msg),
            Msg::Password(msg) => self.password.update(msg),
            Msg::Scrolling(msg) => self.scrolling.update(msg),
            Msg::Tooltips(msg) => self.tooltips.update(msg),
            Msg::CodeExample(msg) => return self.code_example.update(msg).map(Msg::CodeExample),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let themes = [Builtin::Dark, Builtin::Light].map(|theme| {
            button(cx, format!("theme-{theme:?}"), format!("{theme:?}"))
                .secondary()
                .on_press(Msg::Theme(theme))
        });
        let top = row(
            cx,
            "top",
            Space::Sm,
            [heading("title", "egui demo")].into_iter().chain(themes),
        );
        let area = dock(
            cx,
            "dock",
            &self.dock,
            Self::dock_size(cx),
            |panel| Demo::from_key(panel).map_or_else(|| panel.to_owned(), |demo| demo.name().to_owned()),
            |panel| self.content(cx, panel),
            Msg::Dock,
        );
        Element::container("eguirs")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Md),
                padding: Edges::all(cx.space(Space::Md)),
                ..LayoutStyle::default()
            })
            .child(top)
            .with_children(
                self.modals
                    .overlay(cx)
                    .into_iter()
                    .map(|dialog| dialog.map(Msg::Modals)),
            )
            .child(row(cx, "body", Space::Md, [area, self.side(cx)]).layout(LayoutStyle {
                gap: cx.space(Space::Md),
                align_items: zelazo_ir::Align::Start,
                ..LayoutStyle::default()
            }))
    }
}
