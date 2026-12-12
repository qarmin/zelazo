//! The numbers behind the motion sentences of a screen, for a plot: per node and channel that differ between two
//! tapes, its value at every moment on both sides.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{Channel, Color, Look, Tape, Track, Value, read};

pub const MAX_CURVES: usize = 8;
pub const MAX_MOMENTS: usize = 1000;

/// One channel of one node over the moments of a tape, both sides; `None` where it is not drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotionCurve {
    /// `after switch: label "Note" (note) x`.
    pub title: String,
    pub at_ms: Vec<u64>,
    pub before: Vec<Option<f32>>,
    pub after: Vec<Option<f32>>,
}

/// A color as one number a curve can show: its alpha when the alphas differ, otherwise its brightness, both 0-255.
fn color_number(color: Option<Color>, alpha: bool) -> Option<f32> {
    let Color([r, g, b, a]) = color?;
    Some(if alpha {
        f32::from(a)
    } else {
        (f32::from(r) * 0.299 + f32::from(g) * 0.587 + f32::from(b) * 0.114).round()
    })
}

fn numbers(track: &Track, pick: &dyn Fn(Look) -> Option<f32>) -> Vec<Option<f32>> {
    track.looks.iter().map(|look| look.and_then(pick)).collect()
}

/// The channels of a node that differ beyond the tolerance at some moment, as curves.
fn track_curves(label: &str, at_ms: &[u64], before: &Track, after: &Track, out: &mut Vec<MotionCurve>) {
    for channel in Channel::ALL {
        if channel == Channel::Shown {
            continue;
        }
        let differs = before.looks.iter().zip(&after.looks).any(|(a, b)| {
            matches!((Value::of(*a, channel), Value::of(*b, channel)), (Some(a), Some(b)) if a.beyond(b).is_some())
        });
        if !differs {
            continue;
        }
        let color = |look: Look| match channel {
            Channel::Fill => look.fill,
            Channel::Border => look.border,
            _ => look.ink,
        };
        let alphas = |track: &Track| numbers(track, &|look| color_number(color(look), true));
        let alpha =
            matches!(channel, Channel::Fill | Channel::Border | Channel::Ink) && alphas(before) != alphas(after);
        let pick = |look: Look| -> Option<f32> {
            let edge = |index: usize| look.drawn.and_then(|drawn| drawn.get(index).copied());
            match channel {
                Channel::Shown => None,
                Channel::X => edge(0),
                Channel::Y => edge(1),
                Channel::Width => edge(2),
                Channel::Height => edge(3),
                Channel::Turn => look.turn,
                Channel::Fill | Channel::Border | Channel::Ink => color_number(color(look), alpha),
            }
        };
        let what = match channel {
            Channel::Fill | Channel::Border | Channel::Ink if alpha => format!("{} alpha", channel.name()),
            Channel::Fill | Channel::Border | Channel::Ink => format!("{} brightness", channel.name()),
            _ => channel.name().to_owned(),
        };
        out.push(MotionCurve {
            title: format!("{label}: {} {what}", after.node),
            at_ms: at_ms.to_vec(),
            before: numbers(before, &pick),
            after: numbers(after, &pick),
        });
    }
}

/// The curves of every tape of the screen `key` both snapshots have at the same moments, the first `MAX_CURVES`.
pub fn curves_of(
    before_dir: &Path,
    after_dir: &Path,
    key: &str,
    before: &BTreeMap<(String, String), String>,
    after: &BTreeMap<(String, String), String>,
) -> Vec<MotionCurve> {
    let mut out = Vec::new();
    for ((screen, name), old_file) in before.iter().filter(|((screen, _), _)| screen == key) {
        let Some(new_file) = after.get(&(screen.clone(), name.clone())) else {
            continue;
        };
        let (Some(Ok(old)), Some(Ok(new))) = (read(&before_dir.join(old_file)), read(&after_dir.join(new_file))) else {
            continue;
        };
        if old.at_ms != new.at_ms || old.at_ms.len() > MAX_MOMENTS {
            continue;
        }
        let label = if name.is_empty() {
            "by itself".to_owned()
        } else {
            format!("after {name}")
        };
        tape_curves(&label, &old, &new, &mut out);
    }
    out.truncate(MAX_CURVES);
    out
}

fn tape_curves(label: &str, before: &Tape, after: &Tape, out: &mut Vec<MotionCurve>) {
    for old in &before.tracks {
        if let Some(new) = after.tracks.iter().find(|track| track.path == old.path) {
            track_curves(label, &before.at_ms, old, new, out);
        }
    }
}
