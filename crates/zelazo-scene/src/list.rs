use std::sync::Arc;

use serde::{Deserialize, Serialize};
use zelazo_layout::Rect;

use crate::op::{Command, Op};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneStats {
    pub commands: usize,
    pub shadows: usize,
    pub fills: usize,
    pub strokes: usize,
    pub texts: usize,
    pub images: usize,
    pub videos: usize,
    pub canvases: usize,
    #[serde(default)]
    pub polylines: usize,
    #[serde(default)]
    pub polygons: usize,
    #[serde(default)]
    pub gradients: usize,
    #[serde(default)]
    pub backdrops: usize,
    #[serde(default)]
    pub turned: usize,
}

/// Everything a window shows, in paint order, ready for any renderer; carries no references into the UI tree.
/// A command is shared with the list of the frame before when nothing about it changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DisplayList {
    pub commands: Vec<Arc<Command>>,
}

impl FromIterator<Command> for DisplayList {
    fn from_iter<I: IntoIterator<Item = Command>>(commands: I) -> Self {
        Self {
            commands: commands.into_iter().map(Arc::new).collect(),
        }
    }
}

impl DisplayList {
    pub fn stats(&self) -> SceneStats {
        let mut stats = SceneStats {
            commands: self.commands.len(),
            ..SceneStats::default()
        };
        for command in &self.commands {
            let counter = match command.op {
                Op::Shadow { .. } => &mut stats.shadows,
                Op::Fill { .. } => &mut stats.fills,
                Op::Stroke { .. } => &mut stats.strokes,
                Op::Text { .. } => &mut stats.texts,
                Op::Image { .. } => &mut stats.images,
                Op::Video { .. } => &mut stats.videos,
                Op::Canvas { .. } => &mut stats.canvases,
                Op::Polyline { .. } => &mut stats.polylines,
                Op::Polygon { .. } => &mut stats.polygons,
                Op::Gradient { .. } => &mut stats.gradients,
                Op::Backdrop { .. } => &mut stats.backdrops,
                Op::Turned { .. } => &mut stats.turned,
            };
            *counter += 1;
        }
        stats
    }

    /// The commands that can change `region`, in paint order: what a partial repaint has to draw.
    pub fn intersecting(&self, region: Rect) -> impl Iterator<Item = &Command> {
        self.commands
            .iter()
            .map(|command| &**command)
            .filter(move |command| command.bounds().and_then(|bounds| bounds.intersect(region)).is_some())
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}
