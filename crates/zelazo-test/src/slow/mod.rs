//! Frames that took long, each with the stage to blame, what it did and what mends it most often: the numbers of a
//! frame put into one sentence for whoever sees the window stutter. It depends on the machine, so it is a report to ask
//! for or to log and never a diagnostic.

pub(crate) mod log;
pub(crate) mod session;
mod tell;

pub use log::{FRAME_BUDGET_US, SlowFrames};
use serde::{Deserialize, Serialize};
use zelazo_app::{UpdateCost, ViewBuild};
use zelazo_ir::{Node, NodeKey};

use crate::{FrameCauses, HarnessCore, Kept, Stages};

/// A subtree is named when it has at least this share of the window's nodes.
const HEAVY_PERCENT: usize = 60;

zelazo_ir::named_enum! {
    /// Where the time of a frame can go, in the order it is spent.
    #[derive(PartialOrd, Ord, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Stage: "stage" {
        Update => "update",
        View => "view",
        Layout => "layout",
        Scene => "scene",
        /// The system's fonts were read for a character the application's own lack.
        Fonts => "fonts",
        Raster => "raster",
        /// The window's renderer: what it sends to the graphics card and asks it to draw.
        Paint => "paint",
        /// Handing the frame to the display, which waits for it.
        Present => "present",
    }
}

zelazo_ir::named_enum! {
    /// What the user got for the time.
    #[derive(PartialOrd, Ord, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum FrameEnd: "end of a frame" {
        Shown => "shown",
        /// The frame came out as the one before it and was not shown.
        Unchanged => "unchanged",
        /// Messages were taken and no frame was asked for (`Task::keep_view`).
        NoFrame => "no_frame",
    }
}

/// What the window's renderer did with a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Painted {
    pub paint_us: u64,
    pub present_us: u64,
    pub uploaded_bytes: u64,
}

/// The deepest node that has most of the window's nodes in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heaviest {
    pub key: NodeKey,
    pub nodes: usize,
}

/// A frame with everything that tells where its time went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlowFrame {
    /// The application's clock.
    pub at_ms: u64,
    pub end: FrameEnd,
    /// Everything but the wait for the display, which a frame in time has too.
    pub work_us: u64,
    /// The stage that took longest.
    pub blame: Stage,
    pub message: String,
    /// What mends it most often.
    pub hint: String,
    pub stages: Stages,
    /// `None` without a window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub painted: Option<Painted>,
    /// How many messages `update` took for it, and the one that took longest.
    pub updates: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slowest_update: Option<UpdateCost>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<ViewBuild>,
    pub nodes: usize,
    pub commands: usize,
    pub kept: Kept,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heaviest: Option<Heaviest>,
    pub causes: FrameCauses,
}

impl SlowFrame {
    /// How long the window stood still: the work, or the wait for the display where that took longer.
    pub fn held_us(&self) -> u64 {
        held_us(self.stages, self.painted)
    }
}

impl std::fmt::Display for SlowFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}; {}", self.message, self.hint)
    }
}

fn held_us(stages: Stages, painted: Option<Painted>) -> u64 {
    let painted = painted.unwrap_or_default();
    (stages.total_us() + painted.paint_us).max(painted.present_us)
}

impl HarnessCore {
    /// The frame counted last (`count_frame`) with the reason for its time, whether that was long or not; `None` before the first frame.
    /// `painted` is what the window's renderer did with it.
    pub fn explain_frame(&self, painted: Option<Painted>, end: FrameEnd) -> Option<SlowFrame> {
        let rendered = self.rendered.as_ref()?;
        let told = SlowFrame {
            at_ms: self.runtime.clock().now_ms(),
            end,
            work_us: 0,
            blame: Stage::Update,
            message: String::new(),
            hint: String::new(),
            stages: self.slow.counted.stages,
            painted,
            updates: self.slow.counted.updates.count,
            slowest_update: self.slow.counted.updates.slowest.clone(),
            views: self.slow.counted.views.clone(),
            nodes: rendered.stats.nodes,
            commands: rendered.list.commands.len(),
            kept: rendered.stats.kept,
            heaviest: heaviest(self.runtime.node()),
            causes: self.slow.causes.clone(),
        };
        Some(told.told())
    }
}

fn heaviest(root: &Node) -> Option<Heaviest> {
    let mut nodes = Vec::new();
    // Children come after their parent, so counting from the end sums whole subtrees.
    let mut stack = vec![(root, None)];
    while let Some((node, parent)) = stack.pop() {
        let place = nodes.len();
        nodes.push((node, parent, 1_usize));
        stack.extend(node.children.iter().map(|child| (child, Some(place))));
    }
    for place in (1..nodes.len()).rev() {
        if let Some(&(_, Some(parent), below)) = nodes.get(place)
            && let Some(parent) = nodes.get_mut(parent)
        {
            parent.2 += below;
        }
    }
    let least = (nodes.len() * HEAVY_PERCENT).div_ceil(100);
    // Of the nodes with most of the tree in them each lies in the one before it.
    let mut heavy = nodes
        .iter()
        .skip(1)
        .filter(|(node, _, below)| *below >= least && !node.children.is_empty());
    heavy.next_back().map(|(node, _, below)| Heaviest {
        key: node.key.clone(),
        nodes: *below,
    })
}
