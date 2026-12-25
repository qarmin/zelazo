//! A node graph: cards you drag by the pointer or move by the arrows, edges drawn as curves (polylines) between ports,
//! connected by pressing a node's output port and then the node it should feed, also with Enter. Everything is ordinary nodes, so the tree an agent reads
//! has every card where it is and every edge's points.

mod cli;
pub mod graph;

pub use cli::{USAGE, run};
use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_behavior::History;
use zelazo_ir::{
    Align, Cursor, Dimension, Edges, Effects, FlexDirection, LayoutStyle, Overflow, Position, RevealFocus, Role, Size,
    Style,
    tokens::{color, elevation, motion, radius},
};
pub use zelazo_shell::cli::CliError;
use zelazo_widgets::{ButtonKind, MenuItem, button, context_menu, heading, muted, row_wrap};

use crate::graph::{Graph, NODE_HEIGHT, NODE_WIDTH};

pub const CANVAS: (f32, f32) = (720.0, 420.0);
const PORT: f32 = 12.0;
/// How far an arrow key moves a card; with Shift, five times as far.
const KEY_STEP: f32 = 10.0;

/// Serializable, so `record` and `replay` (and with them hot reload) carry the graph across a restart.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Msg {
    Select(u32),
    Move(u32, f32, f32),
    /// The output port of a node was pressed: the next node pressed gets an edge from it.
    StartLink(u32),
    ClearSelection,
    Add,
    DeleteSelected,
    Delete(u32),
    /// A right click: on a card (with its id) or on the empty canvas, at this point of the canvas.
    Menu(Option<u32>, f32, f32),
    MenuPick(usize),
    CloseMenu,
    Undo,
    Redo,
}

/// An open context menu: where on the canvas, and for which card (`None`: the canvas itself).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Menu {
    pub at: (f32, f32),
    pub node: Option<u32>,
}

const NODE_MENU: [&str; 2] = ["Connect from here", "Delete"];
const CANVAS_MENU: [&str; 1] = ["Add node here"];

pub struct Editor {
    pub graph: Graph,
    pub selected: Option<u32>,
    pub linking: Option<u32>,
    pub menu: Option<Menu>,
    /// The graphs before each change; the steps of one card's drag are one.
    pub history: History<Graph, u32>,
}

impl Editor {
    pub fn new(graph: Graph) -> Self {
        Self {
            graph,
            selected: None,
            linking: None,
            menu: None,
            history: History::default(),
        }
    }

    fn go_in_history(&mut self, step: fn(&mut History<Graph, u32>, &mut Graph) -> bool) {
        step(&mut self.history, &mut self.graph);
        let is_there = |id: &u32| self.graph.node(*id).is_some();
        self.selected = self.selected.filter(is_there);
        self.linking = self.linking.filter(is_there);
    }

    fn delete(&mut self, id: u32) {
        self.graph.remove(id);
        self.selected = None;
        self.linking = None;
    }

    fn edit(&mut self, msg: &Msg) {
        match *msg {
            Msg::Select(id) => {
                if let Some(from) = self.linking.take() {
                    self.graph.connect(from, id);
                }
                self.selected = Some(id);
            }
            Msg::Move(id, dx, dy) => self.graph.move_by(id, dx, dy, CANVAS),
            Msg::StartLink(id) => {
                self.linking = Some(id);
                self.selected = Some(id);
            }
            Msg::ClearSelection => {
                self.linking = None;
                self.selected = None;
            }
            Msg::Add => {
                let count = self.graph.nodes.len() as f32;
                let id = self.graph.add(
                    format!("Step {}", self.graph.nodes.len() + 1),
                    20.0 + count * 12.0,
                    300.0,
                );
                self.selected = Some(id);
            }
            Msg::Menu(node, x, y) => {
                self.menu = Some(Menu { at: (x, y), node });
                if node.is_some() {
                    self.selected = node;
                }
            }
            Msg::CloseMenu => self.menu = None,
            Msg::MenuPick(index) => match self.menu.take() {
                Some(Menu { node: Some(id), .. }) if index == 0 => {
                    self.linking = Some(id);
                    self.selected = Some(id);
                }
                Some(Menu { node: Some(id), .. }) => self.delete(id),
                Some(Menu { node: None, at }) => {
                    let title = format!("Step {}", self.graph.nodes.len() + 1);
                    let id = self.graph.add(title, at.0, at.1);
                    self.graph.move_by(id, 0.0, 0.0, CANVAS);
                    self.selected = Some(id);
                }
                None => {}
            },
            Msg::DeleteSelected => {
                if let Some(id) = self.selected {
                    self.delete(id);
                }
            }
            Msg::Delete(id) => self.delete(id),
            Msg::Undo | Msg::Redo => {}
        }
    }

    pub fn status(&self) -> String {
        let name = |id: u32| self.graph.node(id).map_or_else(String::new, |node| node.title.clone());
        match (self.linking, self.selected) {
            (Some(from), _) => format!("Press the node {} should feed (Escape cancels)", name(from)),
            (None, Some(id)) => format!("{} selected: drag it, Delete removes it", name(id)),
            (None, None) => format!("{} nodes, {} edges", self.graph.nodes.len(), self.graph.edges.len()),
        }
    }
}

/// A filled triangle at the end of a curve, pointing the way it runs: which node feeds which.
fn arrow_head(points: &[[f32; 2]]) -> Option<Vec<[f32; 2]>> {
    const LENGTH: f32 = 11.0;
    const HALF_WIDTH: f32 = 5.0;
    let tip = *points.last()?;
    let back = points
        .iter()
        .rev()
        .find(|p| (p[0] - tip[0]).hypot(p[1] - tip[1]) > 1.0)?;
    let (dx, dy) = (tip[0] - back[0], tip[1] - back[1]);
    let length = dx.hypot(dy);
    let (ux, uy) = (dx / length, dy / length);
    let base = [tip[0] - ux * LENGTH, tip[1] - uy * LENGTH];
    Some(vec![
        tip,
        [base[0] - uy * HALF_WIDTH, base[1] + ux * HALF_WIDTH],
        [base[0] + uy * HALF_WIDTH, base[1] - ux * HALF_WIDTH],
    ])
}

/// Ctrl+Z takes a step back, Ctrl+Shift+Z or Ctrl+Y does it again.
fn history_key(key: Key, modifiers: Modifiers) -> Option<Msg> {
    match key {
        _ if !modifiers.ctrl || modifiers.alt || modifiers.meta => None,
        Key::Char('z') if modifiers.shift => Some(Msg::Redo),
        Key::Char('z') => Some(Msg::Undo),
        Key::Char('y') => Some(Msg::Redo),
        _ => None,
    }
}

fn is_press(key: Key) -> bool {
    matches!(key, Key::Enter | Key::Space)
}

/// The keys on a focused card.
fn card_key(id: u32, key: Key, modifiers: Modifiers) -> Option<Msg> {
    let step = if modifiers.shift { KEY_STEP * 5.0 } else { KEY_STEP };
    match key {
        key if is_press(key) => Some(Msg::Select(id)),
        Key::Left => Some(Msg::Move(id, -step, 0.0)),
        Key::Right => Some(Msg::Move(id, step, 0.0)),
        Key::Up => Some(Msg::Move(id, 0.0, -step)),
        Key::Down => Some(Msg::Move(id, 0.0, step)),
        Key::Delete | Key::Backspace => Some(Msg::Delete(id)),
        Key::Escape => Some(Msg::ClearSelection),
        _ => None,
    }
}

fn absolute(left: f32, top: f32, width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(top),
            left: Some(left),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    }
}

impl App for Editor {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let moved = match msg {
            Msg::Undo | Msg::Redo => {
                self.go_in_history(if msg == Msg::Undo { History::undo } else { History::redo });
                return Task::none();
            }
            Msg::Move(id, ..) => Some(id),
            _ => {
                self.history.end_step();
                None
            }
        };
        let before = self.graph.clone();
        self.edit(&msg);
        self.history.changed(before, &self.graph, moved);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let toolbar = row_wrap(
            cx,
            "toolbar",
            Space::Sm,
            [
                button(cx, "add", "Add node").on_press(Msg::Add),
                button(cx, "delete", "Delete")
                    .kind(ButtonKind::Secondary)
                    .on_press(Msg::DeleteSelected)
                    .destructive(),
                button(cx, "undo", "Undo")
                    .kind(ButtonKind::Secondary)
                    .disabled(!self.history.can_undo())
                    .on_press(Msg::Undo),
                button(cx, "redo", "Redo")
                    .kind(ButtonKind::Secondary)
                    .disabled(!self.history.can_redo())
                    .on_press(Msg::Redo),
            ],
        );
        let mut items = Vec::new();
        for (index, &(from, to)) in self.graph.edges.iter().enumerate() {
            let touches = self.selected.is_some_and(|id| id == from || id == to);
            if let Some(points) = self.graph.curve(from, to) {
                let color = if touches { color::WARNING } else { color::ACCENT };
                if let Some(head) = arrow_head(&points) {
                    items.push(
                        Element::polyline(format!("arrow-{from}-{to}"), head, 0.0)
                            .layout(absolute(0.0, 0.0, CANVAS.0, CANVAS.1))
                            .style(Style {
                                fill: Some(color.into()),
                                effects: Effects {
                                    motion: Some(motion::QUICK.into()),
                                    ..Effects::default()
                                }
                                .into(),
                                ..Style::default()
                            }),
                    );
                }
                items.push(
                    Element::polyline(format!("edge-{from}-{to}"), points, if touches { 3.0 } else { 2.0 })
                        .named(format!("edge {index}"))
                        .layout(absolute(0.0, 0.0, CANVAS.0, CANVAS.1))
                        .style(Style {
                            foreground: Some(if touches { color::WARNING } else { color::ACCENT }.into()),
                            effects: Effects {
                                motion: Some(motion::QUICK.into()),
                                ..Effects::default()
                            }
                            .into(),
                            ..Style::default()
                        }),
                );
            }
        }
        for node in &self.graph.nodes {
            let id = node.id;
            let chosen = self.selected == Some(id);
            let port = Element::container(format!("node-{id}-out"))
                .named(format!("{} output", node.title))
                .layout(absolute(
                    node.x + NODE_WIDTH - PORT / 2.0,
                    node.y + NODE_HEIGHT / 2.0 - PORT / 2.0,
                    PORT,
                    PORT,
                ))
                .style(Style {
                    fill: Some(
                        if self.linking == Some(id) {
                            color::WARNING
                        } else {
                            color::ACCENT
                        }
                        .into(),
                    ),
                    radius: Some(radius::FULL.into()),
                    ..Style::default()
                })
                .cursor(Cursor::Crosshair)
                .on_pointer_down(move |_| Msg::StartLink(id))
                .on_key(move |key, _| match key {
                    Key::Escape => Some(Msg::ClearSelection),
                    key => is_press(key).then_some(Msg::StartLink(id)),
                });
            items.push(
                Element::new(format!("node-{id}"), Role::Group)
                    .named(node.title.clone())
                    .layout(LayoutStyle {
                        padding: Edges::all(cx.space(Space::Md)),
                        align_items: Align::Start,
                        ..absolute(node.x, node.y, NODE_WIDTH, NODE_HEIGHT)
                    })
                    .style(Style {
                        fill: Some(color::SURFACE_VARIANT.into()),
                        border: Some(if chosen { color::FOCUS_RING } else { color::BORDER }.into()),
                        radius: Some(radius::MD.into()),
                        // Selection, a new card and a deleted one fade rather than flip.
                        effects: Effects {
                            elevation: Some(elevation::LOW.into()),
                            motion: Some(motion::QUICK.into()),
                            ..Effects::default()
                        }
                        .into(),
                        ..Style::default()
                    })
                    .cursor(Cursor::Move)
                    .on_pointer_down(move |_| Msg::Select(id))
                    .on_context_menu({
                        let (left, top) = (node.x, node.y);
                        move |press| Msg::Menu(Some(id), left + press.x, top + press.y)
                    })
                    .on_drag(move |drag| Msg::Move(id, drag.dx, drag.dy))
                    .on_key(move |key, modifiers| card_key(id, key, modifiers))
                    .child(Element::text(format!("node-{id}-title"), node.title.clone()).ellipsis()),
            );
            // A sibling on the canvas, not a child: it sits half outside the card on purpose.
            items.push(port);
        }
        let canvas = Element::new("canvas", Role::Canvas)
            .named("Graph")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(CANVAS.0),
                    height: Dimension::Px(CANVAS.1),
                },
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(color::SURFACE.into()),
                border: Some(color::BORDER.into()),
                radius: Some(radius::MD.into()),
                ..Style::default()
            })
            .on_pointer_down(|_| Msg::ClearSelection)
            .on_context_menu(|press| Msg::Menu(None, press.x, press.y))
            .with_children(items);
        let canvas = match self.menu {
            Some(menu) => {
                let labels: Vec<MenuItem> = match menu.node {
                    Some(_) => vec![MenuItem::new(NODE_MENU[0]), MenuItem::new(NODE_MENU[1]).destructive()],
                    None => CANVAS_MENU.map(MenuItem::new).to_vec(),
                };
                canvas.child(context_menu(cx, "menu", menu.at, labels, Msg::MenuPick, Msg::CloseMenu))
            }
            None => canvas,
        };
        let board = Element::container("board")
            .layout(LayoutStyle {
                overflow_x: Overflow::Scroll,
                overflow_y: Overflow::Scroll,
                min_size: Size {
                    width: Dimension::Px(0.0),
                    height: Dimension::Px(0.0),
                },
                ..LayoutStyle::default()
            })
            .reveals_focus(RevealFocus::Nearest)
            .child(canvas);
        Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Md),
                padding: Edges::all(cx.space(Space::Lg)),
                ..LayoutStyle::default()
            })
            .with_children([
                heading("title", "Graph"),
                toolbar,
                board,
                muted("status", self.status()),
            ])
            .on_shortcut(history_key)
    }
}
