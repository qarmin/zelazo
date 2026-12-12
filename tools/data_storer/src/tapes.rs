//! What the moving parts of a screen do over time, sent next to its image as `<screen>.tape.json` (what the screen
//! does by itself) and `<screen>.<name>.tape.json` (after an input), and how an animation changed between two of
//! them in words: when a node moves, where it starts and ends, and how far its curve strays between.
use std::collections::BTreeMap;
use std::path::Path;
use std::{fmt, fs};

mod curves;

pub use curves::{MAX_CURVES, MAX_MOMENTS, MotionCurve, curves_of};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

pub const TAPE_SUFFIX: &str = ".tape.json";
/// Format 2 added `turn` to a look; format 1 is still read.
const TAPE_FORMATS: std::ops::RangeInclusive<u32> = 1..=2;
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_MOTION: usize = 30;
/// Pixels a drawn edge may move and levels (of 255) a color channel may move and still be the same animation.
const SAME_PX: f32 = 0.5;
const SAME_LEVELS: u8 = 2;
const SAME_DEGREES: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Color([u8; 4]);

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let invalid = || D::Error::custom(format!("{text:?} is not a color, expected #rrggbb or #rrggbbaa"));
        let hex = text
            .strip_prefix('#')
            .filter(|hex| matches!(hex.len(), 6 | 8))
            .ok_or_else(invalid)?;
        let mut channels = [255; 4];
        for (channel, at) in channels.iter_mut().zip((0..hex.len()).step_by(2)) {
            let pair = hex.get(at..at + 2).ok_or_else(invalid)?;
            *channel = u8::from_str_radix(pair, 16).map_err(|_| invalid())?;
        }
        Ok(Self(channels))
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b, a] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")?;
        if a != 255 {
            write!(f, "{a:02x}")?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Look {
    drawn: Option<[f32; 4]>,
    fill: Option<Color>,
    border: Option<Color>,
    ink: Option<Color>,
    #[serde(default)]
    turn: Option<f32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Track {
    path: String,
    node: String,
    rest: Option<Look>,
    looks: Vec<Option<Look>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tape {
    format: u32,
    at_ms: Vec<u64>,
    #[serde(default)]
    animating: Vec<bool>,
    tracks: Vec<Track>,
}

pub fn parse(bytes: &[u8]) -> Result<Tape, String> {
    let tape: Tape = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    if !TAPE_FORMATS.contains(&tape.format) {
        return Err(format!(
            "format {} is not known, expected {} to {}",
            tape.format,
            TAPE_FORMATS.start(),
            TAPE_FORMATS.end()
        ));
    }
    if let Some(track) = tape.tracks.iter().find(|track| track.looks.len() != tape.at_ms.len()) {
        return Err(format!(
            "{} has {} looks for {} moments",
            track.path,
            track.looks.len(),
            tape.at_ms.len()
        ));
    }
    if !tape.animating.is_empty() && tape.animating.len() != tape.at_ms.len() {
        return Err(format!(
            "{} animating flags for {} moments",
            tape.animating.len(),
            tape.at_ms.len()
        ));
    }
    Ok(tape)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Channel {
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
    const ALL: [Self; 9] = [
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

    const fn name(self) -> &'static str {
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
        let Some(look) = look else {
            return (channel == Channel::Shown).then_some(Self::Shown(false));
        };
        let edge = |index: usize| look.drawn.and_then(|drawn| drawn.get(index).copied()).map(Self::Px);
        match channel {
            Channel::Shown => Some(Self::Shown(true)),
            Channel::X => edge(0),
            Channel::Y => edge(1),
            Channel::Width => edge(2),
            Channel::Height => edge(3),
            Channel::Fill => Some(Self::Color(look.fill)),
            Channel::Border => Some(Self::Color(look.border)),
            Channel::Ink => Some(Self::Color(look.ink)),
            Channel::Turn => look.turn.map(Self::Degrees),
        }
    }

    /// How far apart, in pixels or levels; `None` within the tolerance.
    fn beyond(self, other: Self) -> Option<f32> {
        match (self, other) {
            (Self::Shown(a), Self::Shown(b)) => (a != b).then_some(1.0),
            (Self::Px(a), Self::Px(b)) => Some((a - b).abs()).filter(|off| *off > SAME_PX),
            (Self::Degrees(a), Self::Degrees(b)) => {
                let off = (a - b).rem_euclid(360.0);
                Some(off.min(360.0 - off)).filter(|off| *off > SAME_DEGREES)
            }
            (Self::Color(a), Self::Color(b)) => {
                let off = match (a, b) {
                    (Some(Color(a)), Some(Color(b))) => a.iter().zip(b).map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0),
                    (None, None) => 0,
                    _ => u8::MAX,
                };
                (off > SAME_LEVELS).then_some(f32::from(off))
            }
            _ => Some(f32::MAX),
        }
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

impl Track {
    /// The first moment the node looks other than at rest and the last moment it changed, as indices.
    fn span(&self) -> Option<(usize, usize)> {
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

impl Tape {
    fn span_ms(&self, track: &Track) -> Option<[u64; 2]> {
        let (start, end) = track.span()?;
        Some([*self.at_ms.get(start)?, *self.at_ms.get(end)?])
    }

    fn settled_ms(&self) -> Option<u64> {
        self.tracks
            .iter()
            .filter_map(|track| self.span_ms(track))
            .map(|[_, end]| end)
            .max()
    }
}

fn ms([from, to]: [u64; 2]) -> String {
    if from == to {
        format!("at {from} ms in one step")
    } else {
        format!("{from}-{to} ms")
    }
}

/// What differs for one node moving in both tapes, as sentences without the node's name.
fn track_changes(tape: &Tape, before: &Track, after: &Track, out: &mut Vec<String>) {
    let (Some(old), Some(new)) = (tape.span_ms(before), tape.span_ms(after)) else {
        return;
    };
    let timing_same = old == new;
    if !timing_same {
        out.push(format!("moves {} instead of {}", ms(new), ms(old)));
    }
    let last = |track: &Track| track.looks.last().copied().flatten();
    for channel in Channel::ALL {
        let differs = |a: Option<Look>, b: Option<Look>| match (Value::of(a, channel), Value::of(b, channel)) {
            (Some(a), Some(b)) => a.beyond(b).map(|off| (off, a, b)),
            _ => None,
        };
        let name = channel.name();
        let starts = differs(before.rest, after.rest).map(|(_, a, b)| format!("starts with {name} {b} instead of {a}"));
        let ends = differs(last(before), last(after)).map(|(_, a, b)| format!("ends with {name} {b} instead of {a}"));
        let said = starts.is_some() || ends.is_some();
        out.extend(starts.into_iter().chain(ends));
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
            out.push(format!("{name} at {at_ms} ms is {b} instead of {a}"));
        }
    }
}

/// What differs in `after`, a tape of the same animation from another revision, one sentence per change; three or
/// more nodes with the same change are one sentence.
pub fn changes(before: &Tape, after: &Tape) -> Vec<String> {
    if before.at_ms != after.at_ms {
        let last = |tape: &Tape| tape.at_ms.last().copied().unwrap_or(0);
        return vec![format!(
            "the tapes were taken at other moments ({} of them up to {} ms, then {} up to {} ms)",
            before.at_ms.len(),
            last(before),
            after.at_ms.len(),
            last(after)
        )];
    }
    let mut out = Vec::new();
    match (before.settled_ms(), after.settled_ms()) {
        (Some(old), Some(new)) if old != new => out.push(format!("the screen settles at {new} ms instead of {old} ms")),
        (Some(old), None) => out.push(format!("nothing moves any more (it settled at {old} ms)")),
        (None, Some(new)) => out.push(format!("something moves now, until {new} ms")),
        _ => {}
    }
    let mut paired: BTreeMap<&str, (Option<&Track>, Option<&Track>)> = BTreeMap::new();
    for track in &before.tracks {
        paired.entry(&track.path).or_default().0 = Some(track);
    }
    for track in &after.tracks {
        paired.entry(&track.path).or_default().1 = Some(track);
    }
    let mut groups: Vec<(String, Vec<&str>)> = Vec::new();
    for pair in paired.into_values() {
        let mut said = Vec::new();
        let node = match pair {
            (Some(old), Some(new)) => {
                track_changes(before, old, new, &mut said);
                &new.node
            }
            (Some(old), None) => {
                said.extend(
                    before
                        .span_ms(old)
                        .map(|span| format!("no longer animates (it moved {})", ms(span))),
                );
                &old.node
            }
            (None, Some(new)) => {
                said.extend(after.span_ms(new).map(|span| format!("animates now, {}", ms(span))));
                &new.node
            }
            (None, None) => continue,
        };
        for predicate in said {
            match groups.iter_mut().find(|(known, _)| *known == predicate) {
                Some((_, nodes)) => nodes.push(node),
                None => groups.push((predicate, vec![node])),
            }
        }
    }
    for (predicate, nodes) in groups {
        match nodes.as_slice() {
            [first, _, _, ..] => out.push(format!("{first} and {} more nodes {predicate}", nodes.len() - 1)),
            _ => out.extend(nodes.iter().map(|node| format!("{node} {predicate}"))),
        }
    }
    out
}

fn read(path: &Path) -> Option<Result<Tape, String>> {
    let size = fs::metadata(path).ok()?.len();
    if size > MAX_FILE_BYTES {
        return Some(Err(format!("larger than {MAX_FILE_BYTES} bytes")));
    }
    Some(
        fs::read(path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| parse(&bytes)),
    )
}

/// The tapes beside the screens of a snapshot, by the screen they belong to and their name (empty for what the
/// screen does by itself): `home/a.switch.tape.json` is the tape `switch` of the screen `home/a`, the longest screen
/// name the file starts with. A tape no screen claims is left out.
pub fn tapes_of<'a>(files_dir: &Path, screens: impl Iterator<Item = &'a String>) -> BTreeMap<(String, String), String> {
    let screens: Vec<&String> = screens.collect();
    let mut found = BTreeMap::new();
    let mut pending = vec![files_dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(path);
                continue;
            }
            let Some(relative) = path.strip_prefix(files_dir).ok().and_then(Path::to_str) else {
                continue;
            };
            let Some(stem) = relative.strip_suffix(TAPE_SUFFIX) else {
                continue;
            };
            let owner = screens
                .iter()
                .filter_map(|screen| {
                    let name = stem.strip_prefix(screen.as_str())?;
                    let name = if name.is_empty() { "" } else { name.strip_prefix('.')? };
                    Some((screen.len(), (*screen).clone(), name.to_owned()))
                })
                .max();
            if let Some((_, screen, name)) = owner {
                found.insert((screen, name), relative.to_owned());
            }
        }
    }
    found
}

/// What changed in the animations of the screen `key` between two snapshots, one sentence each, the tape named in
/// front (`by itself:`, `after switch:`), the first `MAX_MOTION` of them.
pub fn motion_of(
    before_dir: &Path,
    after_dir: &Path,
    key: &str,
    before: &BTreeMap<(String, String), String>,
    after: &BTreeMap<(String, String), String>,
) -> Vec<String> {
    let mut out = Vec::new();
    let names = before.keys().chain(after.keys()).filter(|(screen, _)| screen == key);
    let mut seen = Vec::new();
    for (_, name) in names {
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        let label = if name.is_empty() {
            "by itself".to_owned()
        } else {
            format!("after {name}")
        };
        let file = |side: &BTreeMap<(String, String), String>, dir: &Path| {
            side.get(&(key.to_owned(), name.clone()))
                .and_then(|relative| read(&dir.join(relative)))
        };
        let said = match (file(before, before_dir), file(after, after_dir)) {
            (Some(Ok(old)), Some(Ok(new))) => changes(&old, &new),
            (Some(Err(error)), _) | (_, Some(Err(error))) => vec![format!("the tape is not valid: {error}")],
            (Some(Ok(_)), None) => vec!["no tape any more".to_owned()],
            (None, Some(Ok(_))) => vec!["a new tape".to_owned()],
            (None, None) => Vec::new(),
        };
        out.extend(said.into_iter().map(|sentence| format!("{label}: {sentence}")));
    }
    if out.len() > MAX_MOTION {
        let more = out.len() - MAX_MOTION;
        out.truncate(MAX_MOTION);
        out.push(format!("{more} more changes of the motion"));
    }
    out
}

#[cfg(test)]
#[path = "tapes_tests.rs"]
mod tests;
