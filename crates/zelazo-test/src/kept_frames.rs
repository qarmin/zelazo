//! The last frames of an application, kept to be looked at after they are gone: a flicker lasts one frame, and by the
//! time anybody asks, the screen looks right again.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
    sync::Arc,
};

use serde::{Deserialize, Serialize};
use zelazo_ir::NodeKey;
use zelazo_layout::Rect;
use zelazo_raster_cpu::{Frame, SavedScene};
use zelazo_scene::DisplayList;
use zelazo_theme::Color;

use crate::{
    HarnessError,
    cause::{FrameCauses, Reason},
    harness::HarnessCore,
    tree::DamageKind,
};

/// Ten seconds at 60 frames a second.
pub const MOST_KEPT_FRAMES: usize = 600;
/// Nodes named for one frame at most; `KeptFrame::changed_nodes` counts them all.
const NAMED: usize = 8;
/// A look that is taken back later than this is a change a person was meant to see, a blinking caret among them.
const FLICKER_MS: u64 = 200;

struct Kept {
    number: usize,
    at_ms: u64,
    size: (u32, u32),
    background: Color,
    causes: FrameCauses,
    list: Arc<DisplayList>,
}

/// The frames of one window that changed its picture, oldest first.
pub(crate) struct KeptFrames {
    most: usize,
    frames: VecDeque<Kept>,
}

/// What is told of a kept frame (`Harness::kept_frames`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeptFrame {
    /// Which frame of the window it was; it names the frame in `kept_picture` and `kept_scene`.
    pub number: usize,
    /// The application's clock.
    pub at_ms: u64,
    pub causes: FrameCauses,
    /// The first nodes that look otherwise than in the kept frame before, and how many there are; none in the oldest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<NodeKey>,
    pub changed_nodes: usize,
    /// The first nodes that changed in this frame and within 200 ms looked again as before it, without the user
    /// having done anything: a flicker.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flickered: Vec<NodeKey>,
}

/// A kept frame with how each node is drawn in it: the hashes of its commands in order.
struct Seen<'a> {
    kept: &'a Kept,
    looks: HashMap<&'a NodeKey, Vec<u64>>,
}

impl<'a> Seen<'a> {
    fn new(kept: &'a Kept) -> Self {
        let mut looks = HashMap::<_, Vec<u64>>::with_capacity(kept.list.commands.len());
        for command in &kept.list.commands {
            looks.entry(&command.key).or_default().push(command.hash);
        }
        Self { kept, looks }
    }

    fn same(&self, other: &Self, key: &NodeKey) -> bool {
        self.looks.get(key) == other.looks.get(key)
    }

    /// The nodes drawn otherwise than in `before`, in the order they are drawn, those that are gone last.
    fn changed_since(&self, before: &Self) -> Vec<&'a NodeKey> {
        let mut told = HashSet::new();
        let drawn = self.kept.list.commands.iter().chain(&before.kept.list.commands);
        drawn
            .map(|command| &command.key)
            .filter(|key| !self.same(before, key) && told.insert(*key))
            .collect()
    }

    /// Whether the node changed after `before` only to look so again soon, and not by the user.
    fn flickers(&self, key: &NodeKey, before: &Self, later: &[Self]) -> bool {
        let soon = |next: &&Self| next.kept.at_ms.saturating_sub(self.kept.at_ms) <= FLICKER_MS;
        let Some(next) = later.iter().take_while(soon).find(|next| !next.same(self, key)) else {
            return false;
        };
        !next.kept.by_user()
            && next.same(before, key)
            && (before.looks.contains_key(key) || {
                // A row of a log that follows its end comes and goes as well, but leaves another picture behind.
                let places = self.kept.list.commands.iter().filter(|command| command.key == *key);
                places
                    .filter_map(|command| command.bounds())
                    .all(|place| before.shows_in(place).eq(next.shows_in(place)))
            })
    }

    fn shows_in(&self, place: Rect) -> impl Iterator<Item = (&NodeKey, u64)> {
        self.kept
            .list
            .intersecting(place)
            .map(|command| (&command.key, command.hash))
    }
}

fn named(keys: &[&NodeKey]) -> Vec<NodeKey> {
    keys.iter().take(NAMED).map(|key| (*key).clone()).collect()
}

impl Kept {
    fn by_user(&self) -> bool {
        let of_user = [Reason::Pointer, Reason::Keyboard, Reason::Scroll];
        self.causes.reasons.iter().any(|reason| of_user.contains(reason))
    }
}

impl KeptFrames {
    fn new(most: usize) -> Self {
        Self {
            most,
            frames: VecDeque::new(),
        }
    }

    /// For a window opened while the frames of another are kept.
    pub(crate) fn fresh(like: &Self) -> Self {
        Self::new(like.most)
    }

    fn push(&mut self, frame: Kept) {
        if self.frames.len() == self.most {
            self.frames.pop_front();
        }
        self.frames.push_back(frame);
    }

    fn told(&self) -> Vec<KeptFrame> {
        let seen: Vec<Seen<'_>> = self.frames.iter().map(Seen::new).collect();
        seen.iter()
            .enumerate()
            .map(|(index, now)| {
                let before = index.checked_sub(1).and_then(|before| seen.get(before));
                let later = seen.get(index + 1..).unwrap_or_default();
                let changed = before.map_or_default(|before| now.changed_since(before));
                let flickers = |key: &&NodeKey| before.is_some_and(|before| now.flickers(key, before, later));
                let flickered: Vec<&NodeKey> = changed.iter().copied().filter(flickers).collect();
                let kept = now.kept;
                KeptFrame {
                    number: kept.number,
                    at_ms: kept.at_ms,
                    causes: kept.causes.clone(),
                    changed: named(&changed),
                    changed_nodes: changed.len(),
                    flickered: named(&flickered),
                }
            })
            .collect()
    }
}

impl HarnessCore {
    /// From now on keeps the last `most` frames of this window that changed its picture (at most
    /// [`MOST_KEPT_FRAMES`]), beginning with the one shown; 0 lets them go. A kept frame shares what did not change
    /// with the frames around it.
    pub fn keep_frames(&mut self, most: usize) -> Result<(), HarnessError> {
        if most == 0 {
            self.kept_frames = None;
            return Ok(());
        }
        self.ensure_frame()?;
        let most = most.min(MOST_KEPT_FRAMES);
        if let Some(kept) = self.kept_frames.as_mut() {
            kept.most = most;
            let excess = kept.frames.len().saturating_sub(most);
            kept.frames.drain(..excess);
            return Ok(());
        }
        self.kept_frames = Some(KeptFrames::new(most));
        self.keep_this_frame();
        Ok(())
    }

    /// How many frames are kept at most; 0 when none are.
    pub fn keeps_frames(&self) -> usize {
        self.kept_frames.as_ref().map_or(0, |kept| kept.most)
    }

    /// Called with every frame made; one that draws the same picture is passed over.
    pub(crate) fn keep_changed_frame(&mut self) {
        let changed = |rendered: &crate::render::Rendered| rendered.stats.damage != DamageKind::None;
        if self.kept_frames.is_some() && self.rendered.as_ref().is_some_and(changed) {
            self.keep_this_frame();
        }
    }

    fn keep_this_frame(&mut self) {
        let at_ms = self.runtime.clock().now_ms();
        let causes = self.frame_causes().clone();
        if let (Some(kept), Some(rendered)) = (self.kept_frames.as_mut(), self.rendered.as_ref()) {
            kept.push(Kept {
                number: self.frames,
                at_ms,
                size: (self.width, self.height),
                background: rendered.background,
                causes,
                list: Arc::clone(&rendered.list),
            });
        }
    }

    /// The kept frames, oldest first: when each was drawn, why, which nodes changed in it and which only flickered.
    pub fn kept_frames(&mut self) -> Result<Vec<KeptFrame>, HarnessError> {
        self.ensure_frame()?;
        Ok(self.kept_frames.as_ref().map_or_default(KeptFrames::told))
    }

    fn kept_frame(&self, number: usize) -> Result<&Kept, HarnessError> {
        let frames = self.kept_frames.as_ref().map(|kept| &kept.frames);
        let found = frames.and_then(|frames| frames.iter().find(|frame| frame.number == number));
        found.ok_or_else(|| HarnessError::NoKeptFrame {
            number,
            kept: frames.map_or_default(|frames| frames.iter().map(|frame| frame.number).collect()),
        })
    }

    /// A kept frame drawn again by the reference renderer. Its pictures are those of now: a video shows its present
    /// frame.
    pub fn kept_picture(&mut self, number: usize) -> Result<Frame, HarnessError> {
        let kept = self.kept_frame(number)?;
        let (list, (width, height), background) = (Arc::clone(&kept.list), kept.size, kept.background);
        Ok(self
            .renderer
            .render(&list, width, height, background, &self.assets)?
            .frame)
    }

    /// `save_scene` of a kept frame, for the `replay` tool.
    pub fn save_kept_scene(&self, number: usize, path: &Path) -> Result<(), HarnessError> {
        crate::capture::write_scene(&self.kept_scene(number)?, path)
    }

    /// `saved_scene` of a kept frame, with the pictures as they are now.
    pub fn kept_scene(&self, number: usize) -> Result<SavedScene, HarnessError> {
        let kept = self.kept_frame(number)?;
        Ok(SavedScene::new(&kept.list, &self.assets, kept.size, kept.background))
    }
}
