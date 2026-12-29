//! Where the time of a frame goes, measured over many frames of a scripted interaction, so a slow screen is found by
//! numbers: `ui.profile(200, |ui, step| ui.send(Msg::Slide(step)))`.

use std::fmt;

use zelazo_app::App;

use crate::{Harness, HarnessError, Stages};

/// What one stage cost over the profiled frames, in microseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageCost {
    pub median_us: u64,
    pub p95_us: u64,
    pub max_us: u64,
}

impl StageCost {
    fn of(mut samples: Vec<u64>) -> Self {
        samples.sort_unstable();
        let at = |fraction: usize| samples.get((samples.len() * fraction / 100).min(samples.len().saturating_sub(1)));
        Self {
            median_us: at(50).copied().unwrap_or(0),
            p95_us: at(95).copied().unwrap_or(0),
            max_us: samples.last().copied().unwrap_or(0),
        }
    }
}

/// The stages of the frames a profile rendered, and the size of the last one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// Steps that changed the screen; a step that left it as it was renders no frame and is not counted.
    pub frames: usize,
    pub update: StageCost,
    pub view: StageCost,
    pub layout: StageCost,
    pub scene: StageCost,
    pub raster: StageCost,
    pub total: StageCost,
    /// Drawing commands of the last frame: what a GPU has to draw.
    pub commands: usize,
}

impl fmt::Display for Profile {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            out,
            "{} frames, {} drawing commands in the last",
            self.frames, self.commands
        )?;
        writeln!(out, "stage    median      p95      max   (microseconds)")?;
        for (name, cost) in [
            ("update", self.update),
            ("view", self.view),
            ("layout", self.layout),
            ("scene", self.scene),
            ("raster", self.raster),
            ("total", self.total),
        ] {
            writeln!(
                out,
                "{name:<7}{:>7}{:>9}{:>9}",
                cost.median_us, cost.p95_us, cost.max_us
            )?;
        }
        Ok(())
    }
}

impl<A: App> Harness<A> {
    /// Runs `step` `steps` times, rendering after each, and sums up the stages of the frames that were rendered. The
    /// CPU renderer's `raster` stage is in the numbers; a GPU's work is not measured here (see the frame log of a
    /// real window).
    pub fn profile(&mut self, steps: usize, mut step: impl FnMut(&mut Self, usize)) -> Result<Profile, HarnessError> {
        self.frame()?;
        let mut samples: Vec<Stages> = Vec::with_capacity(steps);
        for index in 0..steps {
            let before = self.frames_rendered();
            step(self, index);
            self.frame()?;
            if self.frames_rendered() > before {
                samples.push(self.stages());
            }
        }
        let commands = self.paint_input()?.0.commands.len();
        let of = |pick: fn(&Stages) -> u64| StageCost::of(samples.iter().map(pick).collect());
        Ok(Profile {
            frames: samples.len(),
            update: of(|stages| stages.update_us),
            view: of(|stages| stages.view_us),
            layout: of(|stages| stages.layout_us),
            scene: of(|stages| stages.scene_us),
            raster: of(|stages| stages.raster_us),
            total: of(Stages::total_us),
            commands,
        })
    }
}
