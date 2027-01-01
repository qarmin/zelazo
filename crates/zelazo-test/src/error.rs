use std::path::PathBuf;

use zelazo_app::{DispatchError, OverrideError};
use zelazo_ir::NodeKey;
use zelazo_raster_cpu::{RenderError, SavedSceneError};

#[derive(Debug, thiserror::Error)]
pub enum HarnessError {
    #[error("no node matches {0}")]
    NoSuchNode(String),
    #[error("{} nodes match {selector}: {}; add `nth`, `role` or `within`", keys.len(), keys.iter().map(NodeKey::as_str).collect::<Vec<_>>().join(", "))]
    Ambiguous { selector: String, keys: Vec<NodeKey> },
    #[error("node {node} cannot be pressed: {by} lies over it")]
    Covered { node: NodeKey, by: NodeKey },
    #[error("node {0} has no text value, it is not a text field")]
    NotATextField(NodeKey),
    #[error("node {0} does not say whether it is open, so it cannot be opened or closed")]
    NotExpandable(NodeKey),
    #[error("the screen name part {0:?} may only use letters, digits, `_`, `-` and `.`")]
    InvalidName(String),
    #[error("screen {screen:?} state {state:?} is registered twice")]
    DuplicateScreen { screen: String, state: String },
    #[error(transparent)]
    Dispatch(#[from] DispatchError),
    #[error(transparent)]
    Tray(#[from] zelazo_app::TrayError),
    #[error(transparent)]
    Override(#[from] OverrideError),
    #[error(transparent)]
    Render(#[from] RenderError),
    #[error(transparent)]
    Scene(#[from] SavedSceneError),
    #[error("cannot write {path}: {reason}")]
    Write { path: PathBuf, reason: String },
    #[error("cannot encode JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("no kept frame {number}; kept: {}", if kept.is_empty() { "none".to_owned() } else { kept.iter().map(usize::to_string).collect::<Vec<_>>().join(", ") })]
    NoKeptFrame { number: usize, kept: Vec<usize> },
    #[error("the application sent a message that is not its {0}")]
    ForeignMessage(&'static str),
}
