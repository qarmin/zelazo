use std::path::Path;

use serde::Serialize;
use zelazo_ir::NodeKey;
use zelazo_raster_cpu::Frame;

use crate::{
    HarnessError, Selector,
    harness::{HarnessCore, Raster},
    pose::{Pose, PoseLook},
};

/// Room around a node in its picture, so a ring or a border at its edge shows.
const MARGIN: f32 = 4.0;
/// The largest cell of a sheet; a larger node is cut at its right and bottom.
const CELL: (u32, u32) = (360, 200);
const GAP: u32 = 4;
const SHEET_BACKGROUND: [u8; 4] = [128, 128, 128, 255];

/// Which nodes a pose sweep visits, in which poses, and whether it keeps their pictures.
#[derive(Clone, Debug, Default)]
pub struct PoseSweep {
    /// Only this node and the nodes inside it.
    pub within: Option<Selector>,
    /// The poses to try, of those each node takes; every pose when empty.
    pub poses: Vec<Pose>,
    /// Keep a picture of every node at rest and in every pose, for [`PoseReport::sheet`].
    pub pictures: bool,
}

/// A node's picture at rest and in each pose it was put in.
#[derive(Clone, Debug)]
pub struct PoseRow {
    pub key: NodeKey,
    pub idle: Frame,
    pub posed: Vec<(Pose, Frame)>,
}

/// Every node a sweep visited in every pose: what changed, what is wrong, and the pictures when asked for.
#[derive(Clone, Debug, Default)]
pub struct PoseReport {
    pub poses: Vec<Pose>,
    pub looks: Vec<PoseLook>,
    pub rows: Vec<PoseRow>,
}

#[derive(Serialize)]
struct ReportFile<'a> {
    poses: &'a [Pose],
    rows: Vec<&'a NodeKey>,
    looks: &'a [PoseLook],
}

impl PoseReport {
    /// One line per fault: `<key> <pose>: <fault>`.
    pub fn problems(&self) -> Vec<String> {
        self.looks
            .iter()
            .flat_map(|look| {
                (look.faults.iter()).map(move |fault| format!("{} {}: {fault}", look.key, look.pose.as_str()))
            })
            .collect()
    }

    /// The pictures side by side: a row per node, the node at rest in the first column and then a column per pose,
    /// empty where the node does not take that pose. `None` without pictures.
    pub fn sheet(&self) -> Result<Option<Frame>, HarnessError> {
        if self.rows.is_empty() {
            return Ok(None);
        }
        let columns = 1 + self.poses.len() as u32;
        let width = GAP + columns * (CELL.0 + GAP);
        let heights: Vec<u32> = self
            .rows
            .iter()
            .map(|row| {
                std::iter::once(&row.idle)
                    .chain(row.posed.iter().map(|(_, frame)| frame))
                    .map(Frame::height)
                    .max()
                    .unwrap_or(0)
                    .min(CELL.1)
            })
            .collect();
        let height = GAP + heights.iter().map(|h| h + GAP).sum::<u32>();
        let mut pixels = SHEET_BACKGROUND.repeat((width * height) as usize);
        let mut top = GAP;
        for (row, row_height) in self.rows.iter().zip(&heights) {
            paste(&mut pixels, width, &row.idle, (GAP, top));
            for (pose, frame) in &row.posed {
                let column = 1 + self.poses.iter().position(|p| p == pose).unwrap_or(0) as u32;
                paste(&mut pixels, width, frame, (GAP + column * (CELL.0 + GAP), top));
            }
            top += row_height + GAP;
        }
        Ok(Some(Frame::from_rgba(width, height, pixels)?))
    }

    /// Writes `<stem>.json` (the poses, the rows of the sheet in order and every look) and, with pictures,
    /// `<stem>.png` (the sheet) into `dir`.
    pub fn write(&self, dir: &Path, stem: &str) -> Result<(), HarnessError> {
        let fail = |path: &Path, reason: String| HarnessError::Write {
            path: path.to_path_buf(),
            reason,
        };
        std::fs::create_dir_all(dir).map_err(|error| fail(dir, error.to_string()))?;
        let file = ReportFile {
            poses: &self.poses,
            rows: self.rows.iter().map(|row| &row.key).collect(),
            looks: &self.looks,
        };
        let json_path = dir.join(format!("{stem}.json"));
        std::fs::write(&json_path, serde_json::to_string_pretty(&file)?)
            .map_err(|error| fail(&json_path, error.to_string()))?;
        if let Some(sheet) = self.sheet()? {
            sheet.save_png(&dir.join(format!("{stem}.png")))?;
        }
        Ok(())
    }
}

/// Copies `frame` into the sheet at `at`, cut to a cell.
fn paste(pixels: &mut [u8], width: u32, frame: &Frame, (left, top): (u32, u32)) {
    let (w, h) = (frame.width().min(CELL.0), frame.height().min(CELL.1));
    let source = frame.data();
    for y in 0..h {
        let from = (y * frame.width() * 4) as usize;
        let to = (((top + y) * width + left) * 4) as usize;
        let length = (w * 4) as usize;
        if let (Some(target), Some(row)) = (pixels.get_mut(to..to + length), source.get(from..from + length)) {
            target.copy_from_slice(row);
        }
    }
}

impl HarnessCore {
    /// Puts every node of the screen that can be reached (visible, not covered) through every pose it takes, one at
    /// a time on this screen, taking each pose back before the next, and reports what each pose changed and what is
    /// wrong with it (`PoseFault`).
    pub fn sweep_poses(&mut self, options: &PoseSweep) -> Result<PoseReport, HarnessError> {
        let wanted: Vec<Pose> = if options.poses.is_empty() {
            Pose::ALL.to_vec()
        } else {
            Pose::ALL
                .into_iter()
                .filter(|pose| options.poses.contains(pose))
                .collect()
        };
        let scope = match &options.within {
            Some(selector) => Some(self.resolve(selector.clone())?),
            None => None,
        };
        let inside = scope.as_ref().map(|key| self.subtree_keys(key));
        let (width, height) = self.window();
        let on_screen = |rect: &zelazo_layout::Rect| {
            rect.x < width as f32 && rect.y < height as f32 && rect.right() > 0.0 && rect.bottom() > 0.0
        };
        let candidates: Vec<NodeKey> = self
            .tree()?
            .nodes
            .into_iter()
            .filter(|node| node.visible && on_screen(&node.rect))
            .filter(|node| inside.as_ref().is_none_or(|keys| keys.contains(&node.key)))
            .map(|node| node.key)
            .collect();
        // Reachable as a user's press is: nothing of a higher layer over its middle (a dialog, the keyboard).
        let mut targets = Vec::with_capacity(candidates.len());
        for key in candidates {
            if self.covering(&key, &key)?.is_none() {
                targets.push(key);
            }
        }
        let raster = self.raster;
        if !options.pictures {
            self.set_raster(Raster::OnDemand);
        }
        let swept = self.sweep_targets(&targets, &wanted, options.pictures);
        self.set_raster(raster);
        let (looks, rows) = swept?;
        Ok(PoseReport {
            poses: wanted,
            looks,
            rows,
        })
    }

    fn sweep_targets(
        &mut self,
        targets: &[NodeKey],
        wanted: &[Pose],
        pictures: bool,
    ) -> Result<(Vec<PoseLook>, Vec<PoseRow>), HarnessError> {
        let mut looks = Vec::new();
        let mut rows = Vec::new();
        for key in targets {
            let poses: Vec<Pose> = self
                .poses_of(key)
                .into_iter()
                .filter(|pose| wanted.contains(pose))
                .collect();
            if poses.is_empty() || self.runtime.node().find(key).is_none() {
                continue;
            }
            let idle = if pictures { Some(self.picture_of(key)?) } else { None };
            let mut posed = Vec::new();
            for pose in poses {
                let (look, picture) = match self.look_with_picture(key, pose, pictures) {
                    // A pose may leave the node under another one or take it out of the view: a page, or a list of only
                    // the rows in sight, scrolls to the focus.
                    Err(HarnessError::Covered { .. } | HarnessError::NoSuchNode(_)) => continue,
                    looked => looked?,
                };
                looks.push(look);
                posed.extend(picture.map(|frame| (pose, frame)));
            }
            if let Some(idle) = idle {
                rows.push(PoseRow {
                    key: key.clone(),
                    idle,
                    posed,
                });
            }
        }
        Ok((looks, rows))
    }

    /// The node and a little room around it, in the current frame.
    pub fn picture_of(&mut self, key: &NodeKey) -> Result<Frame, HarnessError> {
        let rect = self.rect(key)?;
        let scale = self.scale;
        let frame = self.frame()?;
        let left = ((rect.x - MARGIN) * scale).floor().max(0.0);
        let top = ((rect.y - MARGIN) * scale).floor().max(0.0);
        let right = ((rect.x + rect.width + MARGIN) * scale)
            .ceil()
            .min(frame.width() as f32);
        let bottom = ((rect.y + rect.height + MARGIN) * scale)
            .ceil()
            .min(frame.height() as f32);
        Ok(frame.crop(
            left as u32,
            top as u32,
            (right - left).max(1.0) as u32,
            (bottom - top).max(1.0) as u32,
        )?)
    }
}
