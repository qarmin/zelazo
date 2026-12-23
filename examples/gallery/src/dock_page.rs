//! The Dock page: a dock of five panels under a menu bar; a tab let go outside the dock opens its panel in a window
//! of its own, and closing that window puts it back.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{FlexDirection, LayoutStyle, WindowId};
use zelazo_widgets::{DockInput, DockNode, DockState, Menu, MenuItem, Split, dock, menu_bar, muted};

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
        "notes" => "Drag a tab onto a place among the tabs\nof a group, or onto its edge to split it.",
        "output" => "Compiling zelazo v0.1.0\nFinished in 0.7 s",
        "problems" => "No problems",
        other => other,
    };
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
            menu_bar(cx, "menu", &menus(&self.dock), self.menu, Msg::Menu),
            muted(
                "dock-hint",
                "Drag tabs along their row, between groups or out of the dock into a window, close them with x, drag the \
                 dividers; View, Reset the layout brings them back",
            ),
            dock(cx, "dock", &self.dock, dock_size(cx), title, content, Msg::Dock),
        ]
    }
}

const DOCK_WIDTH: f32 = 780.0;
const DOCK_HEIGHT: f32 = 400.0;

fn dock_size(cx: &ViewCx) -> (f32, f32) {
    (crate::fit::width(cx, DOCK_WIDTH), DOCK_HEIGHT)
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

/// The panels of the View menu, in its order after the reset.
const PANELS: [&str; 5] = ["files", "main", "notes", "output", "problems"];

/// What the item at `index` of the View menu does: the first resets the layout, the others show and hide a panel.
pub(crate) fn pick_view(dock: &mut DockState, index: usize) {
    let Some(panel) = index.checked_sub(1).and_then(|panel| PANELS.get(panel)) else {
        *dock = first_dock();
        return;
    };
    if dock.contains(panel) {
        dock.apply(DockInput::Close((*panel).to_owned()));
    } else {
        dock.open(panel);
    }
}

/// The menus of the Dock page; resetting the layout is offered once the dock was changed.
pub(crate) fn menus(dock: &DockState) -> [Menu; 2] {
    let reset = MenuItem::new("Reset the layout")
        .access_key('r')
        .disabled(*dock == first_dock())
        .destructive();
    let panels = PANELS.iter().enumerate().map(|(index, panel)| {
        let item = MenuItem::new(title(panel)).checked(dock.contains(panel));
        if index == 0 { item.divided() } else { item }
    });
    [
        Menu::new(
            "File",
            [
                MenuItem::new("New").shortcut("Ctrl+N").access_key('n'),
                MenuItem::new("Open").shortcut("Ctrl+O").access_key('o'),
                MenuItem::new("Save").shortcut("Ctrl+S").access_key('s').divided(),
            ],
        )
        .access_key('f'),
        Menu::new("View", std::iter::once(reset).chain(panels)).access_key('v'),
    ]
}
