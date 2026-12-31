//! Color transitions: a node whose style has a motion token changes its colors over time instead of at once. The
//! animator sits between the built list and the renderers, keyed by node and part, and samples on the clock it is
//! given, so tests drive it with a manual clock and an idle window gets no frames once every transition ended.

use std::{collections::HashMap, sync::Arc};

use zelazo_ir::NodeKey;
use zelazo_layout::Layout;
use zelazo_theme::{Curve, Motion};

use crate::{
    last_look::LastLook,
    list::DisplayList,
    op::{Command, Op, Part},
    paint::Paint,
    sight::{Offsets, Scrolled},
    watch::{Traits, Watch},
};

/// How often a running transition asks for a frame.
pub const FRAME_MS: u64 = 16;

#[derive(Clone, Debug)]
struct Track {
    from: Paint,
    to: Paint,
    start_ms: u64,
    motion: Motion,
}

/// What a frame showed for one part, and the transition towards its color, if one runs; the command itself and its
/// place in paint order, so the part can fade out where it was when it disappears.
#[derive(Clone, Debug)]
struct Shown {
    target: Paint,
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
    from: Paint,
    start_ms: u64,
    motion: Motion,
}

impl Track {
    fn paint_at(&self, now_ms: u64) -> Paint {
        self.from.mix(&self.to, self.progress(now_ms).0)
    }

    fn progress(&self, now_ms: u64) -> (f32, bool) {
        progress(self.motion, now_ms.saturating_sub(self.start_ms))
    }
}

impl Shown {
    fn paint_at(&self, now_ms: u64) -> Paint {
        self.track
            .as_ref()
            .map_or_else(|| self.target.clone(), |track| track.paint_at(now_ms))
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
    /// The clock of the last frame.
    at_ms: u64,
    watch: Watch,
    offsets: Offsets,
    /// Spinning lines stand at the angle they were drawn with (`ViewCx::still`).
    still: bool,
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

/// What the parts of a frame are tracked with: the motions, the clock, what is there at once, and the last frame.
type Frame<'a, 'l> = (
    &'a HashMap<NodeKey, Motion>,
    u64,
    &'a dyn Fn(&NodeKey) -> bool,
    &'a LastLook<'l>,
);

impl Animator {
    pub fn set_still(&mut self, still: bool) {
        self.still = still;
    }

    /// Puts the colors of `now_ms` into `list`: a part of a node in `motions` whose color differs from the last frame's
    /// starts moving from what it showed towards the new color; turns every spinning line to its angle; and draws the
    /// subtree of a node whose transform changed on its way to the new one. Returns
    /// when the next frame is due, `None` once every transition has ended and nothing spins.
    pub fn apply(&mut self, list: &mut DisplayList, motions: &HashMap<NodeKey, Motion>, now_ms: u64) -> Option<u64> {
        self.apply_scrolled(list, motions, now_ms, None, None)
    }

    /// `apply` for the list of a `layout`, its places multiplied by the scale: a part that only scrolled into sight or
    /// out of it is there or gone at once instead of fading. `unseen` says how far a node was scrolled down in all only
    /// so that its content stays where it is (`UiStore::unseen_scroll` of zelazo-app). `drawn` is the list of the last
    /// frame, for a node that had no motion in it.
    pub fn apply_in(
        &mut self,
        list: &mut DisplayList,
        motions: &HashMap<NodeKey, Motion>,
        now_ms: u64,
        (layout, scale): (&Layout, f32),
        unseen: &dyn Fn(&NodeKey) -> f64,
        drawn: Option<&DisplayList>,
    ) -> Option<u64> {
        // Most windows have no node with a motion on most frames, and then nothing asks where things were.
        let idle = motions.is_empty() && self.shown.is_empty() && self.offsets.is_empty();
        let scrolled = (!idle).then(|| self.offsets.follow(layout, scale, unseen));
        self.apply_scrolled(list, motions, now_ms, scrolled.as_ref(), drawn)
    }

    fn apply_scrolled(
        &mut self,
        list: &mut DisplayList,
        motions: &HashMap<NodeKey, Motion>,
        now_ms: u64,
        scrolled: Option<&Scrolled<'_>>,
        drawn: Option<&DisplayList>,
    ) -> Option<u64> {
        self.at_ms = now_ms;
        let Traits {
            turns, moved, layers, ..
        } = self.watch.note(list);
        let turning = if self.still || !turns {
            None
        } else {
            crate::spin::turn_lines(list, now_ms)
        };
        let fading = self.recolor(list, motions, now_ms, scrolled, &LastLook::new(drawn));
        let moving = self.moves.apply(list, now_ms, self.frames == 1, moved, scrolled);
        let swinging = self.angles.apply(list, motions, now_ms, layers);
        turning.into_iter().chain(fading).chain(moving).chain(swinging).min()
    }

    /// The nodes that were on their way in the last frame, which showed `list`: a color, a place, an angle or a spin.
    /// Sorted.
    pub fn moving(&self, list: &DisplayList) -> Vec<NodeKey> {
        let recolored = self.shown.iter().filter(|(_, shown)| shown.track.is_some());
        let mut keys: Vec<&NodeKey> = recolored.map(|((key, _), _)| key).collect();
        keys.extend(self.ghosts.iter().map(|ghost| &ghost.id.0));
        keys.extend(self.moves.moving(self.at_ms));
        keys.extend(self.angles.moving());
        if !self.still {
            let spinning = list.commands.iter().filter(|command| crate::spin::turns(command));
            keys.extend(spinning.map(|command| &command.key));
        }
        keys.sort_unstable();
        keys.dedup();
        keys.into_iter().cloned().collect()
    }

    fn recolor(
        &mut self,
        list: &mut DisplayList,
        motions: &HashMap<NodeKey, Motion>,
        now_ms: u64,
        scrolled: Option<&Scrolled<'_>>,
        drawn: &LastLook<'_>,
    ) -> Option<u64> {
        let mut running = false;
        let mut seen = HashMap::with_capacity(self.shown.len());
        self.frames += 1;
        if motions.is_empty() && self.shown.is_empty() && self.ghosts.is_empty() {
            return None;
        }
        let first_frame = self.frames == 1;
        let at_once = |key: &NodeKey| first_frame || scrolled.is_some_and(|scrolled| scrolled.brought(key));
        for (index, command) in list.commands.iter_mut().enumerate() {
            running |= self.track(command, index, (motions, now_ms, &at_once, drawn), &mut seen);
        }
        // What had a motion and is gone fades out where it was, unless it came back.
        for (id, gone) in std::mem::take(&mut self.shown) {
            let still_drawn = || list.commands.iter().any(|command| draws(command, &id));
            let scrolled_out = || scrolled.is_some_and(|scrolled| scrolled.took(&gone.command));
            if !first_frame && gone.motion != Motion::None && !still_drawn() && !scrolled_out() {
                self.ghosts.push(Ghost {
                    from: gone.paint_at(now_ms),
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
            command.repaint(ghost.from.mix(&ghost.from.clear(), amount));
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
        (motions, now_ms, at_once, drawn): Frame<'_, '_>,
        seen: &mut HashMap<(NodeKey, Part), Shown>,
    ) -> bool {
        if let Op::Turned { commands, .. } = &command.op {
            let mut inner = commands.clone();
            let mut running = false;
            for nested in &mut inner {
                running |= self.track(nested, index, (motions, now_ms, at_once, drawn), seen);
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
        let Some(target) = Paint::of(&command.op) else {
            return false;
        };
        let id = (command.key.clone(), command.part);
        let before = self.shown.remove(&id);
        let track = match &before {
            Some(previous) if previous.target != target && motion != Motion::None => Some(Track {
                from: previous.paint_at(now_ms),
                to: target.clone(),
                start_ms: now_ms,
                motion,
            }),
            // Something with a motion that was not there before (a menu, a popup) fades in.
            None if motion != Motion::None && !at_once(&command.key) => {
                let from = drawn.paint(&command.key, command.part);
                (from.as_ref() != Some(&target)).then(|| Track {
                    from: from.unwrap_or_else(|| target.clear()),
                    to: target.clone(),
                    start_ms: now_ms,
                    motion,
                })
            }
            _ => before.as_ref().and_then(|shown| shown.track.clone()),
        };
        let track = track.filter(|active| active.to == target && !active.progress(now_ms).1);
        if let Some(active) = &track {
            Arc::make_mut(command).repaint(active.paint_at(now_ms));
        }
        let running = track.is_some();
        let shown = Shown {
            target,
            track,
            motion,
            command: Arc::clone(command),
            index,
        };
        seen.insert(id, shown);
        running
    }
}

#[cfg(test)]
mod tests {
    use zelazo_layout::Rect;
    use zelazo_theme::Color;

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
    fn a_gradient_with_a_motion_fades_in_and_out_like_a_plain_fill() {
        let motions = HashMap::from([(
            NodeKey::new("button"),
            Motion::Ease {
                duration_ms: 100,
                curve: Curve::Linear,
            },
        )]);
        let shaded = || {
            let mut list = box_of(Color::rgb(0, 0, 0));
            Arc::make_mut(&mut list.commands[0]).op = Op::Gradient {
                rect: Rect::new(0.0, 0.0, 10.0, 10.0),
                radii: crate::Radii::ZERO,
                stops: vec![Color::rgb(255, 0, 0), Color::rgb(0, 0, 255)],
                angle: 0.0,
                shape: zelazo_ir::GradientShape::default(),
            };
            list
        };
        let alphas = |list: &DisplayList| match &list.commands[0].op {
            Op::Gradient { stops, .. } => stops.iter().map(|stop| stop.a).collect::<Vec<_>>(),
            _ => panic!("a gradient"),
        };
        let mut animator = Animator::default();
        animator.apply(&mut DisplayList::default(), &motions, 0);
        animator.apply(&mut shaded(), &motions, 1000);
        let mut half = shaded();
        let before = half.commands[0].hash;
        assert!(animator.apply(&mut half, &motions, 1050).is_some());
        assert_eq!(alphas(&half), [128, 128]);
        assert_ne!(half.commands[0].hash, before, "the diff sees it");
        let mut whole = shaded();
        assert_eq!(animator.apply(&mut whole, &motions, 1100), None);
        assert_eq!(alphas(&whole), [255, 255]);
        animator.apply(&mut DisplayList::default(), &motions, 2000);
        let mut gone = DisplayList::default();
        animator.apply(&mut gone, &motions, 2050);
        assert_eq!(alphas(&gone), [128, 128]);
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
