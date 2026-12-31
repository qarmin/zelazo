//! `--explore SEED` and the options that go with it: the explorer of `zelazo_test` from the command line, headless,
//! with the report written where asked and a failing exit when it found an error.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

use zelazo_app::App;
use zelazo_test::{DesignFor, Explore, ExploreProgress, Harness, Selector};

use super::{CliError, parsed, value};

zelazo_ir::named_enum! {
    /// The options of the explorer; each but `--explore` needs it.
    pub enum ExploreFlag: "option" {
        Explore => "--explore",
        Steps => "--explore-steps",
        Report => "--explore-report",
        Deny => "--explore-deny",
        Only => "--explore-only",
        Blind => "--explore-blind",
        StepMs => "--explore-step-ms",
        MaxSeconds => "--explore-max-seconds",
        KeepGoing => "--explore-keep-going",
        Design => "--explore-design",
        Fit => "--explore-fit",
        Shrink => "--explore-shrink",
        Live => "--live",
        AllowUnmarked => "--allow-unmarked",
    }
}

/// What `--explore SEED [--explore-steps N] [--explore-report DIR] [--explore-deny KEY]... [--explore-only KEY]...
/// [--explore-blind PERCENT] [--explore-step-ms N] [--explore-max-seconds N] [--explore-keep-going]
/// [--explore-design desktop|phone] [--explore-fit] [--live [--allow-unmarked]]` asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExploreRequest {
    /// Set by `--explore`; the other options without it are a usage error.
    pub seed: Option<u64>,
    pub steps: Option<usize>,
    pub report: Option<PathBuf>,
    pub deny: Vec<String>,
    pub only: Vec<String>,
    /// How many steps in a hundred act at a random point of the window (`Explore::blind_percent`).
    pub blind_percent: Option<u32>,
    pub step_ms: u64,
    pub max_seconds: Option<u64>,
    pub keep_going: bool,
    /// Warn of what is hard to read or to press on the screens the run comes to (`Explore::design`).
    pub design: Option<DesignFor>,
    /// Also with larger text, in a smaller window and with longer texts (`Explore::fit`).
    pub fit: bool,
    /// Shrink the first error to the steps it needs (`zelazo_test::shrink`); only where the application can start
    /// again (`explore_shrinking`).
    pub shrink: bool,
    pub live: bool,
    pub allow_unmarked: bool,
}

/// Whether the application the explorer drives works on mock data or on live data (real services, a real device).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    Mock,
    Live,
}

impl ExploreRequest {
    /// Takes `arg` and its value when it is an option of the explorer.
    pub fn take(&mut self, arg: &str, rest: &mut impl Iterator<Item = String>) -> Result<bool, CliError> {
        let Ok(flag) = arg.parse::<ExploreFlag>() else {
            return Ok(false);
        };
        match flag {
            ExploreFlag::Explore => self.seed = Some(parsed(arg, rest)?),
            ExploreFlag::Steps => self.steps = Some(parsed(arg, rest)?),
            ExploreFlag::Report => self.report = Some(PathBuf::from(value(arg, rest)?)),
            ExploreFlag::Deny => self.deny.push(value(arg, rest)?),
            ExploreFlag::Only => self.only.push(value(arg, rest)?),
            ExploreFlag::Blind => self.blind_percent = Some(parsed(arg, rest)?),
            ExploreFlag::StepMs => self.step_ms = parsed(arg, rest)?,
            ExploreFlag::MaxSeconds => self.max_seconds = Some(parsed(arg, rest)?),
            ExploreFlag::KeepGoing => self.keep_going = true,
            ExploreFlag::Design => self.design = Some(parsed(arg, rest)?),
            ExploreFlag::Fit => self.fit = true,
            ExploreFlag::Shrink => self.shrink = true,
            ExploreFlag::Live => self.live = true,
            ExploreFlag::AllowUnmarked => self.allow_unmarked = true,
        }
        Ok(true)
    }

    /// Whether any option of the explorer was given, `--explore` or not.
    pub fn given(&self) -> bool {
        *self != Self::default()
    }

    fn plan(&self, seed: u64) -> Explore {
        let mut plan = Explore::new(seed);
        plan.steps = self.steps.unwrap_or(plan.steps);
        plan.deny = self.deny.iter().map(|key| Selector::key(key)).collect();
        plan.only = self.only.iter().map(|key| Selector::key(key)).collect();
        plan.blind_percent = self
            .blind_percent
            .map_or(plan.blind_percent, |percent| percent.min(100));
        plan.step_ms = self.step_ms;
        plan.max_seconds = self.max_seconds;
        plan.keep_going = self.keep_going;
        plan.design = self.design.map(Into::into);
        plan.fit = self.fit;
        plan.live = self.live;
        plan.allow_unmarked = self.allow_unmarked;
        plan.progress = Some(tell_progress);
        plan
    }
}

#[expect(clippy::print_stderr, reason = "a command line tool that works for minutes says so")]
fn tell_progress(at: ExploreProgress) {
    let seconds = at.elapsed.as_secs();
    eprintln!(
        "exploring: step {} of {}, {} screens, {seconds} s",
        at.step, at.steps, at.screens
    );
}

/// Explores `harness` as `request` asks and writes the report when asked; the summary is the output, and an error
/// found makes it a failure, so a script sees it in the exit code. An application on live data needs `--live`.
pub fn explore<A: App>(harness: Harness<A>, request: &ExploreRequest, data: Data) -> Result<String, CliError> {
    run(with_fonts(harness), None, request, data)
}

/// `explore` for an application `build` can start again, which `--explore-shrink` needs: the first error is shrunk to
/// the steps it needs, each try a fresh start, and written as `shrunk.json` with a test that replays it.
pub fn explore_shrinking<A: App>(
    build: impl Fn() -> Harness<A>,
    request: &ExploreRequest,
    data: Data,
) -> Result<String, CliError> {
    let build = || with_fonts(build());
    run(build(), Some(&build), request, data)
}

fn with_fonts<A: App>(mut harness: Harness<A>) -> Harness<A> {
    crate::preferences::apply_environment(&mut harness);
    harness
}

fn run<A: App>(
    harness: Harness<A>,
    again: Option<&dyn Fn() -> Harness<A>>,
    request: &ExploreRequest,
    data: Data,
) -> Result<String, CliError> {
    let Some(seed) = request.seed else {
        return Err(CliError::Usage(
            "the --explore-* options go with --explore SEED".to_owned(),
        ));
    };
    if data == Data::Live && !request.live {
        return Err(CliError::Usage(
            "this application works on live data: --explore needs --live, which leaves unmarked controls that look \
             destructive alone"
                .to_owned(),
        ));
    }
    if request.allow_unmarked && !request.live {
        return Err(CliError::Usage("--allow-unmarked goes with --live".to_owned()));
    }
    if request.shrink && (again.is_none() || request.live) {
        return Err(CliError::Usage(
            "--explore-shrink needs an application on mock data that can start again".to_owned(),
        ));
    }
    let plan = request.plan(seed);
    let mut harness = harness;
    let mut report = harness.explore(&plan)?;
    let first_error = report.errors().next().cloned();
    if let (Some(again), Some(error)) = (again.filter(|_| request.shrink), first_error) {
        report.shrunk = Some(zelazo_test::shrink(again, &plan, &report.actions(), &error)?);
    }
    let mut summary = report.summary();
    let slow = harness.take_slow_frames();
    if let Some(slowest) = slow.slowest.first() {
        let _ = write!(
            summary,
            "\n{} of {} frames took longer than {:.1} ms without painting; the slowest: {slowest}",
            slow.over_budget,
            slow.frames,
            slow.budget_us as f64 / 1000.0
        );
    }
    if let Some(dir) = &request.report {
        report.write(Path::new(dir))?;
        let _ = write!(summary, "\nreport written to {}", dir.display());
    }
    if report.passed() {
        Ok(summary)
    } else {
        Err(CliError::App(summary))
    }
}
