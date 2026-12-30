//! The fixed parts of the page around the windows: the top bar, the menu bar, the list of demos and the backend panel.

use super::{
    BACKEND_WIDTH, ButtonKind, Demo, Dimension, Edges, EguiRs, Element, FlexDirection, LayoutStyle, MENU_BAR_HEIGHT,
    MENUS, Menu, MenuItem, Msg, SIDE_WIDTH, Size, Space, THEMES, TOP_BAR_HEIGHT, ViewCx, button, column, heading,
    label, menu_bar, muted, row, separator,
};

impl EguiRs {
    pub(crate) fn top_bar(&self, cx: &ViewCx) -> Element<Msg> {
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

    pub(crate) fn menu_bar(&self, cx: &ViewCx) -> Element<Msg> {
        let menus = Self::menus();
        menu_bar(cx, "menu", &menus, self.menu, Msg::Menu).layout(LayoutStyle {
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(cx.line_box(MENU_BAR_HEIGHT)),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
    }

    pub(crate) fn menus() -> Vec<Menu> {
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

    pub(crate) fn side(&self, cx: &ViewCx) -> Element<Msg> {
        let toggle = |demo: Demo| {
            let kind = if self.is_open(demo) {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            button(cx, format!("open-{}", demo.key()), demo.name())
                .ellipsis()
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
                width: Dimension::Px(cx.beside_text(SIDE_WIDTH)),
                height: Dimension::Percent(100.0),
            },
            shrink: 0.0,
            overflow_y: zelazo_ir::Overflow::Scroll,
            ..LayoutStyle::default()
        })
    }

    pub(crate) fn backend_panel(&self, cx: &ViewCx) -> Element<Msg> {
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
}
