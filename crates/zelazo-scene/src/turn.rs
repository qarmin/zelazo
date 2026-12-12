//! Turned subtrees (`Style::rotate`): the commands of a turned node and everything in it are drawn upright as one
//! layer, which `Op::Turned` then draws turned about the middle of the node. A command carries the turn of its nearest
//! turned node while the scene is built; the list a frame hands on holds each run of such commands as one command.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use zelazo_ir::NodeKey;
use zelazo_layout::Rect;

use crate::op::{Command, Op, Part};

/// A turned node as the commands in its subtree see it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub key: NodeKey,
    /// Degrees clockwise.
    pub angle: f32,
    /// The middle of the node's box where it is drawn, in the coordinates of the layer it is drawn into.
    pub center: [f32; 2],
    /// What cuts the turned layer: the clip of the turned node, in the coordinates of the layer it is drawn into;
    /// `None` where that is the clip of the layer itself.
    pub clip: Option<Rect>,
    /// The clip of the turned node as the commands under it get it: such a clip cuts the layer, not them.
    pub outer: Option<Rect>,
    /// The turned node above this one.
    pub above: Option<Arc<Self>>,
    /// The nodes at and above the turned node that move with a motion: the layer moves with them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<Arc<crate::Moved>>,
}

impl Turn {
    /// The turn a node of `key` drawn by `transform` within `rect` under `clip` gives its subtree.
    pub(crate) fn of_node(
        (key, angle): (&NodeKey, f32),
        (rect, transform): (Rect, crate::Similarity),
        clip: Option<Rect>,
        (above, moved): (Option<&Arc<Self>>, Option<&Arc<crate::Moved>>),
    ) -> Self {
        Self {
            key: key.clone(),
            angle,
            center: transform.point([rect.x + rect.width / 2.0, rect.y + rect.height / 2.0]),
            clip: inner_clip(clip, above),
            outer: clip,
            above: above.cloned(),
            moved: moved.cloned(),
        }
    }

    fn depth(&self) -> usize {
        1 + self.above.as_ref().map_or(0, |above| above.depth())
    }

    /// The turn `level` steps down from the outermost one, which is level 0.
    fn at_level(self: &Arc<Self>, level: usize) -> Option<&Arc<Self>> {
        let mut turn = self;
        for _ in level + 1..self.depth() {
            turn = turn.above.as_ref()?;
        }
        (level < self.depth()).then_some(turn)
    }
}

/// The clip a command under `turn` is cut to in its layer: the clip that cuts the whole layer cuts it there instead.
pub(crate) fn inner_clip(clip: Option<Rect>, turn: Option<&Arc<Turn>>) -> Option<Rect> {
    match turn {
        Some(turn) if turn.outer == clip => None,
        _ => clip,
    }
}

/// `point` turned by `angle` degrees clockwise about `center`.
pub fn turned_point([x, y]: [f32; 2], angle: f32, [cx, cy]: [f32; 2]) -> [f32; 2] {
    let (sin, cos) = angle.to_radians().sin_cos();
    let (dx, dy) = (x - cx, y - cy);
    [cx + dx * cos - dy * sin, cy + dx * sin + dy * cos]
}

/// The whole pixels that hold `commands` turned by `angle` about `center`, with a pixel more on each side for the
/// smoothed edges.
pub fn turned_rect(commands: &[Arc<Command>], angle: f32, center: [f32; 2]) -> Rect {
    let Some(upright) = commands.iter().filter_map(|command| command.bounds()).reduce(union) else {
        return Rect::new(center[0], center[1], 0.0, 0.0);
    };
    let corners = [
        [upright.x, upright.y],
        [upright.right(), upright.y],
        [upright.x, upright.bottom()],
        [upright.right(), upright.bottom()],
    ]
    .map(|corner| turned_point(corner, angle, center));
    let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for [x, y] in corners {
        (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
    }
    // A quarter turn lands a hair off whole pixels; that hair must not cost a pixel.
    let settled = |value: f32| (value * 1024.0).round() / 1024.0;
    let (left, top) = (settled(left).floor() - 1.0, settled(top).floor() - 1.0);
    Rect::new(
        left,
        top,
        settled(right).ceil() + 1.0 - left,
        settled(bottom).ceil() + 1.0 - top,
    )
}

/// The smallest box holding both.
pub fn union(a: Rect, b: Rect) -> Rect {
    let (left, top) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(
        left,
        top,
        a.right().max(b.right()) - left,
        a.bottom().max(b.bottom()) - top,
    )
}

/// The command drawing `commands` turned as `turn` says.
pub fn turned_command(turn: &Turn, commands: Vec<Arc<Command>>) -> Command {
    let mut command = Command::new(
        turn.key.clone(),
        Part::Turned,
        turn.clip,
        Op::Turned {
            rect: turned_rect(&commands, turn.angle, turn.center),
            angle: turn.angle,
            center: turn.center,
            commands,
        },
    );
    command.moved.clone_from(&turn.moved);
    command
}

/// The list with every run of commands under one turned node as one `Op::Turned` command, nested as the nodes are;
/// `commands` as they are when none is `turned`.
pub(crate) fn group_turned(commands: Vec<Arc<Command>>, turned: bool) -> Vec<Arc<Command>> {
    if turned { group(&commands, 0) } else { commands }
}

fn group(commands: &[Arc<Command>], level: usize) -> Vec<Arc<Command>> {
    let turn_of = |command: &Command| command.turn.as_ref().and_then(|turn| turn.at_level(level)).cloned();
    let mut out = Vec::with_capacity(commands.len());
    let mut index = 0;
    while let Some(command) = commands.get(index) {
        let Some(turn) = turn_of(command) else {
            out.push(Arc::clone(command));
            index += 1;
            continue;
        };
        let run = commands
            .get(index..)
            .unwrap_or_default()
            .iter()
            .take_while(|other| turn_of(other).is_some_and(|other| Arc::ptr_eq(&other, &turn) || other == turn))
            .count();
        let inner = group(commands.get(index..index + run).unwrap_or_default(), level + 1);
        out.push(Arc::new(turned_command(&turn, inner)));
        index += run;
    }
    out
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
