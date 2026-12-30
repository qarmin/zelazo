//! A whole run of a window written down: every message with what `update` took for it, and every frame with what it was
//! drawn for, one JSON line each, so that a stutter somebody saw once can be explained afterwards. It keeps the same
//! numbers as the slow frames (`SlowFrame`) and measures nothing of its own.

use std::{collections::BTreeMap, fmt, io::BufRead};

use serde::{Deserialize, Serialize};
use zelazo_app::{Source, UpdateRecord};
use zelazo_ir::WindowId;

use super::{FrameEnd, SlowFrame};
use crate::{FrameCauses, RenderPath};

pub const SESSION_FORMAT: u32 = 1;
/// The slowest frames and messages a summary shows.
const SLOWEST: usize = 10;
/// The kinds of messages and causes of frames it shows.
const NAMED: usize = 12;
/// A message `update` took less for is not worth a line of its own.
const LONG_US: u64 = 1000;
const MICROS_PER_MS: f64 = 1000.0;
const MS_PER_S: f64 = 1000.0;

/// One line of the file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionLine {
    /// Milliseconds since the file was begun, by the wall and not by the application's clock, which a test may stop.
    pub at_ms: u64,
    /// Which of the application's windows; a message belongs to none and says the main one.
    #[serde(default, skip_serializing_if = "is_main")]
    pub window: WindowId,
    pub what: SessionEvent,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "what serde asks for")]
fn is_main(window: &WindowId) -> bool {
    *window == WindowId::MAIN
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SessionEvent {
    Start(SessionStart),
    /// What draws the frames from here on, and how large.
    Window(SessionWindow),
    /// A message `update` took.
    Update(SessionUpdate),
    /// A frame within the budget.
    Frame(SessionFrame),
    /// A frame that took longer, with everything known of it.
    Slow(Box<SlowFrame>),
    /// The window closed or nobody wanted more; missing where the process was killed.
    End,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionStart {
    pub format: u32,
    pub title: String,
    /// Seconds since 1970, to find the place in other logs.
    pub epoch_s: u64,
    pub debug_build: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionWindow {
    pub renderer: RenderPath,
    pub backend: String,
    pub width: u32,
    pub height: u32,
    /// What a frame may take before it is slow.
    pub budget_us: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionUpdate {
    /// The variant without what it carries: `Editor.Typed`.
    pub message: String,
    /// The start of the whole message as `Debug` shows it.
    pub shown: String,
    pub source: Source,
    pub us: u64,
}

impl From<UpdateRecord> for SessionUpdate {
    fn from(record: UpdateRecord) -> Self {
        Self {
            message: record.message,
            shown: record.shown,
            source: record.source,
            us: record.us,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionFrame {
    pub end: FrameEnd,
    pub held_us: u64,
    pub causes: FrameCauses,
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("line {line}: {error}")]
    Read { line: usize, error: std::io::Error },
    #[error("line {line} is not of a session: {error}")]
    Line { line: usize, error: serde_json::Error },
    #[error("the session has format {found}, this version reads {SESSION_FORMAT}")]
    Format { found: u32 },
    #[error("there is no session in the file")]
    Empty,
}

#[derive(Clone, Copy, Debug, Default)]
struct Cost {
    count: u64,
    total_us: u64,
    longest_us: u64,
}

/// The frames drawn for one kind of cause.
#[derive(Clone, Copy, Debug, Default)]
struct Cause {
    frames: u64,
    unchanged: u64,
}

/// What a person reads of a session first; made line by line, so the file can be longer than the memory.
#[derive(Clone, Debug, Default)]
pub struct SessionSummary {
    start: Option<SessionStart>,
    /// As each was last.
    windows: BTreeMap<WindowId, SessionWindow>,
    last_ms: u64,
    ended: bool,
    frames: u64,
    slow: u64,
    unchanged: u64,
    slowest: Vec<(u64, SlowFrame)>,
    messages: BTreeMap<String, Cost>,
    longest: Vec<(u64, SessionUpdate)>,
    causes: BTreeMap<String, Cause>,
}

/// Puts `new` in its place among the `SLOWEST` with the largest `size`.
fn keep_largest<T>(kept: &mut Vec<(u64, T)>, at_ms: u64, new: T, size: impl Fn(&T) -> u64) {
    let place = kept.partition_point(|(_, known)| size(known) >= size(&new));
    if place < SLOWEST {
        kept.insert(place, (at_ms, new));
        kept.truncate(SLOWEST);
    }
}

impl SessionSummary {
    /// Reads a session, also one that was cut off: a last line written in part is left out.
    pub fn read(lines: impl BufRead) -> Result<Self, SessionError> {
        let mut summary = Self::default();
        let mut broken = None;
        for (index, text) in lines.lines().enumerate() {
            let line = index + 1;
            if let Some(error) = broken.take() {
                return Err(error);
            }
            let text = text.map_err(|error| SessionError::Read { line, error })?;
            match serde_json::from_str::<SessionLine>(&text) {
                Ok(read) => summary.add(&read),
                Err(error) => broken = Some(SessionError::Line { line, error }),
            }
            if let Some(start) = summary.start.as_ref().filter(|start| start.format != SESSION_FORMAT) {
                return Err(SessionError::Format { found: start.format });
            }
        }
        match (&summary.start, broken) {
            (Some(_), _) => Ok(summary),
            (None, Some(error)) => Err(error),
            (None, None) => Err(SessionError::Empty),
        }
    }

    pub fn add(&mut self, line: &SessionLine) {
        self.last_ms = self.last_ms.max(line.at_ms);
        match &line.what {
            SessionEvent::Start(start) => self.start = Some(start.clone()),
            SessionEvent::Window(window) => drop(self.windows.insert(line.window, window.clone())),
            SessionEvent::End => self.ended = true,
            SessionEvent::Update(update) => {
                let cost = self.messages.entry(update.message.clone()).or_default();
                cost.count += 1;
                cost.total_us = cost.total_us.saturating_add(update.us);
                cost.longest_us = cost.longest_us.max(update.us);
                keep_largest(&mut self.longest, line.at_ms, update.clone(), |update| update.us);
            }
            SessionEvent::Frame(frame) => self.count(frame.end, &frame.causes),
            SessionEvent::Slow(frame) => {
                self.count(frame.end, &frame.causes);
                self.slow += 1;
                keep_largest(&mut self.slowest, line.at_ms, (**frame).clone(), SlowFrame::held_us);
            }
        }
    }

    fn count(&mut self, end: FrameEnd, causes: &FrameCauses) {
        self.frames += 1;
        let unchanged = u64::from(end == FrameEnd::Unchanged);
        self.unchanged += unchanged;
        for kind in causes.kinds() {
            let cause = self.causes.entry(kind).or_default();
            cause.frames += 1;
            cause.unchanged += unchanged;
        }
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Frames over the budget.
    pub fn slow_frames(&self) -> u64 {
        self.slow
    }

    /// How many messages of this name `update` took.
    pub fn messages(&self, name: &str) -> u64 {
        self.messages.get(name).map_or(0, |cost| cost.count)
    }

    /// The slowest frames, slowest first, each with its time in milliseconds since the start.
    pub fn slowest(&self) -> &[(u64, SlowFrame)] {
        &self.slowest
    }
}

fn ms(micros: u64) -> f64 {
    micros as f64 / MICROS_PER_MS
}

fn seconds(at_ms: u64) -> f64 {
    at_ms as f64 / MS_PER_S
}

impl fmt::Display for SessionSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(start) = &self.start {
            let build = if start.debug_build { "debug" } else { "release" };
            write!(f, "{:?}, {build} build, ", start.title)?;
        }
        let cut_off = if self.ended { "" } else { ", cut off there" };
        writeln!(f, "{:.1} s{cut_off}", seconds(self.last_ms))?;
        for window in self.windows.values() {
            writeln!(
                f,
                "window {}x{}, drawn by {} ({}), {:.1} ms for a frame",
                window.width,
                window.height,
                window.renderer,
                window.backend,
                ms(window.budget_us)
            )?;
        }
        writeln!(
            f,
            "{} frames, {} over their time, {} changed nothing on the screen",
            self.frames, self.slow, self.unchanged
        )?;
        if !self.slowest.is_empty() {
            writeln!(f, "\nslowest frames, by the second they were done")?;
        }
        for (at_ms, frame) in &self.slowest {
            writeln!(f, "{:>9.3}  {}", seconds(*at_ms), frame.message)?;
        }
        let mut hints: Vec<&str> = Vec::new();
        for (_, frame) in &self.slowest {
            if !hints.contains(&frame.hint.as_str()) {
                hints.push(&frame.hint);
                writeln!(f, "           {}: {}", frame.blame, frame.hint)?;
            }
        }
        if !self.messages.is_empty() {
            writeln!(f, "\nmessages, by the time `update` took for all of a kind")?;
            let mut kinds: Vec<_> = self.messages.iter().collect();
            kinds.sort_by_key(|(_, cost)| std::cmp::Reverse(cost.total_us));
            for (name, cost) in kinds.iter().take(NAMED) {
                writeln!(
                    f,
                    "{:>9.1} ms  {name}, {} times, the longest {:.1} ms",
                    ms(cost.total_us),
                    cost.count,
                    ms(cost.longest_us)
                )?;
            }
        }
        let long: Vec<_> = self.longest.iter().filter(|(_, update)| update.us >= LONG_US).collect();
        if !long.is_empty() {
            writeln!(f, "\nmessages that took longest, by the second they came")?;
        }
        for (at_ms, update) in long {
            let (took, SessionUpdate { shown, source, .. }) = (ms(update.us), update);
            writeln!(f, "{:>9.3}  {took:.1} ms  {shown} ({source})", seconds(*at_ms))?;
        }
        if !self.causes.is_empty() {
            writeln!(f, "\nframes, by what they were drawn for")?;
        }
        let mut causes: Vec<_> = self.causes.iter().collect();
        causes.sort_by_key(|(_, cause)| std::cmp::Reverse(cause.frames));
        for (kind, cause) in causes.iter().take(NAMED) {
            write!(f, "{:>9}  {kind}", cause.frames)?;
            match cause.unchanged {
                0 => writeln!(f)?,
                unchanged => writeln!(f, ", {unchanged} of them for nothing on the screen")?,
            }
        }
        Ok(())
    }
}
