//! The recorder of a scenario that walks a whole application like a user and measures it (`docs/WORKFLOW.md`, "Perf
//! scenarios"): every step is timed with the stages of its frame into `steps.tsv`, and what is being done goes to
//! stderr and to `current.txt`, so a stall is found by reading the last line.

use std::{
    fmt::Display,
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use zelazo_app::{App, Key};

use crate::{FrameEnd, Harness};

mod patterns;

/// A step slower than this is reported as `SLOW` while the scenario runs.
pub const SLOW_STEP: Duration = Duration::from_millis(500);

/// The columns of `steps.tsv`, which `tools/perf/summary.py` reads.
pub const STEPS_HEADER: &str = "group\tphase\twall_us\tframes\tview_us\tlayout_us\tscene_us\traster_us\tok";

/// Names, in words, what a phase does: `("sort_apply", "SORTING the whole list")`.
pub type PhaseTexts = &'static [(&'static str, &'static str)];

pub struct StepRecorder {
    out: BufWriter<File>,
    current: PathBuf,
    started: Instant,
    group: String,
    failures: usize,
    descriptions: PhaseTexts,
    phase: String,
    steps: usize,
    total: Duration,
    slowest: Duration,
}

impl StepRecorder {
    /// Writes `steps.tsv` and `current.txt` into `dir`; a group is a part of the scenario that repeats the same
    /// phases (a tool, a screen), the phases are the kinds of step inside it.
    pub fn new(dir: &Path, descriptions: PhaseTexts) -> std::io::Result<Self> {
        fs::create_dir_all(dir)?;
        let mut out = BufWriter::new(File::create(dir.join("steps.tsv"))?);
        writeln!(out, "{STEPS_HEADER}")?;
        Ok(Self {
            out,
            current: dir.join("current.txt"),
            started: Instant::now(),
            group: String::new(),
            failures: 0,
            descriptions,
            phase: String::new(),
            steps: 0,
            total: Duration::ZERO,
            slowest: Duration::ZERO,
        })
    }

    /// Steps that failed (a selector that was not there, a frame that did not build).
    pub const fn failures(&self) -> usize {
        self.failures
    }

    #[expect(
        clippy::print_stderr,
        reason = "the progress of a scenario is read from the terminal"
    )]
    pub fn log(&self, text: &str) {
        eprintln!("[{:7.1}s] {text}", self.started.elapsed().as_secs_f32());
    }

    pub fn begin_group(&mut self, group: &str, note: &str) {
        self.end_phase();
        group.clone_into(&mut self.group);
        self.log(&format!("=== {group} {note} ==="));
    }

    /// Closes the last phase and flushes the file.
    pub fn finish(&mut self) {
        self.end_phase();
        drop(self.out.flush());
    }

    fn end_phase(&mut self) {
        if self.steps > 0 {
            self.log(&format!(
                "{}:   {}: {} steps, {} ms in total, slowest {} ms",
                self.group,
                self.phase,
                self.steps,
                self.total.as_millis(),
                self.slowest.as_millis()
            ));
        }
        self.phase.clear();
        (self.steps, self.total, self.slowest) = (0, Duration::ZERO, Duration::ZERO);
    }

    fn begin_phase(&mut self, phase: &str) {
        if phase == self.phase {
            return;
        }
        self.end_phase();
        phase.clone_into(&mut self.phase);
        let text = self
            .descriptions
            .iter()
            .find(|(name, _)| *name == phase)
            .map_or(phase, |(_, text)| *text);
        let line = format!("{}: {text} ...", self.group);
        self.log(&line);
        drop(fs::write(&self.current, format!("{line}\n")));
    }

    /// Runs `run`, builds the frame it caused and records the wall time of both with the stages of that frame.
    pub fn step<A: App, T, E: Display>(
        &mut self,
        h: &mut Harness<A>,
        phase: &str,
        run: impl FnOnce(&mut Harness<A>) -> Result<T, E>,
    ) {
        self.begin_phase(phase);
        let frames_before = h.frames_rendered();
        let started = Instant::now();
        let outcome = run(h);
        let frame = h.frame().map(|_| ());
        let wall = started.elapsed();
        let stages = h.stages();
        let ok = outcome.is_ok() && frame.is_ok();
        if let Err(error) = &outcome {
            self.log(&format!("{} / {phase}: {error}", self.group));
        }
        if wall > SLOW_STEP {
            self.log(&format!(
                "{}:   SLOW {phase}: one step took {} ms",
                self.group,
                wall.as_millis()
            ));
            if let Some(frame) = h.explain_frame(None, FrameEnd::Shown) {
                self.log(&format!("{}:   its last frame: {frame}", self.group));
            }
        }
        self.failures += usize::from(!ok);
        self.steps += 1;
        self.total += wall;
        self.slowest = self.slowest.max(wall);
        drop(writeln!(
            self.out,
            "{}\t{phase}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.group,
            wall.as_micros(),
            h.frames_rendered() - frames_before,
            stages.view_us,
            stages.layout_us,
            stages.scene_us,
            stages.raster_us,
            u8::from(ok),
        ));
        drop(self.out.flush());
    }

    pub fn click<A: App>(&mut self, h: &mut Harness<A>, phase: &str, key: &str) {
        self.step(h, phase, |h| h.click(key).map(|_| ()));
    }

    /// Clicks when the node is on screen; a control that a screen does not have is not a failure.
    pub fn click_if_present<A: App>(&mut self, h: &mut Harness<A>, phase: &str, key: &str) -> bool {
        let present = h.rect(key).is_ok();
        if present {
            self.click(h, phase, key);
        }
        present
    }

    pub fn send<A: App>(&mut self, h: &mut Harness<A>, phase: &str, msg: A::Msg) {
        self.step(h, phase, |h| {
            h.send(msg);
            h.settle();
            Ok::<(), String>(())
        });
    }

    pub fn settle<A: App>(&mut self, h: &mut Harness<A>, phase: &str) {
        self.step(h, phase, |h| {
            h.settle();
            Ok::<(), String>(())
        });
    }

    pub fn advance<A: App>(&mut self, h: &mut Harness<A>, phase: &str, milliseconds: u64) {
        self.step(h, phase, |h| {
            h.advance(milliseconds);
            Ok::<(), String>(())
        });
    }

    pub fn escape<A: App>(&mut self, h: &mut Harness<A>, phase: &str) {
        self.step(h, phase, |h| h.key(Key::Escape).map(|_| ()));
    }
}
