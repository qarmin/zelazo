//! A turned node with a motion of its own turns to a new angle over the motion instead of jumping: the animator
//! draws its layer at the angle on the way, as it does with colors.

use std::{collections::HashMap, sync::Arc};

use zelazo_ir::NodeKey;
use zelazo_theme::Motion;

use crate::{
    animate::{FRAME_MS, progress},
    list::DisplayList,
    op::{Command, Op},
};

#[derive(Clone, Copy, Debug)]
struct Track {
    from: f32,
    to: f32,
    start_ms: u64,
    motion: Motion,
}

#[derive(Clone, Copy, Debug)]
struct Shown {
    target: f32,
    track: Option<Track>,
}

impl Shown {
    fn angle_at(&self, now_ms: u64) -> f32 {
        self.track.map_or(self.target, |track| {
            let amount = progress(track.motion, now_ms.saturating_sub(track.start_ms)).0;
            track.from + (track.to - track.from) * amount
        })
    }
}

/// The angle each turned layer with a motion showed last.
#[derive(Debug, Default)]
pub(crate) struct Angles {
    shown: HashMap<NodeKey, Shown>,
}

impl Angles {
    pub(crate) fn moving(&self) -> impl Iterator<Item = &NodeKey> {
        let turning = self.shown.iter().filter(|(_, shown)| shown.track.is_some());
        turning.map(|(key, _)| key)
    }

    /// Draws the turned layers in `list` whose angle changed at the angle of `now_ms` on their way; when the next
    /// frame is due, `None` when none turns. `layers`: whether `list` has a turned layer at all.
    pub(crate) fn apply(
        &mut self,
        list: &mut DisplayList,
        motions: &HashMap<NodeKey, Motion>,
        now_ms: u64,
        layers: bool,
    ) -> Option<u64> {
        if !layers && self.shown.is_empty() {
            return None;
        }
        let mut seen = HashMap::new();
        let mut running = false;
        for command in &mut list.commands {
            let Op::Turned { angle: target, .. } = command.op else {
                continue;
            };
            let Some(motion) = motions
                .get(&command.key)
                .copied()
                .filter(|motion| *motion != Motion::None)
            else {
                continue;
            };
            let track = match self.shown.remove(&command.key) {
                Some(before) if before.target.to_bits() != target.to_bits() => Some(Track {
                    from: before.angle_at(now_ms),
                    to: target,
                    start_ms: now_ms,
                    motion,
                }),
                Some(before) => before.track,
                None => None,
            }
            .filter(|track| !progress(track.motion, now_ms.saturating_sub(track.start_ms)).1);
            let shown = Shown { target, track };
            if track.is_some() {
                *command = Arc::new(at_angle(command, shown.angle_at(now_ms)));
                running = true;
            }
            seen.insert(command.key.clone(), shown);
        }
        self.shown = seen;
        running.then_some(now_ms + FRAME_MS)
    }
}

/// The turned layer `command` drawn at `angle`.
fn at_angle(command: &Command, angle: f32) -> Command {
    let Op::Turned { center, commands, .. } = &command.op else {
        return command.clone();
    };
    let op = Op::Turned {
        rect: crate::turn::turned_rect(commands, angle, *center),
        angle,
        center: *center,
        commands: commands.clone(),
    };
    Command::new(command.key.clone(), command.part, command.clip, op)
}

/// The turned layer `command` drawing `commands` instead, as recolored by the animator.
pub(crate) fn with_commands(command: &Command, commands: Vec<Arc<Command>>) -> Command {
    let Op::Turned {
        rect, angle, center, ..
    } = command.op
    else {
        return command.clone();
    };
    let op = Op::Turned {
        rect,
        angle,
        center,
        commands,
    };
    Command::new(command.key.clone(), command.part, command.clip, op)
}
