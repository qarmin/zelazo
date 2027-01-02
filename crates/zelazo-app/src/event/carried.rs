//! What is dragged over nodes: files from another application, and nodes of the window itself.

use zelazo_ir::NodeKey;

use super::Modifiers;

/// How long something carried stays over a node before the node hears of it (`Element::on_drag_rest`).
pub const DRAG_REST_MS: u64 = 500;

/// Files dragged from another application (a file manager) onto a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileDrop {
    /// Dragged over the node, not let go yet: every file so far.
    Hovered(Vec<std::path::PathBuf>),
    /// Let go over the node.
    Dropped(Vec<std::path::PathBuf>),
    /// Taken away again, or over another node now.
    Left,
}

/// What is dragged from a node that [`crate::Element::carries`], where it is over a node that listens for it. What it stands
/// for the application knows by the key: a node names its content already.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    /// The node it is dragged from, by its key in the window.
    pub from: NodeKey,
    /// Where the pointer is on this node.
    pub x: f32,
    pub y: f32,
    /// The size of this node.
    pub width: f32,
    pub height: f32,
    /// The modifiers held now (Ctrl to copy instead of moving).
    pub held: Modifiers,
}

/// Another node of the window dragged over this one.
#[derive(Clone, Debug, PartialEq)]
pub enum DragOver {
    /// Over the node, not let go yet: told at every step.
    Over(Offered),
    /// Let go over the node.
    Dropped(Offered),
    /// Taken away again, over another node now, or given up.
    Left,
}

/// What is dragged now, for a view that draws it beside the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    /// The node it is dragged from, by its key in the window.
    pub from: NodeKey,
    /// Where the pointer is in the window, below the title bar a `window_frame` draws.
    pub x: f32,
    pub y: f32,
    /// The node under the pointer that would take it.
    pub over: Option<CarriedOver>,
}

/// The node that had a message for the last [`DragOver::Over`].
#[derive(Clone, Debug, PartialEq)]
pub struct CarriedOver {
    pub key: NodeKey,
    /// Where the pointer is on that node.
    pub x: f32,
    pub y: f32,
}
