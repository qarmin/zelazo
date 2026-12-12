//! Color transitions: a node whose style has a motion token changes its colors over time instead of at once. The
//! animator sits between the built list and the renderers, keyed by node and part, and samples on the clock it is
//! given, so tests drive it with a manual clock and an idle window gets no frames once every transition ended.

use std::collections::HashMap;
use std::sync::Arc;

use zelazo_ir::NodeKey;
use zelazo_theme::{Color, Curve, Motion};

use crate::list::DisplayList;
use crate::op::{Command, Op, Part};
use crate::watch::{Traits, Watch};

/// How often a running transition asks for a frame.
pub const FRAME_MS: u64 = 16;

#[derive(Clone, Copy, Debug)]
struct Track {
    from: Color,
    to: Color,
    start_ms: u64,
    motion: Motion,
}

/// What a frame showed for one part, and the transition towards its color, if one runs; the command itself and its
/// place in paint order, so the part can fade out where it was when it disappears.
#[derive(Clone, Debug)]
struct Shown {
    target: Color,
    track: Option<Track>,
    motion: Motion,
    command: Arc<Command>,
    index: usize,
}

/// A part that disappeared and fades out from what it showed: drawn only in the list, never in the tree.
#[derive(Clone, Debug)]
struct Ghost {
    id: (NodeKey, Part),
    command: Arc<Command>,
    index: usize,
    from: Color,
    start_ms: u64,
    motion: Motion,
}

impl Shown {
    fn color_at(&self, now_ms: u64) -> Color {
        match self.track {
            Some(track) => mix(
                track.from,
                track.to,
                progress(track.motion, now_ms.saturating_sub(track.start_ms)).0,
            ),
            None => self.target,
        }
    }
}

#[derive(Debug, Default)]
pub struct Animator {
    shown: HashMap<(NodeKey, Part), Shown>,
    ghosts: Vec<Ghost>,
    /// Frames seen: what appears in the first one is the window opening, not something to fade in.
    frames: u64,
    moves: crate::moves::Moves,
    angles: crate::turn_motion::Angles,
    watch: Watch,
    /// Spinning lines stand at the angle they were drawn with (`ViewCx::still`).
    still: bool,
}

pub(crate) fn color_of(op: &mut Op) -> Option<&mut Color> {
    match op {
        Op::Fill { color, .. }
        | Op::Stroke { color, .. }
        | Op::Text { color, .. }
        | Op::Polygon { color, .. }
        | Op::Polyline { color, .. }
        | Op::Image { tint: color, .. }
        | Op::Video { tint: color, .. }
        | Op::Canvas { tint: color, .. }
        | Op::Backdrop { tint: color, .. } => Some(color),
        Op::Shadow { shadow, .. } => Some(&mut shadow.color),
        Op::Gradient { .. } | Op::Turned { .. } => None,
    }
}

fn color_in(op: &Op) -> Option<Color> {
    match op {
        Op::Fill { color, .. }
        | Op::Stroke { color, .. }
        | Op::Text { color, .. }
        | Op::Polygon { color, .. }
        | Op::Polyline { color, .. }
        | Op::Image { tint: color, .. }
        | Op::Video { tint: color, .. }
        | Op::Canvas { tint: color, .. }
        | Op::Backdrop { tint: color, .. } => Some(*color),
        Op::Shadow { shadow, .. } => Some(shadow.color),
        Op::Gradient { .. } | Op::Turned { .. } => None,
    }
}

/// Whether `command`, or a command of a turned layer it is, is the part `id`.
fn draws(command: &Command, (key, part): &(NodeKey, Part)) -> bool {
    match &command.op {
        Op::Turned { commands, .. } => commands.iter().any(|command| draws(command, &(key.clone(), *part))),
        _ => command.key == *key && command.part == *part,
    }
}

fn curve(curve: Curve, t: f32) -> f32 {
    match curve {
        Curve::Linear => t,
        Curve::EaseIn => t * t * t,
        Curve::EaseOut => 1.0 - (1.0 - t).powi(3),
        Curve::EaseInOut if t < 0.5 => 4.0 * t * t * t,
        Curve::EaseInOut => 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0,
    }
}

/// How far along a transition is after `elapsed_ms` (it may overshoot 1 with a spring), and whether it has ended.
pub(crate) fn progress(motion: Motion, elapsed_ms: u64) -> (f32, bool) {
    match motion {
        Motion::None => (1.0, true),
        Motion::Ease {
            duration_ms,
            curve: shape,
        } => {
            if elapsed_ms >= u64::from(duration_ms) {
                (1.0, true)
            } else {
                (curve(shape, elapsed_ms as f32 / duration_ms as f32), false)
            }
        }
        Motion::Spring { stiffness, damping } => {
            // A unit mass on a spring from 0 to 1; it has settled once the envelope is under a thousandth.
            let omega = stiffness.max(1.0).sqrt();
            let zeta = (damping / (2.0 * omega)).max(0.0);
            let t = elapsed_ms as f32 / 1000.0;
            let decay = zeta.max(0.05) * omega;
            if t * decay > 1000_f32.ln() {
                return (1.0, true);
            }
            let value = if zeta < 1.0 {
                let damped = omega * (1.0 - zeta * zeta).sqrt();
                1.0 - (-zeta * omega * t).exp() * ((damped * t).cos() + zeta * omega / damped * (damped * t).sin())
            } else {
                1.0 - (-omega * t).exp() * (1.0 + omega * t)
            };
            (value, false)
        }
    }
}

fn mix(from: Color, to: Color, amount: f32) -> Color {
    let channel = |a: u8, b: u8| {
        (f32::from(a) + (f32::from(b) - f32::from(a)) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: channel(from.a, to.a),
    }
}

impl Animator {
    pub fn set_still(&mut self, still: bool) {
        self.still = still;
    }

    /// Puts the colors of `now_ms` into `list`: a part of a node in `motions` whose color differs from the last frame's
    /// starts moving from what it showed towards the new color; turns every spinning line to its angle; and draws the
    /// subtree of a node whose transform changed on its way to the new one. Returns
    /// when the next frame is due, `None` once every transition has ended and nothing spins.
    pub fn apply(&mut self, list: &mut DisplayList, motions: &HashMap<NodeKey, Motion>, now_ms: u64) -> Option<u64> {
        let Traits {
            turns, moved, layers, ..
        } = self.watch.note(list);
        let turning = if self.still || !turns {
            None
        } else {
            crate::spin::turn_lines(list, now_ms)
        };
        let fading = self.recolor(list, motions, now_ms);
        let moving = self.moves.apply(list, now_ms, self.frames == 1, moved);
        let swinging = self.angles.apply(list, motions, now_ms, layers);
        turning.into_iter().chain(fading).chain(moving).chain(swinging).min()
    }

    fn recolor(&mut self, list: &mut DisplayList, motions: &HashMap<NodeKey, Motion>, now_ms: u64) -> Option<u64> {
        let mut running = false;
        let mut seen = HashMap::with_capacity(self.shown.len());
        self.frames += 1;
        if motions.is_empty() && self.shown.is_empty() && self.ghosts.is_empty() {
            return None;
        }
        let first_frame = self.frames == 1;
        for (index, command) in list.commands.iter_mut().enumerate() {
            running |= self.track(command, index, (motions, now_ms, first_frame), &mut seen);
        }
        // What had a motion and is gone fades out where it was, unless it came back.
        for (id, gone) in std::mem::take(&mut self.shown) {
            let still_drawn = || list.commands.iter().any(|command| draws(command, &id));
            if !first_frame && gone.motion != Motion::None && !still_drawn() {
                self.ghosts.push(Ghost {
                    from: gone.color_at(now_ms),
                    id,
                    command: gone.command,
                    index: gone.index,
                    start_ms: now_ms,
                    motion: gone.motion,
                });
            }
        }
        self.ghosts.retain(|ghost| {
            !seen.contains_key(&ghost.id) && !progress(ghost.motion, now_ms.saturating_sub(ghost.start_ms)).1
        });
        self.ghosts.sort_by_key(|ghost| ghost.index);
        for (inserted, ghost) in self.ghosts.iter().enumerate() {
            let amount = progress(ghost.motion, now_ms.saturating_sub(ghost.start_ms)).0;
            let mut command = Command::clone(&ghost.command);
            command.recolor(|_| mix(ghost.from, Color { a: 0, ..ghost.from }, amount));
            list.commands
                .insert((ghost.index + inserted).min(list.commands.len()), Arc::new(command));
            running = true;
        }
        self.shown = seen;
        running.then_some(now_ms + FRAME_MS)
    }

    /// Tracks the color of `command` (or of the commands of a turned layer) at `index` of the list into `seen`;
    /// whether a transition is running on it.
    fn track(
        &mut self,
        command: &mut Arc<Command>,
        index: usize,
        (motions, now_ms, first_frame): (&HashMap<NodeKey, Motion>, u64, bool),
        seen: &mut HashMap<(NodeKey, Part), Shown>,
    ) -> bool {
        if let Op::Turned { commands, .. } = &command.op {
            let mut inner = commands.clone();
            let mut running = false;
            for nested in &mut inner {
                running |= self.track(nested, index, (motions, now_ms, first_frame), seen);
            }
            let same = inner.iter().zip(commands).all(|(now, before)| Arc::ptr_eq(now, before));
            if !same {
                *command = Arc::new(crate::turn_motion::with_commands(command, inner));
            }
            return running;
        }
        // A node without a motion jumps to its colors, so it needs no history; most frames track nothing.
        let Some(motion) = motions.get(&command.key).copied() else {
            return false;
        };
        let Some(target) = color_in(&command.op) else {
            return false;
        };
        let id = (command.key.clone(), command.part);
        let before = self.shown.remove(&id);
        let track = match &before {
            Some(previous) if previous.target != target && motion != Motion::None => Some(Track {
                from: previous.color_at(now_ms),
                to: target,
                start_ms: now_ms,
                motion,
            }),
            // Something with a motion that was not there before (a menu, a popup) fades in.
            None if !first_frame && motion != Motion::None => Some(Track {
                from: Color { a: 0, ..target },
                to: target,
                start_ms: now_ms,
                motion,
            }),
            _ => before.as_ref().and_then(|shown| shown.track),
        };
        let track = track
            .filter(|active| active.to == target && !progress(active.motion, now_ms.saturating_sub(active.start_ms)).1);
        if let Some(active) = track {
            let amount = progress(active.motion, now_ms.saturating_sub(active.start_ms)).0;
            Arc::make_mut(command).recolor(|_| mix(active.from, active.to, amount));
        }
        let shown = Shown {
            target,
            track,
            motion,
            command: Arc::clone(command),
            index,
        };
        seen.insert(id, shown);
        track.is_some()
    }
}

#[cfg(test)]
mod tests {
    use zelazo_layout::Rect;

    use super::*;

    fn box_of(color: Color) -> DisplayList {
        DisplayList::from_iter([Command::new(
            NodeKey::new("button"),
            Part::Fill,
            None,
            Op::Fill {
                rect: Rect::new(0.0, 0.0, 10.0, 10.0),
                radii: crate::Radii::ZERO,
                color,
            },
        )])
    }

    fn fill(list: &DisplayList) -> Color {
        match list.commands[0].op {
            Op::Fill { color, .. } => color,
            _ => panic!("a fill"),
        }
    }

    #[test]
    fn a_changed_color_moves_over_the_duration_and_then_asks_for_no_frames() {
        let motions = HashMap::from([(
            NodeKey::new("button"),
            Motion::Ease {
                duration_ms: 100,
                curve: Curve::Linear,
            },
        )]);
        let mut animator = Animator::default();
        let (black, white) = (Color::rgb(0, 0, 0), Color::rgb(255, 255, 255));
        assert_eq!(
            animator.apply(&mut box_of(black), &motions, 0),
            None,
            "the first frame shows it as it is"
        );
        let mut list = box_of(white);
        assert_eq!(animator.apply(&mut list, &motions, 1000), Some(1016));
        assert_eq!(fill(&list), black, "starts where it was");
        let mut list = box_of(white);
        animator.apply(&mut list, &motions, 1050);
        assert_eq!(fill(&list), Color::rgb(128, 128, 128));
        // Turned back halfway: from the gray shown now, not from white.
        let mut list = box_of(black);
        animator.apply(&mut list, &motions, 1050);
        assert_eq!(fill(&list), Color::rgb(128, 128, 128));
        let mut list = box_of(black);
        assert_eq!(animator.apply(&mut list, &motions, 1150), None);
        assert_eq!(fill(&list), black);
        let mut list = box_of(white);
        assert_eq!(
            animator.apply(&mut list, &HashMap::new(), 2000),
            None,
            "no motion: at once"
        );
        assert_eq!(fill(&list), white);
    }

    #[test]
    fn a_spring_overshoots_a_little_and_settles() {
        let spring = Motion::Spring {
            stiffness: 300.0,
            damping: 24.0,
        };
        let peak = (0..2000).map(|ms| progress(spring, ms).0).fold(0.0, f32::max);
        assert!(peak > 1.0 && peak < 1.1, "{peak}");
        assert!(progress(spring, 1000).1, "settled within a second");
    }

    #[test]
    fn a_part_that_appears_with_a_motion_fades_in_but_not_in_the_first_frame() {
        let motions = HashMap::from([(
            NodeKey::new("button"),
            Motion::Ease {
                duration_ms: 100,
                curve: Curve::Linear,
            },
        )]);
        let red = Color::rgb(255, 0, 0);
        let mut animator = Animator::default();
        let mut list = box_of(red);
        assert_eq!(
            animator.apply(&mut list, &motions, 0),
            None,
            "the window opening: shown at once"
        );
        let mut animator = Animator::default();
        animator.apply(&mut DisplayList::default(), &motions, 0);
        let mut list = box_of(red);
        assert!(animator.apply(&mut list, &motions, 1000).is_some());
        assert_eq!(fill(&list).a, 0, "appears transparent");
        let mut list = box_of(red);
        animator.apply(&mut list, &motions, 1050);
        assert_eq!(fill(&list).a, 128);
        let mut list = box_of(red);
        assert_eq!(animator.apply(&mut list, &motions, 1100), None);
        assert_eq!(fill(&list), red);
    }

    #[test]
    fn a_part_with_a_motion_that_disappears_fades_out_where_it_was() {
        let motions = HashMap::from([(
            NodeKey::new("button"),
            Motion::Ease {
                duration_ms: 100,
                curve: Curve::Linear,
            },
        )]);
        let red = Color::rgb(255, 0, 0);
        let mut animator = Animator::default();
        animator.apply(&mut box_of(red), &motions, 0);
        let mut empty = DisplayList::default();
        assert!(animator.apply(&mut empty, &motions, 1000).is_some(), "it still moves");
        assert_eq!(fill(&empty), red, "starts as it was");
        let mut empty = DisplayList::default();
        animator.apply(&mut empty, &motions, 1050);
        assert_eq!(fill(&empty).a, 128, "half gone");
        let mut empty = DisplayList::default();
        assert_eq!(animator.apply(&mut empty, &motions, 1100), None);
        assert!(empty.commands.is_empty(), "gone for good");
        // Back before the fade ends: the ghost goes, the part is drawn once.
        animator.apply(&mut box_of(red), &motions, 2000);
        animator.apply(&mut DisplayList::default(), &motions, 3000);
        let mut back = box_of(red);
        animator.apply(&mut back, &motions, 3020);
        assert_eq!(back.commands.len(), 1);
    }
}
