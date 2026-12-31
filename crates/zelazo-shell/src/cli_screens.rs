//! `--list`, `--screen ID` and `--capture-all DIR`: the pictures of the screen states an application keeps in its
//! `Registry`, without a window.

use std::path::{Path, PathBuf};

use zelazo_ir::DiagnosticGroup;
use zelazo_test::{Capture, DesignRules, HarnessError, Registry};
use zelazo_theme::{Builtin, Theme};

use super::{CliError, Common, ThemeArg, value};

/// Between the screen and the state in an id.
const ID_SEPARATOR: &str = "__";

zelazo_ir::named_enum! {
    /// The options [`Screens`] takes.
    pub enum ScreensFlag: "option" {
        List => "--list",
        Screen => "--screen",
        CaptureAll => "--capture-all",
    }
}

/// What the command line asks of the registry of screen states; an application without a registry does not take it.
/// It goes beside [`Common`]: `if common.take(..)? || screens.take(..)? { continue; }`, then [`Screens::run`] before
/// [`Common::mode`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screens {
    pub list: bool,
    /// `<screen>__<state>`; `--png`, `--tree`, `--stats` and `--lint` of [`Common`] say what to make of it.
    pub screen: Option<String>,
    pub capture_all: Option<PathBuf>,
}

/// How a state is pictured when `--window` and `--theme` do not say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenDefaults {
    pub window: (u32, u32),
    pub theme: Builtin,
}

impl Screens {
    /// Takes `arg` and its value when it is one of these options.
    pub fn take(&mut self, arg: &str, rest: &mut impl Iterator<Item = String>) -> Result<bool, CliError> {
        let Ok(flag) = arg.parse::<ScreensFlag>() else {
            return Ok(false);
        };
        match flag {
            ScreensFlag::List => self.list = true,
            ScreensFlag::Screen => self.screen = Some(value(arg, rest)?),
            ScreensFlag::CaptureAll => self.capture_all = Some(PathBuf::from(value(arg, rest)?)),
        }
        Ok(true)
    }

    pub fn given(&self) -> bool {
        self.list || self.screen.is_some() || self.capture_all.is_some()
    }

    /// Does what was asked and says what to print; `None` when nothing was, so the application goes on to its other
    /// modes. The registry is built only when it is needed.
    pub fn run(
        &self,
        common: &Common,
        defaults: ScreenDefaults,
        registry: impl FnOnce() -> Result<Registry, HarnessError>,
    ) -> Result<Option<String>, CliError> {
        let window = common.size.unwrap_or(defaults.window);
        match (self.list, &self.screen, &self.capture_all) {
            (false, None, None) => Ok(None),
            (true, None, None) => Ok(Some(ids(&registry()?).join("\n"))),
            (false, None, Some(directory)) => capture_all(&registry()?, window, directory).map(Some),
            (false, Some(id), None) => {
                let theme = Theme::builtin(theme(common, defaults.theme)?);
                let registry = registry()?;
                let case = find(&registry, id)?;
                picture(case, id, common, &theme, window).map(Some)
            }
            _ => Err(CliError::Usage(
                "choose one of --list, --screen and --capture-all".to_owned(),
            )),
        }
    }
}

fn ids(registry: &Registry) -> Vec<String> {
    let names = registry.names();
    let ids = names
        .iter()
        .map(|(screen, state)| [screen, ID_SEPARATOR, state].concat());
    ids.collect()
}

fn find<'a>(registry: &'a Registry, id: &str) -> Result<&'a dyn Capture, CliError> {
    // The separator may be a part of either name, so every place it stands at is tried.
    id.match_indices(ID_SEPARATOR)
        .find_map(|(at, separator)| registry.find(id.get(..at)?, id.get(at + separator.len()..)?))
        .ok_or_else(|| CliError::Usage(format!("no screen state {id:?}; --list shows them")))
}

fn theme(common: &Common, default: Builtin) -> Result<Builtin, CliError> {
    match common.theme {
        None => Ok(default),
        Some(ThemeArg::Builtin(which)) => Ok(which),
        Some(ThemeArg::System | ThemeArg::SystemAccent | ThemeArg::File(_)) => {
            let known: Vec<String> = Builtin::ALL.iter().map(ToString::to_string).collect();
            Err(CliError::Usage(format!(
                "a screen state is pictured in a built-in theme: {}",
                known.join(", ")
            )))
        }
    }
}

fn capture_all(registry: &Registry, window: (u32, u32), directory: &Path) -> Result<String, CliError> {
    let themes: Vec<Theme> = Builtin::ALL.iter().map(|which| Theme::builtin(*which)).collect();
    let manifest = registry.capture_all(&themes, &[1.0], window, directory)?;
    let problems: usize = manifest.shots.iter().map(|shot| shot.errors + shot.warnings).sum();
    Ok(format!(
        "{} pictures written to {} ({problems} diagnostics)",
        manifest.shots.len(),
        directory.display()
    ))
}

fn picture(
    case: &dyn Capture,
    id: &str,
    common: &Common,
    theme: &Theme,
    window: (u32, u32),
) -> Result<String, CliError> {
    if common.scene.is_some() || common.poses.is_some() || common.tape.is_some() {
        return Err(CliError::Usage(
            "--screen goes with --png, --tree, --stats and --lint".to_owned(),
        ));
    }
    let lint = common.lint_request()?;
    if common.png.is_none() && common.tree.is_none() && common.stats.is_none() && lint.is_none() {
        return Err(CliError::Usage(
            "--screen draws a picture: say where with --png FILE".to_owned(),
        ));
    }
    let captured = case.shoot(theme, window, 1.0)?;
    let outputs = [
        (&common.png, captured.png.as_slice()),
        (&common.tree, captured.tree_json.as_bytes()),
        (&common.stats, captured.stats_json.as_bytes()),
    ];
    for (path, bytes) in outputs {
        if let Some(path) = path {
            write(path, bytes)?;
        }
    }
    let mut lines = vec![format!(
        "{id} ({}): {} diagnostics",
        theme.name,
        captured.diagnostics.len()
    )];
    let groups = DiagnosticGroup::of(captured.diagnostics.iter());
    lines.extend(groups.iter().map(|group| format!("fault: {group}")));
    if let Some(request) = lint {
        let found = case.check(&DesignRules::from(request.rules), request.fit, theme, window);
        if !found.problems.is_empty() {
            lines.extend(found.problems);
            return Err(CliError::App(lines.join("\n")));
        }
    }
    Ok(lines.join("\n"))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), CliError> {
    let failed = |error: std::io::Error| CliError::App(format!("cannot write {}: {error}", path.display()));
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    std::fs::write(path, bytes).map_err(failed)
}

#[cfg(test)]
#[path = "cli_screens_tests.rs"]
mod tests;
