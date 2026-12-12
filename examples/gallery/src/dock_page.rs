//! The Dock page: a dock of five panels under a menu bar; a tab let go outside the dock opens its panel in a window
//! of its own, and closing that window puts it back.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{FlexDirection, LayoutStyle, WindowId};
use zelazo_widgets::{DockNode, DockState, Menu, MenuItem, Split, dock, menu_bar, muted};

use crate::{Gallery, Msg};

pub(crate) fn title(panel: &str) -> String {
    match panel {
        "files" => "Files",
        "main" => "main.rs",
        "notes" => "Notes",
        "output" => "Output",
        "problems" => "Problems",
        other => other,
    }
    .to_owned()
}

fn content(panel: &str) -> Element<Msg> {
    let text = match panel {
        "files" => "src/\n  main.rs\n  lib.rs\nCargo.toml",
        "main" => "fn main() {\n    println!(\"zelazo\");\n}",
        "notes" => "Drag a tab onto another group's tabs to join it, or onto its edge to split it.",
        "output" => "Compiling zelazo v0.1.0\nFinished in 0.7 s",
        "problems" => "No problems",
        other => other,
    };
    if panel == "notes" {
        return muted(&format!("{panel}-text"), text);
    }
    // A dock group can be dragged narrower than a line; ellipsis keeps the line from overflowing its box (W-LAYOUT-003).
    let mut lines = Element::container(format!("{panel}-text")).layout(LayoutStyle {
        direction: FlexDirection::Column,
        ..LayoutStyle::default()
    });
    for (index, line) in text.lines().enumerate() {
        lines = lines.child(muted(&format!("{panel}-text-{index}"), line.to_owned()).ellipsis());
    }
    lines
}

impl Gallery {
    pub(crate) fn dock_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        vec![
            menu_bar(cx, "menu", &menus(self.dock != first_dock()), self.menu, Msg::Menu),
            muted(
                "dock-hint",
                "Drag tabs between groups or out of the dock into a window, close them with x, drag the dividers; View, \
                 Reset the layout brings them back",
            ),
            dock(cx, "dock", &self.dock, (780.0, 400.0), title, content, Msg::Dock),
        ]
    }
}

/// The window of an undocked panel: the panel's content, filling it.
pub(crate) fn window_view(state: &DockState, id: WindowId, cx: &ViewCx) -> Element<Msg> {
    let panel = state.floating_panel(id).unwrap_or_default();
    Element::container(format!("window-{panel}"))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            padding: zelazo_ir::Edges::all(cx.space(Space::Md)),
            ..LayoutStyle::default()
        })
        .child(content(panel))
}

pub(crate) fn first_dock() -> DockState {
    DockState::new(DockNode::split(
        Split::Horizontal,
        0.3,
        DockNode::tabs(["files"]),
        DockNode::split(
            Split::Vertical,
            0.62,
            DockNode::tabs(["main", "notes"]),
            DockNode::tabs(["output", "problems"]),
        ),
    ))
}

/// The menus of the Dock page; resetting the layout is offered once the dock was changed.
pub(crate) fn menus(dock_changed: bool) -> [Menu; 2] {
    [
        Menu::new(
            "File",
            [
                MenuItem::new("New").shortcut("Ctrl+N"),
                MenuItem::new("Open").shortcut("Ctrl+O"),
                MenuItem::new("Save").shortcut("Ctrl+S").divided(),
            ],
        ),
        Menu::new(
            "View",
            [MenuItem::new("Reset the layout").disabled(!dock_changed).destructive()],
        ),
    ]
}
