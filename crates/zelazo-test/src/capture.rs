use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use zelazo_app::App;
use zelazo_ir::{Diagnostics, NodeKey, Severity};
use zelazo_raster_cpu::SavedScene;
use zelazo_theme::Theme;

use crate::{
    DesignRules, HarnessError, ScreenCheck, check_screen, check_screen_fit,
    explore::{Explore, ExploreReport},
    harness::{Harness, HarnessCore},
};

pub const MANIFEST_FORMAT: u32 = 1;

/// Letters, digits and `_ - .` only: the name becomes a file name and a key in the comparison server.
fn check_name(part: &str) -> Result<(), HarnessError> {
    let valid = !part.is_empty()
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
    if valid {
        Ok(())
    } else {
        Err(HarnessError::InvalidName(part.to_owned()))
    }
}

/// Everything one screen in one state and one theme produces: the picture, the tree and the numbers.
#[derive(Debug)]
pub struct Captured {
    pub png: Vec<u8>,
    pub tree_json: String,
    pub stats_json: String,
    pub diagnostics: Diagnostics,
}

/// A screen a test run can photograph, whatever application type it belongs to.
pub trait Capture {
    fn screen(&self) -> &str;
    fn state(&self) -> &str;
    /// The screen in `theme` on a window of `window` units at `scale` pixels a unit (`window` times `scale` pixels).
    fn shoot(&self, theme: &Theme, window: (u32, u32), scale: f32) -> Result<Captured, HarnessError>;
    /// Explores from this state (see `Harness::explore`).
    fn explore(&self, plan: &Explore, theme: &Theme, window: (u32, u32)) -> Result<ExploreReport, HarnessError>;
    /// Looks the state over with [`check_screen`]: diagnostics, lints, what a clip cuts at the side, every combo box list open.
    fn check(&self, rules: &DesignRules, fit: bool, theme: &Theme, window: (u32, u32)) -> ScreenCheck;
}

/// One state of one screen: a function that builds a harness already driven into that state (data loaded, a dialog open).
pub struct ScreenCase<A: App> {
    screen: String,
    state: String,
    build: Box<dyn Fn(Theme, (u32, u32)) -> Harness<A>>,
}

impl<A: App> ScreenCase<A> {
    pub fn new(screen: &str, state: &str, build: impl Fn(Theme, (u32, u32)) -> Harness<A> + 'static) -> Self {
        Self {
            screen: screen.to_owned(),
            state: state.to_owned(),
            build: Box::new(build),
        }
    }
}

impl<A: App> Capture for ScreenCase<A> {
    fn screen(&self) -> &str {
        &self.screen
    }

    fn state(&self) -> &str {
        &self.state
    }

    fn shoot(&self, theme: &Theme, window: (u32, u32), scale: f32) -> Result<Captured, HarnessError> {
        let mut harness = (self.build)(theme.clone(), window);
        // A picture is one moment, and a menu that is still fading in would be missing from it.
        harness.set_reduced_motion(true);
        if scale.to_bits() != harness.scale_factor().to_bits() {
            // The same layout in units, at `scale` times the pixels.
            let pixels = |units: u32| (units as f32 * scale).round() as u32;
            harness.set_scale(scale);
            harness.resize(pixels(window.0), pixels(window.1));
        }
        Ok(Captured {
            png: harness.png()?,
            tree_json: harness.tree_json()?,
            stats_json: harness.stats_json()?,
            diagnostics: harness.diagnostics()?,
        })
    }

    fn explore(&self, plan: &Explore, theme: &Theme, window: (u32, u32)) -> Result<ExploreReport, HarnessError> {
        (self.build)(theme.clone(), window).explore(plan)
    }

    fn check(&self, rules: &DesignRules, fit: bool, theme: &Theme, window: (u32, u32)) -> ScreenCheck {
        let what = format!(
            "{}/{} {} {}x{}",
            self.screen, self.state, theme.name, window.0, window.1
        );
        let build = || (self.build)(theme.clone(), window);
        if fit {
            check_screen_fit(&what, rules, build)
        } else {
            check_screen(&what, rules, build)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShotEntry {
    /// `screen__state__theme`, with `__x2` and the like at another scale than 1, the same for every revision, so two
    /// versions of a screen can be paired by it.
    pub name: String,
    pub screen: String,
    pub state: String,
    pub theme: String,
    /// Pixels a unit of layout: 1 unless the shot is of a `HiDPI` screen.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f32,
    pub png: String,
    pub tree: String,
    pub stats: String,
    pub errors: usize,
    pub warnings: usize,
}

fn one() -> f32 {
    1.0
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands over a reference"
)]
fn is_one(scale: &f32) -> bool {
    scale.to_bits() == 1.0_f32.to_bits()
}

/// What a shot's name says about its scale: nothing at 1, `__x2` or `__x1.5` otherwise.
pub fn scale_suffix(scale: f32) -> String {
    if is_one(&scale) {
        String::new()
    } else {
        format!("__x{scale}")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: u32,
    pub window: (u32, u32),
    pub shots: Vec<ShotEntry>,
}

fn shot_name(case: &dyn Capture) -> String {
    format!("{}__{}", case.screen(), case.state())
}

#[derive(Default)]
pub struct Registry {
    cases: Vec<Box<dyn Capture>>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a screen state; names are validated, and a screen and state that would be written to the files of another
    /// (the same pair, or `a__b` with `c` beside `a` with `b__c`) are refused.
    pub fn add(&mut self, case: impl Capture + 'static) -> Result<&mut Self, HarnessError> {
        check_name(case.screen())?;
        check_name(case.state())?;
        let name = shot_name(&case);
        if self.cases.iter().any(|existing| shot_name(existing.as_ref()) == name) {
            return Err(HarnessError::DuplicateScreen {
                screen: case.screen().to_owned(),
                state: case.state().to_owned(),
            });
        }
        self.cases.push(Box::new(case));
        Ok(self)
    }

    pub fn len(&self) -> usize {
        self.cases.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cases.is_empty()
    }

    pub fn find(&self, screen: &str, state: &str) -> Option<&dyn Capture> {
        self.cases
            .iter()
            .find(|case| case.screen() == screen && case.state() == state)
            .map(AsRef::as_ref)
    }

    pub fn names(&self) -> Vec<(String, String)> {
        self.cases
            .iter()
            .map(|case| (case.screen().to_owned(), case.state().to_owned()))
            .collect()
    }

    /// Explores from every screen state with `plan`, each its own run: a state a path of clicks rarely reaches (a
    /// dialog open, an error shown) is a start of its own. Returns `screen`, `state` and the report of each.
    pub fn explore_all(
        &self,
        plan: &Explore,
        theme: &Theme,
        window: (u32, u32),
    ) -> Result<Vec<(String, String, ExploreReport)>, HarnessError> {
        self.cases
            .iter()
            .map(|case| {
                let report = case.explore(plan, theme, window)?;
                Ok((case.screen().to_owned(), case.state().to_owned(), report))
            })
            .collect()
    }

    /// Looks every screen state over in every theme and window with [`check_screen`]; an empty `problems` means that
    /// nothing is cut, covered, out of reach or unreadable in any of them, with every combo box list open too.
    pub fn check_all(&self, rules: &DesignRules, themes: &[Theme], windows: &[(u32, u32)]) -> ScreenCheck {
        self.check_each(rules, false, themes, windows)
    }

    /// [`Registry::check_all`] with [`check_screen_fit`]: also larger text, smaller windows and longer texts.
    pub fn check_all_fit(&self, rules: &DesignRules, themes: &[Theme], windows: &[(u32, u32)]) -> ScreenCheck {
        self.check_each(rules, true, themes, windows)
    }

    fn check_each(&self, rules: &DesignRules, fit: bool, themes: &[Theme], windows: &[(u32, u32)]) -> ScreenCheck {
        let mut all = ScreenCheck::default();
        for case in &self.cases {
            for theme in themes {
                for window in windows {
                    all.append(case.check(rules, fit, theme, *window));
                }
            }
        }
        all
    }

    /// Photographs every screen state in every theme at every scale (pixels a unit; `[1.0]` for the usual screen)
    /// into `directory` as `<name>.png`, `<name>.tree.json` and `<name>.stats.json`, plus `manifest.json` listing them.
    pub fn capture_all(
        &self,
        themes: &[Theme],
        scales: &[f32],
        window: (u32, u32),
        directory: &Path,
    ) -> Result<Manifest, HarnessError> {
        let mut shots = Vec::new();
        let shots_of = self.cases.iter().flat_map(|case| {
            themes
                .iter()
                .flat_map(move |theme| scales.iter().map(move |scale| (case, theme, *scale)))
        });
        for (case, theme, scale) in shots_of {
            check_name(&theme.name)?;
            if !(scale.is_finite() && scale > 0.0) {
                return Err(HarnessError::InvalidName(format!("scale {scale}")));
            }
            let captured = case.shoot(theme, window, scale)?;
            let name = format!("{}__{}{}", shot_name(case.as_ref()), theme.name, scale_suffix(scale));
            shots.push(ShotEntry {
                png: write(directory, &format!("{name}.png"), &captured.png)?,
                tree: write(directory, &format!("{name}.tree.json"), captured.tree_json.as_bytes())?,
                stats: write(directory, &format!("{name}.stats.json"), captured.stats_json.as_bytes())?,
                errors: captured
                    .diagnostics
                    .iter()
                    .filter(|d| d.severity == Severity::Error)
                    .count(),
                warnings: captured
                    .diagnostics
                    .iter()
                    .filter(|d| d.severity == Severity::Warning)
                    .count(),
                name,
                screen: case.screen().to_owned(),
                state: case.state().to_owned(),
                theme: theme.name.clone(),
                scale,
            });
        }
        let manifest = Manifest {
            format: MANIFEST_FORMAT,
            window,
            shots,
        };
        write(
            directory,
            "manifest.json",
            serde_json::to_string_pretty(&manifest)?.as_bytes(),
        )?;
        Ok(manifest)
    }
}

fn write(directory: &Path, file: &str, bytes: &[u8]) -> Result<String, HarnessError> {
    let path: PathBuf = directory.join(file);
    let fail = |reason: String| HarnessError::Write {
        path: path.clone(),
        reason,
    };
    fs::create_dir_all(directory).map_err(|error| fail(error.to_string()))?;
    fs::write(&path, bytes).map_err(|error| fail(error.to_string()))?;
    Ok(file.to_owned())
}

#[derive(Debug)]
pub struct SweepProblem {
    pub key: NodeKey,
    pub diagnostics: Diagnostics,
}

#[derive(Debug, Default)]
pub struct SweepReport {
    pub visited: Vec<NodeKey>,
    pub problems: Vec<SweepProblem>,
}

/// Clicks every enabled interactive node of a screen, each in a fresh harness, and collects what each click made the
/// framework complain about (id clashes, overflow, bad tokens, a partial repaint that does not match a full one).
pub fn sweep<A: App>(build: impl Fn() -> Harness<A>) -> Result<SweepReport, HarnessError> {
    let targets: Vec<NodeKey> = build()
        .tree()?
        .nodes
        .iter()
        .filter(|node| node.interactive && !node.state.disabled && node.visible)
        .map(|node| node.key.clone())
        .collect();
    let mut report = SweepReport::default();
    for key in targets {
        let mut harness = build();
        harness.frame()?;
        match harness.click(&key) {
            Ok(_) | Err(HarnessError::Dispatch(_)) => {}
            // Under a dialog: a user cannot press it either.
            Err(HarnessError::Covered { .. }) => continue,
            Err(other) => return Err(other),
        }
        let found = harness.diagnostics()?;
        let failing = found.failing(Severity::Warning, &[]);
        if !failing.is_empty() {
            let mut diagnostics = Diagnostics::default();
            for diagnostic in failing {
                diagnostics.push(diagnostic.clone());
            }
            report.problems.push(SweepProblem {
                key: key.clone(),
                diagnostics,
            });
        }
        report.visited.push(key);
    }
    Ok(report)
}

impl HarnessCore {
    /// The current frame as a PNG file's bytes.
    pub fn png(&mut self) -> Result<Vec<u8>, HarnessError> {
        Ok(self.frame()?.to_png()?)
    }

    pub fn save_png(&mut self, path: &Path) -> Result<(), HarnessError> {
        Ok(self.frame()?.save_png(path)?)
    }

    /// The current frame's display list with the pictures it draws, to draw it again with any renderer.
    pub fn saved_scene(&mut self) -> Result<SavedScene, HarnessError> {
        let size = self.window();
        let (list, background, assets) = self.paint_input()?;
        Ok(SavedScene::new(list, assets, size, background))
    }

    /// `saved_scene` as a file for the `replay` tool (`just replay`).
    pub fn save_scene(&mut self, path: &Path) -> Result<(), HarnessError> {
        write_scene(&self.saved_scene()?, path)
    }
}

pub(crate) fn write_scene(scene: &SavedScene, path: &Path) -> Result<(), HarnessError> {
    std::fs::write(path, scene.to_json()?).map_err(|error| HarnessError::Write {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })
}
