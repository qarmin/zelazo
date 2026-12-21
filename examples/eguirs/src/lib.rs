//! The demo of egui.rs rebuilt with zelazo widgets, laid out as the original: a bar on top, a list of the demos on the
//! right, a menu bar, and every open demo a window floating over the rest of the page. Every demo is a module of
//! `demos`, ported from `egui_demo_lib` so that the two can be compared side by side.

mod cli;
pub mod demos;

pub use cli::{USAGE, run};
use demos::{
    Demo, about, band, clipboard_test, code_example, cursor_test, dancing_strings, drag_and_drop, font_book,
    frame_demo, grid_test, highlighting, input_history, interactive_container, layout_test, misc, modals, multi_touch,
    paint_bezier, painting, panels, password, popups, scene, scrolling, sliders, strip, table_demo, text_edit,
    text_layout, tooltips, undo_redo, widget_gallery, window_options, window_resize,
};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, Size};
pub use zelazo_shell::cli::CliError;
use zelazo_theme::{Builtin, Theme};
use zelazo_widgets::{
    ButtonKind, FloatingWindows, Menu, MenuBarInput, MenuBarState, MenuItem, WindowInput, button, column,
    floating_windows, heading, label, menu_bar, muted, row, separator,
};

const SIDE_WIDTH: f32 = 180.0;
const TOP_BAR_HEIGHT: f32 = 44.0;
const MENU_BAR_HEIGHT: f32 = 36.0;
const BACKEND_WIDTH: f32 = 260.0;
const WINDOWS_KEY: &str = "windows";
const DEFAULT_OPEN: [Demo; 3] = [Demo::About, Demo::CodeExample, Demo::WidgetGallery];
const THEMES: [(Builtin, &str); 2] = [(Builtin::Dark, "Dark"), (Builtin::Light, "Light")];
const MENUS: [(&str, [(&str, &str); 3]); 1] = [(
    "File",
    [
        ("Organize Windows", "Ctrl+Shift+O"),
        ("Reset zelazors", "Ctrl+Shift+R"),
        ("Close all windows", ""),
    ],
)];

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Toggle(Demo),
    Windows(WindowInput),
    Theme(Builtin),
    Backend,
    Organize,
    Reset,
    Menu(MenuBarInput),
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
    Band(band::Msg),
    PaintBezier(paint_bezier::Msg),
    Painting(painting::Msg),
    Popups(popups::Msg),
    Dancing(dancing_strings::Msg),
    DragAndDrop(drag_and_drop::Msg),
    Frame(frame_demo::Msg),
    Clipboard(clipboard_test::Msg),
    Cursor(cursor_test::Msg),
    Grid(grid_test::Msg),
    Layout(layout_test::Msg),
    InputHistory(input_history::Msg),
    Misc(misc::Msg),
    WindowOptions(window_options::Msg),
    WindowResize(window_resize::Msg),
    Scene(scene::Msg),
    MultiTouch(multi_touch::Msg),
    FontBook(font_book::Msg),
    Highlighting(highlighting::Msg),
    TextLayout(text_layout::Msg),
    UndoRedo(undo_redo::Msg),
    Container(interactive_container::Msg),
}

pub struct EguiRs {
    windows: FloatingWindows,
    theme: Builtin,
    backend_open: bool,
    menu: MenuBarState,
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
    band: band::State,
    paint_bezier: paint_bezier::State,
    painting: painting::State,
    popups: popups::State,
    dancing: dancing_strings::State,
    drag_and_drop: drag_and_drop::State,
    frame: frame_demo::State,
    clipboard: clipboard_test::State,
    grid: grid_test::State,
    layout: layout_test::State,
    input_history: input_history::State,
    misc: misc::State,
    window_options: window_options::State,
    window_resize: window_resize::State,
    scene: scene::State,
    multi_touch: multi_touch::State,
    font_book: font_book::State,
    highlighting: highlighting::State,
    text_layout: text_layout::State,
    undo_redo: undo_redo::State,
    container: interactive_container::State,
}

impl Default for EguiRs {
    fn default() -> Self {
        Self::new()
    }
}

impl EguiRs {
    pub fn new() -> Self {
        Self::with_open(&DEFAULT_OPEN)
    }

    /// The app with only `demo` open.
    pub fn showing(demo: Demo) -> Self {
        Self::with_open(&[demo])
    }

    fn with_open(open: &[Demo]) -> Self {
        let band_open = open.contains(&Demo::Band);
        let mut windows = FloatingWindows::default();
        for demo in open {
            windows.open(demo.key(), demo.width());
        }
        let mut app = Self {
            windows,
            theme: Builtin::Dark,
            backend_open: false,
            menu: MenuBarState::default(),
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
            band: band::State::default(),
            paint_bezier: paint_bezier::State::default(),
            painting: painting::State::default(),
            popups: popups::State::default(),
            dancing: dancing_strings::State::new(),
            drag_and_drop: drag_and_drop::State::default(),
            frame: frame_demo::State::default(),
            clipboard: clipboard_test::State::default(),
            grid: grid_test::State::default(),
            layout: layout_test::State::default(),
            input_history: input_history::State::default(),
            misc: misc::State::default(),
            window_options: window_options::State::default(),
            window_resize: window_resize::State::default(),
            scene: scene::State::default(),
            multi_touch: multi_touch::State::default(),
            font_book: font_book::State::default(),
            highlighting: highlighting::State::default(),
            text_layout: text_layout::State::default(),
            undo_redo: undo_redo::State::default(),
            container: interactive_container::State::default(),
        };
        if !band_open {
            app.band.stop();
        }
        if !open.contains(&Demo::DancingStrings) {
            app.dancing.stop();
        }
        app
    }

    pub fn is_open(&self, demo: Demo) -> bool {
        self.windows.contains(demo.key())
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
            Some(Demo::Band) => self.band.view(cx).map(Msg::Band),
            Some(Demo::PaintBezier) => self.paint_bezier.view(cx).map(Msg::PaintBezier),
            Some(Demo::Painting) => self.painting.view(cx).map(Msg::Painting),
            Some(Demo::Popups) => self.popups.view(cx).map(Msg::Popups),
            Some(Demo::DancingStrings) => self.dancing.view(cx).map(Msg::Dancing),
            Some(Demo::DragAndDrop) => self.drag_and_drop.view(cx).map(Msg::DragAndDrop),
            Some(Demo::Frame) => self.frame.view(cx).map(Msg::Frame),
            Some(Demo::ClipboardTest) => self.clipboard.view(cx).map(Msg::Clipboard),
            Some(Demo::CursorTest) => cursor_test::view(cx).map(Msg::Cursor),
            Some(Demo::GridTest) => self.grid.view(cx).map(Msg::Grid),
            Some(Demo::LayoutTest) => self.layout.view(cx).map(Msg::Layout),
            Some(Demo::InputHistory) => self.input_history.view(cx).map(Msg::InputHistory),
            Some(Demo::Misc) => self.misc.view(cx).map(Msg::Misc),
            Some(Demo::WindowOptions) => self.window_options.view(cx).map(Msg::WindowOptions),
            Some(Demo::WindowResize) => self.window_resize.view(cx).map(Msg::WindowResize),
            Some(Demo::Scene) => self.scene.view(cx).map(Msg::Scene),
            Some(Demo::MultiTouch) => self.multi_touch.view(cx).map(Msg::MultiTouch),
            Some(Demo::FontBook) => self.font_book.view(cx).map(Msg::FontBook),
            Some(Demo::Strip) => strip::view(),
            Some(Demo::Highlighting) => self.highlighting.view(cx).map(Msg::Highlighting),
            Some(Demo::TextLayout) => self.text_layout.view(cx).map(Msg::TextLayout),
            Some(Demo::UndoRedo) => self.undo_redo.view(cx).map(Msg::UndoRedo),
            Some(Demo::InteractiveContainer) => self.container.view(cx).map(Msg::Container),
            None => muted("missing", format!("no demo {panel}")),
        }
    }

    fn top_bar(&self, cx: &ViewCx) -> Element<Msg> {
        let themes = THEMES.map(|(theme, name)| {
            let kind = if self.theme == theme {
                ButtonKind::Primary
            } else {
                ButtonKind::Ghost
            };
            button(cx, format!("theme-{name}"), name)
                .kind(kind)
                .on_press(Msg::Theme(theme))
        });
        let backend = button(cx, "backend", "Backend")
            .kind(if self.backend_open {
                ButtonKind::Primary
            } else {
                ButtonKind::Ghost
            })
            .on_press(Msg::Backend);
        let demo = button(cx, "app-demo", "Demo")
            .kind(ButtonKind::Primary)
            .on_press(Msg::Organize);
        row(cx, "top", Space::Sm, themes.into_iter().chain([backend, demo])).layout(LayoutStyle {
            gap: cx.space(Space::Sm),
            padding: Edges::symmetric(cx.space(Space::Xs), cx.space(Space::Md)),
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(TOP_BAR_HEIGHT),
            },
            shrink: 0.0,
            align_items: zelazo_ir::Align::Center,
            ..LayoutStyle::default()
        })
    }

    fn menu_bar(&self, cx: &ViewCx) -> Element<Msg> {
        let menus = Self::menus();
        menu_bar(cx, "menu", &menus, self.menu, Msg::Menu).layout(LayoutStyle {
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(MENU_BAR_HEIGHT),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
    }

    fn menus() -> Vec<Menu> {
        MENUS
            .iter()
            .map(|(title, items)| {
                Menu::new(
                    *title,
                    items.iter().map(|(name, shortcut)| {
                        let item = MenuItem::new(*name);
                        if shortcut.is_empty() {
                            item
                        } else {
                            item.shortcut(*shortcut)
                        }
                    }),
                )
            })
            .collect()
    }

    fn side(&self, cx: &ViewCx) -> Element<Msg> {
        let toggle = |demo: Demo| {
            let kind = if self.is_open(demo) {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            button(cx, format!("open-{}", demo.key()), demo.name())
                .kind(kind)
                .on_press(Msg::Toggle(demo))
        };
        let others = Demo::ALL
            .into_iter()
            .filter(|&demo| demo != Demo::About && !demo.is_test())
            .map(toggle);
        let tests = Demo::ALL.into_iter().filter(|demo| demo.is_test()).map(toggle);
        column(
            cx,
            "side",
            Space::Sm,
            [
                heading("side-logo", "zelazors"),
                toggle(Demo::About),
                separator("side-rule-1"),
            ]
            .into_iter()
            .chain(others)
            .chain([separator("side-tests"), muted("side-tests-title", "Tests")])
            .chain(tests)
            .chain([
                separator("side-rule-2"),
                button(cx, "organize", "Organize windows").on_press(Msg::Organize),
            ]),
        )
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Sm),
            padding: Edges::all(cx.space(Space::Md)),
            size: Size {
                width: Dimension::Px(SIDE_WIDTH),
                height: Dimension::Percent(100.0),
            },
            shrink: 0.0,
            overflow_y: zelazo_ir::Overflow::Scroll,
            ..LayoutStyle::default()
        })
    }

    fn backend_panel(&self, cx: &ViewCx) -> Element<Msg> {
        let (width, height) = cx.window_size();
        column(
            cx,
            "backend-panel",
            Space::Sm,
            [
                heading("backend-title", "Backend"),
                separator("backend-rule"),
                label("backend-window", format!("Window: {width:.0} x {height:.0}")),
                label("backend-theme", format!("Theme: {:?}", self.theme)),
                muted(
                    "backend-note",
                    "Drawn by zelazo: the CPU renderer or wgpu, into one canvas.",
                ),
                separator("backend-rule-2"),
                button(cx, "backend-reset", "Reset zelazors").on_press(Msg::Reset),
            ],
        )
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Sm),
            padding: Edges::all(cx.space(Space::Md)),
            size: Size {
                width: Dimension::Px(BACKEND_WIDTH),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
    }

    /// What the floating windows may use: the window less the bars and the panels around them.
    fn windows_area(&self, cx: &ViewCx) -> (f32, f32) {
        let (width, height) = cx.window_size();
        let backend = if self.backend_open { BACKEND_WIDTH } else { 0.0 };
        (
            (width - SIDE_WIDTH - backend).max(0.0),
            (height - TOP_BAR_HEIGHT - MENU_BAR_HEIGHT).max(0.0),
        )
    }

    fn run_menu(&mut self, input: MenuBarInput) {
        match self.menu.apply(input, MENUS.len()) {
            Some((0, 0)) => self.windows.organize(),
            Some((0, 1)) => *self = Self::with_open(&DEFAULT_OPEN),
            Some((0, 2)) => self.windows = FloatingWindows::default(),
            _ => {}
        }
    }
}

impl App for EguiRs {
    type Msg = Msg;

    fn init(&mut self) -> Task<Msg> {
        let mut tasks = vec![];
        if self.is_open(Demo::Band) {
            tasks.push(self.band.start().map(Msg::Band));
        }
        if self.is_open(Demo::DancingStrings) {
            tasks.push(self.dancing.open().map(Msg::Dancing));
        }
        Task::batch(tasks)
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Toggle(demo) if self.is_open(demo) => {
                self.windows.close(demo.key());
                match demo {
                    Demo::Band => self.band.stop(),
                    Demo::DancingStrings => self.dancing.stop(),
                    _ => {}
                }
            }
            Msg::Toggle(demo) => {
                self.windows.open(demo.key(), demo.width());
                self.windows
                    .set_options(Demo::WindowOptions.key(), self.window_options.options());
                match demo {
                    Demo::Band => return self.band.update(band::Msg::Run(true)).map(Msg::Band),
                    Demo::DancingStrings => return self.dancing.open().map(Msg::Dancing),
                    _ => {}
                }
            }
            Msg::Windows(input) => {
                self.windows.apply(input);
                if !self.is_open(Demo::Band) {
                    self.band.stop();
                }
                if !self.is_open(Demo::DancingStrings) {
                    self.dancing.stop();
                }
            }
            Msg::Theme(theme) => {
                self.theme = theme;
                return Task::set_theme(Theme::builtin(theme));
            }
            Msg::Backend => self.backend_open = !self.backend_open,
            Msg::Organize => self.windows.organize(),
            Msg::Reset => {
                let theme = self.theme;
                *self = Self::with_open(&DEFAULT_OPEN);
                self.theme = theme;
            }
            Msg::Menu(input) => self.run_menu(input),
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
            Msg::Band(msg) => return self.band.update(msg).map(Msg::Band),
            Msg::PaintBezier(msg) => self.paint_bezier.update(msg),
            Msg::Painting(msg) => self.painting.update(msg),
            Msg::Popups(msg) => self.popups.update(msg),
            Msg::Dancing(msg) => return self.dancing.update(msg).map(Msg::Dancing),
            Msg::DragAndDrop(msg) => self.drag_and_drop.update(msg),
            Msg::Frame(msg) => self.frame.update(msg),
            Msg::Clipboard(msg) => return self.clipboard.update(msg).map(Msg::Clipboard),
            Msg::Cursor(cursor_test::Msg::Pressed) => {}
            Msg::Grid(msg) => self.grid.update(msg),
            Msg::Layout(msg) => self.layout.update(msg),
            Msg::InputHistory(msg) => self.input_history.update(msg),
            Msg::Misc(msg) => self.misc.update(msg),
            Msg::WindowResize(msg) => self.window_resize.update(msg),
            Msg::WindowOptions(msg) => {
                self.window_options.update(msg);
                self.windows
                    .set_options(Demo::WindowOptions.key(), self.window_options.options());
            }
            Msg::Scene(msg) => self.scene.update(msg),
            Msg::MultiTouch(msg) => self.multi_touch.update(msg),
            Msg::FontBook(msg) => return self.font_book.update(msg).map(Msg::FontBook),
            Msg::Highlighting(msg) => self.highlighting.update(msg),
            Msg::TextLayout(msg) => self.text_layout.update(msg),
            Msg::UndoRedo(msg) => self.undo_redo.update(msg),
            Msg::Container(msg) => self.container.update(msg),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let windows = floating_windows(
            cx,
            WINDOWS_KEY,
            &self.windows,
            self.windows_area(cx),
            |key| match Demo::from_key(key) {
                Some(Demo::WindowOptions) => self.window_options.title().to_owned(),
                Some(demo) => demo.name().to_owned(),
                None => key.to_owned(),
            },
            |key| self.content(cx, key),
            Msg::Windows,
        );
        let center = Element::container("center")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(self.menu_bar(cx))
            .child(windows);
        let mut body = vec![];
        if self.backend_open {
            body.push(self.backend_panel(cx));
        }
        body.extend([center, self.side(cx)]);
        Element::container("eguirs")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .child(self.top_bar(cx))
            .child(
                Element::container("body")
                    .layout(LayoutStyle {
                        align_items: zelazo_ir::Align::Start,
                        grow: 1.0,
                        min_size: Size {
                            width: Dimension::Auto,
                            height: Dimension::Px(0.0),
                        },
                        ..LayoutStyle::default()
                    })
                    .with_children(body),
            )
            .with_children(
                self.modals
                    .overlay(cx)
                    .into_iter()
                    .map(|dialog| dialog.map(Msg::Modals)),
            )
    }
}
