//! What a user cannot read or reach, outlined in the window while the debug overlay is on (`DesignLint`). The checks
//! read the whole frame and its pixels, so they run once the screen rests and now and then while it does not.

use std::time::Duration;

use web_time::Instant;
use zelazo_app::App;
use zelazo_layout::Rect;
use zelazo_scene::Command;
use zelazo_test::{DesignFor, DesignRules, HarnessError, LintGroup, Selector};

use super::Session;
use crate::overlay::{fault, outline};

/// How long after the last frame a screen is at rest: most transitions end within it.
const REST: Duration = Duration::from_millis(300);
/// How often a screen that never rests is looked at.
const RESTLESS: Duration = Duration::from_secs(2);
/// More outlines than this hide the screen they are about.
const MAX_MARKS: usize = 48;
/// Findings told in words on the panel.
const TOLD: usize = 4;

#[derive(Default)]
pub(crate) struct Faults {
    /// The frame they were found in (`frames_rendered`).
    frame: Option<usize>,
    looked: Option<Instant>,
    /// The last frame seen here and when it was new.
    newest: Option<(usize, Instant)>,
    marks: Vec<(Rect, Option<&'static str>)>,
    lines: Vec<String>,
}

impl<A: App> Session<A> {
    /// When the screen is to be looked at; `None` while the overlay is off or what it shows is of this frame.
    pub(crate) fn faults_due(&mut self, now: Instant) -> Option<Instant> {
        if !self.debug_overlay {
            return None;
        }
        let frame = self.harness().frames_rendered();
        if self.faults.frame == Some(frame) {
            return None;
        }
        let since = match self.faults.newest {
            Some((seen, since)) if seen == frame => since,
            _ => {
                self.faults.newest = Some((frame, now));
                now
            }
        };
        let rested = since + REST;
        Some(
            self.faults
                .looked
                .map_or(rested, |looked| rested.min((looked + RESTLESS).max(now))),
        )
    }

    /// Looks at the screen as it is; returns whether the overlay has something else to show now.
    pub fn look_for_faults(&mut self, now: Instant) -> Result<bool, HarnessError> {
        let rules = if cfg!(target_os = "android") {
            DesignFor::Phone
        } else {
            DesignFor::Desktop
        };
        let harness = self.harness_mut();
        let groups = LintGroup::of(harness.design_lints(&DesignRules::from(rules))?);
        let mut marks = Vec::new();
        for group in &groups {
            let keys = std::iter::once(group.lint.key()).chain(group.also.iter().map(String::as_str));
            for (index, key) in keys.enumerate() {
                if marks.len() < MAX_MARKS
                    && let Ok(rect) = harness.rect(Selector::key(key))
                {
                    marks.push((rect, (index == 0).then(|| group.lint.label())));
                }
            }
        }
        let mut lines: Vec<String> = groups.iter().take(TOLD).map(|group| group.lint.to_string()).collect();
        if groups.len() > TOLD {
            lines.push(format!("{} more: ask `lints`", groups.len() - TOLD));
        }
        let changed = marks != self.faults.marks || lines != self.faults.lines;
        self.faults = Faults {
            frame: Some(self.harness().frames_rendered()),
            looked: Some(now),
            newest: self.faults.newest,
            marks,
            lines,
        };
        Ok(changed)
    }

    /// The findings in words, for the panel.
    pub(super) fn fault_lines(&self) -> &[String] {
        &self.faults.lines
    }

    pub(super) fn fault_marks(&self) -> Vec<Command> {
        let Some(typography) = self.overlay_type().filter(|_| !self.faults.marks.is_empty()) else {
            return Vec::new();
        };
        let (window, engine) = (self.layout_size(), self.harness().text_engine());
        let marks = self.faults.marks.iter().enumerate();
        marks
            .flat_map(|(index, (rect, label))| {
                let mark = fault(index, *rect, label.map(str::to_owned), window);
                outline(mark, window, &typography, &engine)
            })
            .collect()
    }
}
