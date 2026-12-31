//! Transforms that move with a motion: a node with a motion of its own whose transform changed draws its subtree on
//! the way from where it was towards the new transform, on the clock the animator is given; one that appears with a
//! transform to enter from moves from there.

use std::{collections::HashMap, sync::Arc};

use zelazo_ir::NodeKey;
use zelazo_layout::Rect;
use zelazo_theme::Motion;

use crate::{
    animate::{FRAME_MS, progress},
    list::DisplayList,
    op::Command,
    sight::Scrolled,
    transform::{Owner, Similarity, moved_clip},
};

/// Pixels two boxes may lie apart and still be in one place.
const SAME_PLACE: f32 = 0.05;

#[derive(Clone, Copy, Debug)]
struct Track {
    from: Similarity,
    start_ms: u64,
    motion: Motion,
}

/// What an owner's transform was in the last frame, and the way to it, if one runs.
#[derive(Clone, Copy, Debug)]
struct Kept {
    target: Similarity,
    track: Option<Track>,
    /// The laid out box of a node that travels.
    place: Option<Rect>,
}

impl Kept {
    /// The owner's own transform at `now_ms`, and whether it is still on its way.
    fn at(&self, now_ms: u64) -> (Similarity, bool) {
        match self.track {
            Some(track) => {
                let (amount, done) = progress(track.motion, now_ms.saturating_sub(track.start_ms));
                if done {
                    (self.target, false)
                } else {
                    (track.from.mix(self.target, amount), true)
                }
            }
            None => (self.target, false),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Moves {
    owners: HashMap<NodeKey, Kept>,
}

impl Moves {
    pub(crate) fn moving(&self, now_ms: u64) -> impl Iterator<Item = &NodeKey> {
        let moving = self.owners.iter().filter(move |(_, kept)| kept.at(now_ms).1);
        moving.map(|(key, _)| key)
    }

    /// Draws the subtrees of owners on their way where they are at `now_ms`; returns when the next frame is due. An
    /// owner that appears with a transform to enter from moves from there, except in the window's first frame.
    /// `any_moved`: some command of `list` belongs to a subtree with a motion. What only went along with a scrolled
    /// box does not travel.
    pub(crate) fn apply(
        &mut self,
        list: &mut DisplayList,
        now_ms: u64,
        first_frame: bool,
        any_moved: bool,
        scrolled: Option<&Scrolled<'_>>,
    ) -> Option<u64> {
        if self.owners.is_empty() && !any_moved {
            return None;
        }
        let mut seen: HashMap<NodeKey, Kept> = HashMap::with_capacity(self.owners.len());
        // How far each owner on its way is from its target, in the list's coordinates, with the clip that holds it.
        let mut away: HashMap<NodeKey, (Similarity, Option<Rect>)> = HashMap::new();
        let appears = |key: &NodeKey| !first_frame && !scrolled.is_some_and(|scrolled| scrolled.brought(key));
        for command in &list.commands {
            for owner in command.moved.iter().flat_map(|moved| &moved.owners) {
                if seen.contains_key(&owner.key) {
                    continue;
                }
                let travelled = self
                    .owners
                    .get(&owner.key)
                    .and_then(|before| Some((before.place?, owner.place?)))
                    .filter(|(old, new)| old != new)
                    .map(|(old, new)| (left_from((old, new), scrolled, owner), new))
                    .filter(|(old, new)| !same_place(*old, *new));
                let kept = match self.owners.get(&owner.key) {
                    Some(before) if travelled.is_some() || !before.target.same(owner.own) => Kept {
                        target: owner.own,
                        track: Some(Track {
                            // Where it is drawn now, seen from its new box.
                            from: travelled.map_or(before.at(now_ms).0, |(old, new)| {
                                before.at(now_ms).0.then_after(onto(new, old))
                            }),
                            start_ms: now_ms,
                            motion: owner.motion,
                        }),
                        place: owner.place,
                    },
                    Some(before) => Kept {
                        place: owner.place,
                        ..*before
                    },
                    None => Kept {
                        target: owner.own,
                        track: owner.enter.filter(|_| appears(&owner.key)).map(|enter| Track {
                            from: enter,
                            start_ms: now_ms,
                            motion: owner.motion,
                        }),
                        place: owner.place,
                    },
                };
                let (shown, running) = kept.at(now_ms);
                if running {
                    let delta = owner
                        .outer
                        .then_after(shown)
                        .then_after(owner.own.inverse())
                        .then_after(owner.outer.inverse());
                    away.insert(owner.key.clone(), (delta, owner.clip_above));
                }
                seen.insert(owner.key.clone(), kept);
            }
        }
        self.owners = seen;
        if away.is_empty() {
            return None;
        }
        for command in &mut list.commands {
            let Some(moved) = &command.moved else {
                continue;
            };
            let mut total = Similarity::IDENTITY;
            let mut clip = command.clip;
            for owner in &moved.owners {
                if let Some((delta, clip_above)) = away.get(&owner.key) {
                    total = delta.then_after(total);
                    clip = moved_clip(clip, *delta, *clip_above);
                }
            }
            if !total.is_identity() {
                let mut shown = Command::new(command.key.clone(), command.part, clip, command.op.transformed(total))
                    .rounded_clip(command.clip_radii.map(|radius| radius * total.scale));
                shown.moved = Some(Arc::clone(moved));
                *command = Arc::new(shown);
            }
        }
        Some(now_ms + FRAME_MS)
    }
}

/// Where a box of the last frame is once the boxes around it were scrolled, or where it was seen when that would be out
/// of sight: a list that stays at its end while its rows grow is scrolled by as much as all of them grew.
fn left_from((old, new): (Rect, Rect), scrolled: Option<&Scrolled<'_>>, owner: &Owner) -> Rect {
    let (x, y) = scrolled.map_or((0.0, 0.0), |scrolled| scrolled.moved(&owner.key));
    let carried = Rect::new(old.x + x, old.y + y, old.width, old.height);
    // One that glides has no size here.
    let in_sight = owner.clip_above.is_none_or(|clip| {
        carried.x <= clip.right()
            && carried.right() >= clip.x
            && carried.y <= clip.bottom()
            && carried.bottom() >= clip.y
    });
    let away = |from: Rect| (from.x - new.x).hypot(from.y - new.y);
    if !in_sight && away(old) < away(carried) {
        old
    } else {
        carried
    }
}

/// Equal but for the rounding of a scroll offset.
fn same_place(a: Rect, b: Rect) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() < SAME_PLACE;
    near(a.x, b.x) && near(a.y, b.y) && near(a.width, b.width) && near(a.height, b.height)
}

/// What draws the box `from` over the box `to`: centre onto centre, scaled by the root of the ratio of their areas,
/// so a text that grew in both directions keeps its proportions.
fn onto(from: Rect, to: Rect) -> Similarity {
    let area = |rect: Rect| rect.width * rect.height;
    let scale = if area(from) > 0.0 && area(to) > 0.0 {
        (area(to) / area(from)).sqrt()
    } else {
        1.0
    };
    let centre = |rect: Rect| (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    let ((fx, fy), (tx, ty)) = (centre(from), centre(to));
    Similarity {
        scale,
        x: tx - scale * fx,
        y: ty - scale * fy,
    }
}

/// Draws the commands of the nodes in `keys` moved by `(x, y)`, the clips inside the moved part moving with them and
/// `clip_above`, which holds it from outside, staying: the content of a scrolling box pulled past its end.
#[expect(
    clippy::implicit_hasher,
    reason = "node keys are always collected into the default hasher"
)]
pub fn shift_commands(
    list: &mut DisplayList,
    keys: &std::collections::HashSet<NodeKey>,
    (x, y): (f32, f32),
    clip_above: Option<Rect>,
) {
    let shift = Similarity { scale: 1.0, x, y };
    if shift.is_identity() {
        return;
    }
    for command in &mut list.commands {
        if !keys.contains(&command.key) {
            continue;
        }
        let clip = moved_clip(command.clip, shift, clip_above);
        let mut shown = Command::new(command.key.clone(), command.part, clip, command.op.transformed(shift))
            .rounded_clip(command.clip_radii);
        shown.moved.clone_from(&command.moved);
        *command = Arc::new(shown);
    }
}
