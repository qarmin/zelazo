//! `--png FILE` and what goes with it: the tree, the numbers, the display list, the pose sheet and the animation tape of
//! one frame, without a window.

use std::path::{Path, PathBuf};

use zelazo_app::App;
use zelazo_ir::DiagnosticGroup;
use zelazo_protocol::{InputDto, Method, PosesParams, SampleParams, SampleResult, Server};
use zelazo_test::{DesignFor, DesignRules, Harness, LintGroup, LintLevel, Pose, PoseSweep};

use super::CliError;

/// The files `--png FILE [--tree FILE] [--scene FILE] [--poses STEM] [--tape FILE]` asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// `None` for `--lint` alone.
    pub png: Option<PathBuf>,
    /// The tree of the pictured frame as JSON: what a comparison of two versions of a screen reads.
    pub tree: Option<PathBuf>,
    /// The numbers of the pictured frame (`stats.json`): commands, solved and placed nodes, diagnostics.
    pub stats: Option<PathBuf>,
    /// The display list of the pictured frame with its pictures, for `just replay`.
    pub scene: Option<PathBuf>,
    /// `<stem>.png` and `<stem>.json`: every interactive node hovered, pressed and focused (the protocol's `poses`).
    pub poses: Option<PathBuf>,
    /// `--lint desktop|phone`: tells of what a user cannot read or use on the screen, and fails when there is any.
    pub lint: Option<LintRequest>,
    pub tape: Option<TapeRequest>,
}

impl From<&str> for Picture {
    fn from(png: &str) -> Self {
        Self {
            png: Some(PathBuf::from(png)),
            tree: None,
            stats: None,
            scene: None,
            poses: None,
            lint: None,
            tape: None,
        }
    }
}

/// What `--lint desktop|phone [--fit]` looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LintRequest {
    pub rules: DesignFor,
    /// Also what fits only as the screen is pictured (`Harness::unfit`).
    pub fit: bool,
}

/// What `--tape FILE [--tape-input JSON] [--tape-ms N] [--tape-strip FILE]` records: the screen's animation as numbers
/// (`zelazo_test::Tape`), after the input or, without one, what the screen does by itself from its first frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TapeRequest {
    pub path: PathBuf,
    /// An input of the protocol (`{"action": "hover", "target": {"key": "save"}}`) that starts the animation.
    pub input: Option<String>,
    /// How long the tape runs, a moment every frame of 16 ms.
    pub until_ms: u64,
    /// A PNG of what moved, at rest and at each moment it changed, side by side (`--tape-strip FILE`).
    pub strip: Option<PathBuf>,
}

#[derive(serde::Deserialize)]
struct PoseFaults {
    problems: Vec<String>,
}

/// One second: longer than any motion of the stock themes.
pub const TAPE_MS: u64 = 1000;
const TAPE_STEP_MS: u64 = 16;

/// Writes one picture of the harness, and the tree, the numbers, the pose sheet and the animation tape of that
/// frame when they were asked for; says where. The picture, tree, numbers and poses are still (`ViewCx::still`);
/// the tape is not, since recording what moves by itself is what it is for.
pub fn picture<A: App>(mut harness: Harness<A>, picture: &Picture) -> Result<String, CliError> {
    crate::preferences::apply_environment(&mut harness);
    harness.set_still(true);
    if let Some(path) = &picture.png {
        std::fs::write(path, harness.png()?)?;
    }
    if let Some(path) = &picture.tree {
        std::fs::write(path, json_text(&harness.tree()?)?)?;
    }
    if let Some(path) = &picture.stats {
        std::fs::write(path, json_text(&harness.stats()?)?)?;
    }
    if let Some(path) = &picture.scene {
        harness.save_scene(path)?;
    }
    let mut said = Vec::new();
    said.extend(picture.png.as_ref().map(|path| format!("wrote {}", path.display())));
    match picture.lint {
        Some(request) => said.push(lint(&mut harness, request)?),
        None => said.extend(findings(&mut harness)?),
    }
    said.extend(motion_extras(harness, picture.poses.as_deref(), picture.tape.as_ref())?);
    Ok(said.join("\n"))
}

/// What the framework itself finds wrong with the frame (`diagnostics`), one fault to a line.
fn findings<A: App>(harness: &mut Harness<A>) -> Result<Vec<String>, CliError> {
    let failures = harness.failures()?;
    let groups = DiagnosticGroup::of(&failures);
    Ok(groups.iter().map(|group| format!("fault: {group}")).collect())
}

/// What the framework finds wrong with the screen and what a user cannot read or use on it, one finding to a line, faults first: the output when all of it is advice,
/// an error with a fault, so a script sees it in the exit code. For an application that writes its picture its own way.
pub fn lint<A: App>(harness: &mut Harness<A>, request: LintRequest) -> Result<String, CliError> {
    let rules = DesignRules::from(request.rules);
    let mut groups = harness.grouped_design_lints(&rules.with_advice())?;
    groups.sort_by_key(|group| std::cmp::Reverse(group.lint.level()));
    let line = |group: &LintGroup| match group.lint.level() {
        LintLevel::Fault => format!("fault: {group}"),
        LintLevel::Advice => format!("advice: {group}"),
    };
    let mut lines = findings(harness)?;
    let mut faulty = !lines.is_empty()
        || groups
            .first()
            .is_some_and(|group| group.lint.level() == LintLevel::Fault);
    lines.extend(groups.iter().map(line));
    if request.fit {
        let unfit = harness.unfit(&rules)?;
        faulty |= !unfit.is_empty();
        lines.extend(unfit.iter().map(|found| format!("fault {found}")));
    }
    // Only the focus: a press is the application's to hear, and here it may be one with real services behind it.
    let focused = harness.sweep_poses(&PoseSweep {
        poses: vec![Pose::Focused],
        ..PoseSweep::default()
    })?;
    let unseen = focused.problems();
    faulty |= !unseen.is_empty();
    lines.extend(unseen.iter().map(|problem| format!("fault: {problem}")));
    if faulty {
        return Err(CliError::App(lines.join("\n")));
    }
    Ok(if lines.is_empty() {
        "nothing to tell of this screen".to_owned()
    } else {
        lines.join("\n")
    })
}

/// The pose sheet (`<stem>.png`, `<stem>.json`) and the animation tape of the screen in `harness`, when asked for: for
/// an application that writes its picture its own way. Tells what is wrong with the poses, a line each.
pub fn motion_extras<A: App>(
    harness: Harness<A>,
    poses: Option<&Path>,
    tape: Option<&TapeRequest>,
) -> Result<Vec<String>, CliError> {
    let mut faults = Vec::new();
    if poses.is_none() && tape.is_none() {
        return Ok(faults);
    }
    let mut server = Server::new(harness);
    if let Some(path) = poses {
        let params = PosesParams {
            path: Some(path.to_string_lossy().into_owned()),
            brief: true,
            ..PosesParams::default()
        };
        let swept: PoseFaults = serde_json::from_value(call(&mut server, Method::Poses, &params)?)
            .map_err(zelazo_test::HarnessError::from)?;
        faults.extend(swept.problems.iter().map(|problem| format!("fault: {problem}")));
    }
    if let Some(request) = tape {
        server.harness_mut().set_still(false);
        let input = request
            .input
            .as_deref()
            .map(serde_json::from_str::<InputDto>)
            .transpose()
            .map_err(|error| CliError::Usage(format!("--tape-input: {error}")))?;
        let params = SampleParams {
            input,
            at_ms: zelazo_test::Tape::moments(TAPE_STEP_MS, request.until_ms),
            within: None,
            tape: true,
            strip: request.strip.as_ref().map(|path| path.to_string_lossy().into_owned()),
        };
        let sampled: SampleResult = serde_json::from_value(call(&mut server, Method::Sample, &params)?)
            .map_err(zelazo_test::HarnessError::from)?;
        let tape = sampled
            .tape
            .ok_or_else(|| CliError::App("the sample came back without a tape".to_owned()))?;
        std::fs::write(&request.path, json_text(&tape)?)?;
    }
    Ok(faults)
}

fn json_text(value: &impl serde::Serialize) -> Result<String, CliError> {
    Ok(serde_json::to_string_pretty(value).map_err(zelazo_test::HarnessError::from)?)
}

fn call<A: App>(
    server: &mut Server<A>,
    method: Method,
    params: &impl serde::Serialize,
) -> Result<serde_json::Value, CliError> {
    let params = serde_json::to_value(params).map_err(zelazo_test::HarnessError::from)?;
    server
        .call_method(method, params)
        .map_err(|error| CliError::App(format!("{}: {}", method.as_str(), error.message)))
}
