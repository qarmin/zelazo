//! An animation as numbers: what every node that moves is drawn like at chosen moments of the application clock, so
//! two runs of the same screen can be compared curve by curve (`Tape::compare`) instead of picture by picture.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use zelazo_ir::{NodeKey, Spin};
use zelazo_layout::Rect;
use zelazo_scene::{DisplayList, Op, Part};
use zelazo_theme::Color;

use crate::error::HarnessError;
use crate::harness::HarnessCore;
use crate::tree_diff::described;

/// 2 added `turn`.
pub const TAPE_FORMAT: u32 = 2;

/// How one node is drawn in one frame: where its commands land (its own transform, a slide or a scale included) and
/// its colors after a transition and every opacity above it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// `[x, y, width, height]` around everything the node draws, to a hundredth of a pixel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<Color>,
    /// The color of its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink: Option<Color>,
    /// Degrees its first spinning line is turned by (`Polyline::spinning`): a spinner whose box stays the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<f32>,
}

/// One node through the tape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    /// The key path that pairs it with the same node of another tape.
    pub path: String,
    /// What a person would call it: `button "Save" (save)`.
    pub node: String,
    /// Before whatever started the tape; `None` when it was not on screen.
    pub rest: Option<Look>,
    /// One per moment of [`Tape::at_ms`]; `None` when it was not on screen.
    pub looks: Vec<Option<Look>>,
}

/// The nodes whose look changed while a screen was watched, at rising moments of the application clock after an
/// input (or after the first frame, for what a screen does by itself). Nodes that stood still are left out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tape {
    pub format: u32,
    pub at_ms: Vec<u64>,
    /// Per moment: whether a transition or a glide still wanted frames after it.
    pub animating: Vec<bool>,
    pub tracks: Vec<Track>,
}

/// Every node of a frame with how it is drawn, by key path.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TapeFrame {
    nodes: BTreeMap<String, (String, Look)>,
}

/// Builds a [`Tape`] from frames taken one after another: the frame at rest first, then one per moment.
#[derive(Debug)]
pub struct TapeRecorder {
    rest: TapeFrame,
    at_ms: Vec<u64>,
    animating: Vec<bool>,
    frames: Vec<TapeFrame>,
}

impl TapeRecorder {
    pub fn new(rest: TapeFrame) -> Self {
        Self {
            rest,
            at_ms: Vec::new(),
            animating: Vec::new(),
            frames: Vec::new(),
        }
    }

    pub fn push(&mut self, at_ms: u64, frame: TapeFrame, animating: bool) {
        self.at_ms.push(at_ms);
        self.animating.push(animating);
        self.frames.push(frame);
    }

    pub fn finish(self) -> Tape {
        let mut names: BTreeMap<&str, &str> = BTreeMap::new();
        for frame in std::iter::once(&self.rest).chain(&self.frames) {
            for (path, (node, _)) in &frame.nodes {
                names.entry(path).or_insert(node);
            }
        }
        let tracks = names
            .into_iter()
            .filter_map(|(path, node)| {
                let look_in = |frame: &TapeFrame| frame.nodes.get(path).map(|(_, look)| *look);
                let rest = look_in(&self.rest);
                let looks: Vec<Option<Look>> = self.frames.iter().map(look_in).collect();
                let moves = looks.iter().any(|look| *look != rest);
                moves.then(|| Track {
                    path: path.to_owned(),
                    node: node.to_owned(),
                    rest,
                    looks,
                })
            })
            .collect();
        Tape {
            format: TAPE_FORMAT,
            at_ms: self.at_ms,
            animating: self.animating,
            tracks,
        }
    }
}

impl Tape {
    /// The last moment at which any node still changed; `None` when nothing moved at all.
    pub fn settled_ms(&self) -> Option<u64> {
        self.tracks
            .iter()
            .filter_map(Track::span)
            .filter_map(|(_, end)| self.at_ms.get(end).copied())
            .max()
    }

    /// Moments every `step_ms` from 0 to `until_ms`, both ends included: about a frame apart at 16.
    pub fn moments(step_ms: u64, until_ms: u64) -> Vec<u64> {
        (0..=until_ms)
            .step_by(usize::try_from(step_ms.max(1)).unwrap_or(usize::MAX))
            .collect()
    }
}

impl Track {
    /// The indices of the first moment the node looks different from its rest and of the last moment it changed;
    /// `None` when it never changes.
    pub fn span(&self) -> Option<(usize, usize)> {
        let start = self.looks.iter().position(|look| *look != self.rest)?;
        let end = self
            .looks
            .windows(2)
            .enumerate()
            .skip(start)
            .rfind(|(_, pair)| matches!(pair, [before, after] if before != after))
            .map_or(start, |(index, _)| index + 1);
        Some((start, end))
    }
}

fn hundredths(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

fn union(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
}

fn looks_of(list: &DisplayList, turn_of: impl Fn(Spin) -> f32) -> HashMap<&NodeKey, Look> {
    let mut found: HashMap<&NodeKey, (Option<Rect>, Look)> = HashMap::new();
    for command in &list.commands {
        let (drawn, look) = found.entry(&command.key).or_default();
        let extent = command.op.extent();
        if !extent.is_empty() {
            *drawn = Some(drawn.map_or(extent, |seen| union(seen, extent)));
        }
        if let Op::Polyline {
            turning: Some(turning), ..
        } = &command.op
        {
            look.turn.get_or_insert_with(|| hundredths(turn_of(turning.spin)));
        }
        let slot = match (&command.op, command.part) {
            (Op::Fill { color, .. }, Part::Fill) => Some((&mut look.fill, color)),
            (Op::Stroke { color, .. }, Part::Border) => Some((&mut look.border, color)),
            (Op::Text { color, .. }, Part::Content) => Some((&mut look.ink, color)),
            _ => None,
        };
        if let Some((slot, color)) = slot {
            slot.get_or_insert(*color);
        }
    }
    found
        .into_iter()
        .map(|(key, (drawn, look))| {
            let drawn = drawn.map(|rect| {
                [
                    hundredths(rect.x),
                    hundredths(rect.y),
                    hundredths(rect.width),
                    hundredths(rect.height),
                ]
            });
            (key, Look { drawn, ..look })
        })
        .collect()
}

impl HarnessCore {
    /// How every node that draws something is drawn in this frame: one frame of a [`Tape`].
    pub fn tape_frame(&mut self) -> Result<TapeFrame, HarnessError> {
        let tree = self.tree()?;
        let (still, now_ms) = (self.runtime.is_still(), self.clock().now_ms());
        let (list, _) = self.display_list()?;
        let looks = looks_of(list, |spin| if still { 0.0 } else { spin.at(now_ms).0 });
        let nodes = tree
            .nodes
            .iter()
            .filter_map(|node| {
                let look = looks.get(&node.key)?;
                Some((node.path.clone(), (described(node), *look)))
            })
            .collect();
        Ok(TapeFrame { nodes })
    }

    /// What `start` sets moving, frame by frame: the screen before it, then at each of `at_ms` (rising, `0` is the
    /// frame right after `start`) on the application clock. `start` doing nothing records what the screen does by
    /// itself (a spinner, an entrance).
    pub fn tape<T>(
        &mut self,
        at_ms: &[u64],
        start: impl FnOnce(&mut Self) -> Result<T, HarnessError>,
    ) -> Result<Tape, HarnessError> {
        let mut recorder = TapeRecorder::new(self.tape_frame()?);
        start(self)?;
        let mut now_ms = 0;
        for &moment in at_ms {
            self.advance(moment.saturating_sub(now_ms));
            now_ms = now_ms.max(moment);
            let frame = self.tape_frame()?;
            recorder.push(moment, frame, self.next_animation_ms().is_some());
        }
        Ok(recorder.finish())
    }
}
