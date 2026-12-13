//! Two tapes of the same animation compared node by node: when it moves, where it starts and ends, and how far its
//! curve strays between, each beyond a tolerance, said in sentences.

use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};
use zelazo_theme::Color;

use crate::tape::{Look, Tape, Track};

/// How far two tapes may differ and still count as the same animation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tolerance {
    /// Pixels a drawn edge may move.
    pub px: f32,
    /// Levels (of 255) any channel of a color may move, alpha included.
    pub levels: u8,
    /// Milliseconds the start or the end of a motion may move.
    pub ms: u64,
    /// Degrees a spinning line may be turned by otherwise.
    pub degrees: f32,
}

impl Default for Tolerance {
    fn default() -> Self {
        Self {
            px: 0.5,
            levels: 2,
            ms: 0,
            degrees: 0.5,
        }
    }
}

/// One part of a [`Look`] that a curve is drawn for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Shown,
    X,
    Y,
    Width,
    Height,
    Fill,
    Border,
    Ink,
    Turn,
}

impl Channel {
    pub const ALL: [Self; 9] = [
        Self::Shown,
        Self::X,
        Self::Y,
        Self::Width,
        Self::Height,
        Self::Fill,
        Self::Border,
        Self::Ink,
        Self::Turn,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shown => "shown",
            Self::X => "x",
            Self::Y => "y",
            Self::Width => "width",
            Self::Height => "height",
            Self::Fill => "fill",
            Self::Border => "border",
            Self::Ink => "ink",
            Self::Turn => "turn",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
    Shown(bool),
    Px(f32),
    Color(Option<Color>),
    Degrees(f32),
}

impl Value {
    fn of(look: Option<Look>, channel: Channel) -> Option<Self> {
        if channel == Channel::Shown {
            return Some(Self::Shown(look.is_some()));
        }
        let look = look?;
        let edge = |pick: fn([f32; 4]) -> f32| look.drawn.map(|drawn| Self::Px(pick(drawn)));
        match channel {
            Channel::Shown => None,
            Channel::X => edge(|[x, ..]| x),
            Channel::Y => edge(|[_, y, ..]| y),
            Channel::Width => edge(|[.., width, _]| width),
            Channel::Height => edge(|[.., height]| height),
            Channel::Fill => Some(Self::Color(look.fill)),
            Channel::Border => Some(Self::Color(look.border)),
            Channel::Ink => Some(Self::Color(look.ink)),
            Channel::Turn => look.turn.map(Self::Degrees),
        }
    }

    /// How far apart, in the unit the tolerance gives for it; `None` within the tolerance.
    fn beyond(self, other: Self, tolerance: Tolerance) -> Option<f32> {
        let off = match (self, other) {
            (Self::Shown(a), Self::Shown(b)) => return (a != b).then_some(1.0),
            (Self::Px(a), Self::Px(b)) => {
                let off = (a - b).abs();
                return (off > tolerance.px).then_some(off);
            }
            (Self::Degrees(a), Self::Degrees(b)) => {
                let off = (a - b).rem_euclid(360.0);
                let off = off.min(360.0 - off);
                return (off > tolerance.degrees).then_some(off);
            }
            (Self::Color(Some(a)), Self::Color(Some(b))) => [
                a.r.abs_diff(b.r),
                a.g.abs_diff(b.g),
                a.b.abs_diff(b.b),
                a.a.abs_diff(b.a),
            ]
            .into_iter()
            .max()
            .unwrap_or(0),
            (Self::Color(None), Self::Color(None)) => 0,
            _ => u8::MAX,
        };
        (off > tolerance.levels).then_some(f32::from(off))
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shown(true) => f.write_str("drawn"),
            Self::Shown(false) => f.write_str("not drawn"),
            Self::Px(px) => write!(f, "{px} px"),
            Self::Color(Some(color)) => write!(f, "{color}"),
            Self::Color(None) => f.write_str("none"),
            Self::Degrees(degrees) => write!(f, "{degrees} deg"),
        }
    }
}

/// One way an animation differs between two tapes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TapeChange {
    /// The tapes were taken at other moments, so nothing else is compared.
    Moments { before: Vec<u64>, after: Vec<u64> },
    /// The last moment anything changed; `None` when nothing moved.
    Settles { before: Option<u64>, after: Option<u64> },
    /// The node moves only in the second tape, from the first to the last moment of `span`.
    Started { node: String, path: String, span: [u64; 2] },
    /// The node moves only in the first tape.
    Stopped { node: String, path: String, span: [u64; 2] },
    /// The node moves over another stretch of time.
    Timing {
        node: String,
        path: String,
        before: [u64; 2],
        after: [u64; 2],
    },
    /// It starts from another value.
    Starts {
        node: String,
        path: String,
        channel: Channel,
        before: String,
        after: String,
    },
    /// It comes to rest at another value.
    Ends {
        node: String,
        path: String,
        channel: Channel,
        before: String,
        after: String,
    },
    /// Same start, end and timing, another way between: the moment it strays furthest.
    Curve {
        node: String,
        path: String,
        channel: Channel,
        at_ms: u64,
        before: String,
        after: String,
    },
}

impl TapeChange {
    fn node(&self) -> Option<&str> {
        match self {
            Self::Moments { .. } | Self::Settles { .. } => None,
            Self::Started { node, .. }
            | Self::Stopped { node, .. }
            | Self::Timing { node, .. }
            | Self::Starts { node, .. }
            | Self::Ends { node, .. }
            | Self::Curve { node, .. } => Some(node),
        }
    }

    /// The sentence without the node it is about: changes that say the same of many nodes fold into one.
    fn predicate(&self) -> String {
        let ms = |[from, to]: [u64; 2]| {
            if from == to {
                format!("at {from} ms in one step")
            } else {
                format!("{from}-{to} ms")
            }
        };
        match self {
            Self::Moments { before, after } => format!(
                "the tapes were taken at other moments ({} of them up to {} ms, then {} up to {} ms)",
                before.len(),
                before.last().copied().unwrap_or(0),
                after.len(),
                after.last().copied().unwrap_or(0)
            ),
            Self::Settles { before, after } => match (before, after) {
                (Some(before), Some(after)) => format!("the screen settles at {after} ms instead of {before} ms"),
                (Some(before), None) => format!("nothing moves any more (it settled at {before} ms)"),
                (None, Some(after)) => format!("something moves now, until {after} ms"),
                (None, None) => "nothing moves".to_owned(),
            },
            Self::Started { span, .. } => format!("animates now, {}", ms(*span)),
            Self::Stopped { span, .. } => format!("no longer animates (it moved {})", ms(*span)),
            Self::Timing { before, after, .. } => format!("moves {} instead of {}", ms(*after), ms(*before)),
            Self::Starts {
                channel, before, after, ..
            } => format!("starts with {} {after} instead of {before}", channel.as_str()),
            Self::Ends {
                channel, before, after, ..
            } => format!("ends with {} {after} instead of {before}", channel.as_str()),
            Self::Curve {
                channel,
                at_ms,
                before,
                after,
                ..
            } => format!("{} at {at_ms} ms is {after} instead of {before}", channel.as_str()),
        }
    }
}

impl fmt::Display for TapeChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.node() {
            Some(node) => write!(f, "{node} {}", self.predicate()),
            None => f.write_str(&self.predicate()),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TapeDiff {
    pub changes: Vec<TapeChange>,
}

impl TapeDiff {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// One sentence per change; three or more nodes with the same change are one sentence.
    pub fn lines(&self) -> Vec<String> {
        let mut groups: Vec<(String, Vec<&str>)> = Vec::new();
        let mut lone = Vec::new();
        for change in &self.changes {
            let Some(node) = change.node() else {
                lone.push(change.to_string());
                continue;
            };
            let predicate = change.predicate();
            match groups.iter_mut().find(|(said, _)| *said == predicate) {
                Some((_, nodes)) => nodes.push(node),
                None => groups.push((predicate, vec![node])),
            }
        }
        lone.extend(
            groups
                .into_iter()
                .flat_map(|(predicate, nodes)| match nodes.as_slice() {
                    [first, _, _, ..] => vec![format!("{first} and {} more nodes {predicate}", nodes.len() - 1)],
                    _ => nodes.iter().map(|node| format!("{node} {predicate}")).collect(),
                }),
        );
        lone
    }
}

impl fmt::Display for TapeDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("no differences");
        }
        f.write_str(&self.lines().join("\n"))
    }
}

fn span_ms(tape: &Tape, track: &Track) -> Option<[u64; 2]> {
    let (start, end) = track.span()?;
    Some([*tape.at_ms.get(start)?, *tape.at_ms.get(end)?])
}

fn compare_track(tape: &Tape, before: &Track, after: &Track, tolerance: Tolerance, changes: &mut Vec<TapeChange>) {
    let (node, path) = (after.node.clone(), after.path.clone());
    let (Some(old), Some(new)) = (span_ms(tape, before), span_ms(tape, after)) else {
        return;
    };
    let timing_same = old[0].abs_diff(new[0]) <= tolerance.ms && old[1].abs_diff(new[1]) <= tolerance.ms;
    if !timing_same {
        changes.push(TapeChange::Timing {
            node: node.clone(),
            path: path.clone(),
            before: old,
            after: new,
        });
    }
    for channel in Channel::ALL {
        let differs = |a: Option<Look>, b: Option<Look>| match (Value::of(a, channel), Value::of(b, channel)) {
            (Some(a), Some(b)) => a.beyond(b, tolerance).map(|off| (off, a, b)),
            _ => None,
        };
        let ends = |track: &Track| track.looks.last().copied().flatten();
        let starts = differs(before.rest, after.rest).map(|(_, a, b)| TapeChange::Starts {
            node: node.clone(),
            path: path.clone(),
            channel,
            before: a.to_string(),
            after: b.to_string(),
        });
        let ends = differs(ends(before), ends(after)).map(|(_, a, b)| TapeChange::Ends {
            node: node.clone(),
            path: path.clone(),
            channel,
            before: a.to_string(),
            after: b.to_string(),
        });
        let said = starts.is_some() || ends.is_some();
        changes.extend(starts.into_iter().chain(ends));
        if said || !timing_same {
            continue;
        }
        let worst = before
            .looks
            .iter()
            .zip(&after.looks)
            .zip(&tape.at_ms)
            .filter_map(|((a, b), at_ms)| differs(*a, *b).map(|found| (found, *at_ms)))
            .max_by(|((one, ..), _), ((other, ..), _)| one.total_cmp(other));
        if let Some(((_, a, b), at_ms)) = worst {
            changes.push(TapeChange::Curve {
                node: node.clone(),
                path: path.clone(),
                channel,
                at_ms,
                before: a.to_string(),
                after: b.to_string(),
            });
        }
    }
}

impl Tape {
    /// What differs in `after`, a tape of the same animation from another run, beyond `tolerance`.
    pub fn compare(&self, after: &Self, tolerance: Tolerance) -> TapeDiff {
        if self.at_ms != after.at_ms {
            return TapeDiff {
                changes: vec![TapeChange::Moments {
                    before: self.at_ms.clone(),
                    after: after.at_ms.clone(),
                }],
            };
        }
        let mut changes = Vec::new();
        let (old, new) = (self.settled_ms(), after.settled_ms());
        let settles_same = match (old, new) {
            (Some(a), Some(b)) => a.abs_diff(b) <= tolerance.ms,
            (a, b) => a == b,
        };
        if !settles_same {
            changes.push(TapeChange::Settles {
                before: old,
                after: new,
            });
        }
        let mut paired: BTreeMap<&str, (Option<&Track>, Option<&Track>)> = BTreeMap::new();
        for track in &self.tracks {
            paired.entry(&track.path).or_default().0 = Some(track);
        }
        for track in &after.tracks {
            paired.entry(&track.path).or_default().1 = Some(track);
        }
        for pair in paired.into_values() {
            match pair {
                (Some(before), Some(after_track)) => {
                    compare_track(self, before, after_track, tolerance, &mut changes);
                }
                (Some(before), None) => changes.extend(span_ms(self, before).map(|span| TapeChange::Stopped {
                    node: before.node.clone(),
                    path: before.path.clone(),
                    span,
                })),
                (None, Some(after_track)) => {
                    changes.extend(span_ms(after, after_track).map(|span| TapeChange::Started {
                        node: after_track.node.clone(),
                        path: after_track.path.clone(),
                        span,
                    }));
                }
                (None, None) => {}
            }
        }
        TapeDiff { changes }
    }
}
