//! The options every example's command line shares, parsed once into types: the window size, a picture, the control
//! protocol on stdin and stdout, the window itself with a control socket, the debug overlay and a built-in theme.
//! An example reads its own options with its own enum and hands the rest here, so no example matches on flag text
//! after parsing and none keeps its own copy of this.

use std::{
    io,
    path::{Path, PathBuf},
    str::FromStr,
};

use zelazo_app::{App, ThemeChoice};
use zelazo_ir::UnknownName;
use zelazo_protocol::{Endpoint, McpServer, Server, serve_lines, serve_mcp, serve_socket};
use zelazo_theme::{Builtin, Scheme, Theme};

use crate::{Control, ShellError, WindowMode, WindowOptions};

zelazo_ir::named_enum! {
    /// The options [`Common`] takes.
    pub enum Flag: "option" {
        Window => "--window",
        Png => "--png",
        Tree => "--tree",
        Stats => "--stats",
        Scene => "--scene",
        Tape => "--tape",
        TapeInput => "--tape-input",
        TapeMs => "--tape-ms",
        TapeStrip => "--tape-strip",
        Poses => "--poses",
        Lint => "--lint",
        Fit => "--fit",
        Stdio => "--stdio",
        Mcp => "--mcp",
        Gui => "--gui",
        DebugOverlay => "--debug-overlay",
        Control => "--control",
        Headless => "--headless",
        Ask => "--ask",
        Theme => "--theme",
        WindowMode => "--window-mode",
        Unscaled => "--unscaled",
        Still => "--still",
        Session => "--session",
        SessionSummary => "--session-summary",
        Help => "--help",
        HelpShort => "-h",
    }
}

const SYSTEM_THEME: &str = "system";
const SYSTEM_ACCENT_THEME: &str = "system-accent";

/// What `--theme` names: a built-in theme, `system` for the light or the dark one as the desktop prefers
/// (`system-accent` also takes the desktop's accent color), or a theme file (a path ending in `.toml`), which a window loads again when it changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeArg {
    Builtin(Builtin),
    System,
    SystemAccent,
    File(PathBuf),
}

impl FromStr for ThemeArg {
    type Err = UnknownName;

    fn from_str(text: &str) -> Result<Self, UnknownName> {
        match text {
            SYSTEM_THEME => return Ok(Self::System),
            SYSTEM_ACCENT_THEME => return Ok(Self::SystemAccent),
            _ => {}
        }
        if text.ends_with(".toml") {
            return Ok(Self::File(PathBuf::from(text)));
        }
        text.parse().map(Self::Builtin).map_err(|mut unknown: UnknownName| {
            unknown.known.push_str(", system, system-accent or a .toml file");
            unknown
        })
    }
}

impl ThemeArg {
    pub fn choice(&self) -> Result<ThemeChoice, CliError> {
        match self {
            Self::Builtin(which) => Ok(Theme::builtin(*which).into()),
            Self::System => Ok(ThemeChoice::system(Theme::light(), Theme::dark())),
            Self::SystemAccent => Ok(ThemeChoice::system(Theme::light(), Theme::dark()).following_accent()),
            Self::File(path) => zelazo_theme::load_file(path)
                .map(|loaded| loaded.choice)
                .map_err(|problems| {
                    CliError::Usage(format!(
                        "--theme {}: {}",
                        path.display(),
                        problems_text(problems.iter())
                    ))
                }),
        }
    }
}

/// Diagnostics one to a line, for a person at a terminal.
fn problems_text<'a>(problems: impl IntoIterator<Item = &'a zelazo_ir::Diagnostic>) -> String {
    let groups = zelazo_ir::DiagnosticGroup::of(problems);
    let lines: Vec<String> = groups.iter().map(ToString::to_string).collect();
    lines.join("\n")
}

/// How the control protocol is served without a window: JSON-RPC lines or MCP on stdin and stdout, or lines at an
/// endpoint, where the application lives on between the connections.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Serve {
    Lines,
    Mcp,
    At(Endpoint),
}

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("{0}")]
    Usage(String),
    #[error("the control connection failed: {0}")]
    Serve(#[from] io::Error),
    #[error(transparent)]
    Window(#[from] ShellError),
    #[error("cannot render: {0}")]
    Render(#[from] zelazo_test::HarnessError),
    /// What an example itself refuses, said its own way.
    #[error("{0}")]
    App(String),
}

impl CliError {
    /// What an example itself refuses, as its error says it.
    pub fn app(error: impl std::fmt::Display) -> Self {
        Self::App(error.to_string())
    }

    /// A usage error followed by the example's usage text; other errors as they are.
    #[must_use]
    pub fn with_usage(self, usage: &str) -> Self {
        match self {
            Self::Usage(message) => Self::Usage(format!("{message}\n{usage}")),
            other => other,
        }
    }
}

impl From<UnknownName> for CliError {
    fn from(error: UnknownName) -> Self {
        Self::Usage(error.to_string())
    }
}

/// `arg` as one of an example's own options, after [`Common::take`] passed on it; the usage text that follows the
/// error lists them all.
pub fn own<F: FromStr>(arg: &str) -> Result<F, CliError> {
    arg.parse()
        .map_err(|_| CliError::Usage(format!("unknown argument {arg:?}")))
}

/// The value after `flag`, or a usage error saying it needs one.
pub fn value(flag: &str, rest: &mut impl Iterator<Item = String>) -> Result<String, CliError> {
    rest.next()
        .ok_or_else(|| CliError::Usage(format!("{flag} needs a value")))
}

/// The value after `flag` read as a `T`: a number, a name of an enum.
pub fn parsed<T: FromStr>(flag: &str, rest: &mut impl Iterator<Item = String>) -> Result<T, CliError>
where
    T::Err: std::fmt::Display,
{
    let text = value(flag, rest)?;
    text.parse()
        .map_err(|error| CliError::Usage(format!("{flag} {text:?}: {error}")))
}

fn endpoint(flag: &str, rest: &mut impl Iterator<Item = String>) -> Result<Endpoint, CliError> {
    Endpoint::parse(value(flag, rest)?.as_ref()).map_err(|error| CliError::Usage(format!("{flag}: {error}")))
}

/// "820x560" as a window size.
pub fn window_size(text: &str) -> Result<(u32, u32), CliError> {
    text.split_once('x')
        .and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)))
        .ok_or_else(|| CliError::Usage(format!("{text:?} is not a window size like 820x560")))
}

/// What the command line asks to be done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The application in a window, perhaps driven over a control channel.
    Window {
        control: Option<Control>,
        debug_overlay: bool,
    },
    /// One picture of the application, without a window.
    Picture(Picture),
    /// The control protocol without a window.
    Serve(Serve),
    /// The explorer, without a window.
    Explore(ExploreRequest),
    /// Films made from a script, without a window.
    Film(FilmRequest),
    /// Requests to an application that already runs.
    Ask(AskRequest),
    /// What a session written with `--session` says, for one whose window did not close by itself.
    SessionSummary(PathBuf),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Common {
    pub size: Option<(u32, u32)>,
    pub png: Option<PathBuf>,
    /// Where `--png` also writes the tree of the pictured frame (`tree.json`).
    pub tree: Option<PathBuf>,
    pub stats: Option<PathBuf>,
    pub scene: Option<PathBuf>,
    pub poses: Option<PathBuf>,
    /// What `--png` also checks the pictured screen for.
    pub lint: Option<zelazo_test::DesignFor>,
    /// `--lint` also looks for what fits only as it is pictured: larger text, a smaller window, longer texts.
    pub fit: bool,
    pub tape: Option<PathBuf>,
    pub tape_input: Option<String>,
    pub tape_ms: Option<u64>,
    pub tape_strip: Option<PathBuf>,
    pub serve: Option<Serve>,
    pub gui: bool,
    pub control: Option<Endpoint>,
    /// `--control` without a window.
    pub headless: bool,
    pub ask: Option<AskRequest>,
    pub debug_overlay: bool,
    pub theme: Option<ThemeArg>,
    pub window_mode: WindowMode,
    pub unscaled: bool,
    /// The window opens still (`ViewCx::still`); a picture is always still.
    pub still: bool,
    /// The window writes its messages and frames here (`WindowOptions::session_file`).
    pub session: Option<PathBuf>,
    pub session_summary: Option<PathBuf>,
    pub help: bool,
    pub explore: ExploreRequest,
    pub film: FilmRequest,
}

impl Common {
    /// Takes `arg` and its value when it is one of the shared options; false for an option of the example's own.
    pub fn take(&mut self, arg: &str, rest: &mut impl Iterator<Item = String>) -> Result<bool, CliError> {
        if self.explore.take(arg, rest)? || self.film.take(arg, rest).map_err(CliError::Usage)? {
            return Ok(true);
        }
        let Ok(flag) = arg.parse::<Flag>() else {
            return Ok(false);
        };
        match flag {
            Flag::Window => self.size = Some(window_size(&value(arg, rest)?)?),
            Flag::Png => self.png = Some(PathBuf::from(value(arg, rest)?)),
            Flag::Tree => self.tree = Some(PathBuf::from(value(arg, rest)?)),
            Flag::Stats => self.stats = Some(PathBuf::from(value(arg, rest)?)),
            Flag::Scene => self.scene = Some(PathBuf::from(value(arg, rest)?)),
            Flag::Poses => self.poses = Some(PathBuf::from(value(arg, rest)?)),
            Flag::Lint => self.lint = Some(parsed(arg, rest)?),
            Flag::Fit => self.fit = true,
            Flag::Tape => self.tape = Some(PathBuf::from(value(arg, rest)?)),
            Flag::TapeInput => self.tape_input = Some(value(arg, rest)?),
            Flag::TapeMs => self.tape_ms = Some(parsed(arg, rest)?),
            Flag::TapeStrip => self.tape_strip = Some(PathBuf::from(value(arg, rest)?)),
            Flag::Stdio => self.serve = Some(Serve::Lines),
            Flag::Mcp => self.serve = Some(Serve::Mcp),
            Flag::Gui => self.gui = true,
            Flag::DebugOverlay => self.debug_overlay = true,
            Flag::Control => {
                self.control = Some(endpoint(arg, rest)?);
            }
            Flag::Headless => self.headless = true,
            Flag::Ask => self.ask = Some(AskRequest::parse(endpoint(arg, rest)?, rest)?),
            Flag::Theme => self.theme = Some(parsed(arg, rest)?),
            Flag::WindowMode => self.window_mode = parsed(arg, rest)?,
            Flag::Unscaled => self.unscaled = true,
            Flag::Still => self.still = true,
            Flag::Session => self.session = Some(PathBuf::from(value(arg, rest)?)),
            Flag::SessionSummary => self.session_summary = Some(PathBuf::from(value(arg, rest)?)),
            Flag::Help | Flag::HelpShort => self.help = true,
        }
        Ok(true)
    }

    /// Every argument as a shared option: for an example with no options of its own.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, CliError> {
        let mut args = args.into_iter();
        let mut common = Self::default();
        while let Some(arg) = args.next() {
            if !common.take(&arg, &mut args)? {
                return Err(CliError::Usage(format!("unknown argument {arg:?}")));
            }
        }
        Ok(common)
    }

    /// The one thing asked for, or a usage error for options that do not go together. Without a picture or the
    /// protocol on stdin and stdout the application opens its window: `--gui` is what it does by default.
    pub fn mode(&self) -> Result<Mode, CliError> {
        if let Some(alone) = self.alone_mode() {
            return alone;
        }
        let extras = [
            ("--tree", self.tree.is_some()),
            ("--stats", self.stats.is_some()),
            ("--scene", self.scene.is_some()),
            ("--poses", self.poses.is_some()),
            ("--tape", self.tape.is_some()),
        ];
        if let Some((flag, _)) = extras.iter().find(|(_, given)| *given && self.png.is_none()) {
            return Err(CliError::Usage(format!("{flag} goes with --png FILE")));
        }
        let pictured = self.png.is_some() || self.lint.is_some();
        if self.tape.is_none() && (self.tape_input.is_some() || self.tape_ms.is_some()) {
            return Err(CliError::Usage(
                "--tape-input and --tape-ms go with --tape FILE".to_owned(),
            ));
        }
        if self.headless {
            return self.headless_mode();
        }
        if self.gui || (self.serve.is_none() && !pictured) {
            let control = match (&self.control, &self.serve, pictured) {
                (Some(endpoint), None, false) => Some(Control::Socket(endpoint.clone())),
                (None, Some(Serve::Lines), false) => Some(Control::Stdio),
                (None, None, false) => None,
                _ => {
                    return Err(CliError::Usage(
                        "--gui takes --stdio or --control SOCKET|127.0.0.1:PORT".to_owned(),
                    ));
                }
            };
            return Ok(Mode::Window {
                control,
                debug_overlay: self.debug_overlay,
            });
        }
        if self.control.is_some() || self.debug_overlay || self.session.is_some() {
            return Err(CliError::Usage(
                "--control, --debug-overlay and --session are for the window".to_owned(),
            ));
        }
        match (self.serve.clone(), pictured) {
            (Some(_), false) if self.still => Err(CliError::Usage(
                "--still is for the window; a headless server moves as tests do".to_owned(),
            )),
            (Some(serve), false) => Ok(Mode::Serve(serve)),
            (None, true) => Ok(Mode::Picture(Picture {
                png: self.png.clone(),
                tree: self.tree.clone(),
                stats: self.stats.clone(),
                scene: self.scene.clone(),
                poses: self.poses.clone(),
                lint: self.lint_request()?,
                tape: self.tape_request()?,
            })),
            _ => Err(CliError::Usage("choose --png FILE or one of --stdio, --mcp".to_owned())),
        }
    }

    fn headless_mode(&self) -> Result<Mode, CliError> {
        let for_window = self.gui || self.debug_overlay || self.still || self.session.is_some();
        let alone = !for_window && self.png.is_none() && self.serve.is_none();
        match &self.control {
            Some(endpoint) if alone => Ok(Mode::Serve(Serve::At(endpoint.clone()))),
            _ => Err(CliError::Usage(
                "--headless goes with --control SOCKET|127.0.0.1:PORT alone; --stdio, --mcp and --png need no window \
                 anyway"
                    .to_owned(),
            )),
        }
    }

    /// The tape `--tape FILE [--tape-input JSON] [--tape-ms N]` asks for.
    pub fn tape_request(&self) -> Result<Option<TapeRequest>, CliError> {
        match &self.tape {
            Some(path) => Ok(Some(TapeRequest {
                path: path.clone(),
                input: self.tape_input.clone(),
                until_ms: self.tape_ms.unwrap_or(TAPE_MS),
                strip: self.tape_strip.clone(),
            })),
            None if self.tape_input.is_some() || self.tape_ms.is_some() || self.tape_strip.is_some() => Err(
                CliError::Usage("--tape-input, --tape-ms and --tape-strip go with --tape FILE".to_owned()),
            ),
            None => Ok(None),
        }
    }

    /// The checks `--lint desktop|phone [--fit]` asks for.
    pub fn lint_request(&self) -> Result<Option<LintRequest>, CliError> {
        if self.fit && self.lint.is_none() {
            return Err(CliError::Usage("--fit goes with --lint desktop|phone".to_owned()));
        }
        Ok(self.lint.map(|rules| LintRequest { rules, fit: self.fit }))
    }

    /// The options of a window as the command line asks for it: `--window-mode` and `--unscaled`. The rest is the
    /// application's: `WindowOptions { title, control, debug_overlay, ..common.window_options() }`.
    pub fn window_options(&self) -> WindowOptions {
        WindowOptions {
            mode: self.window_mode,
            unscaled: self.unscaled,
            still: self.still,
            session_file: self.session.clone(),
            theme_file: match &self.theme {
                Some(ThemeArg::File(path)) => Some(path.clone()),
                _ => None,
            },
            ..WindowOptions::default()
        }
    }

    /// The theme asked for, dark by default; a theme file that does not load is a usage error with its problems.
    pub fn theme(&self) -> Result<ThemeChoice, CliError> {
        self.theme
            .as_ref()
            .map_or_else(|| Ok(Theme::dark().into()), ThemeArg::choice)
    }

    /// The theme asked for, of an application that has its own look in light and dark (`zelazo_theme::load_choice` of a
    /// file with `[light]` and `[dark]`): `own` as the system prefers without `--theme` and with `--theme system`, its
    /// one variant with `light`, `dark` or, when it has one, `high_contrast`. A theme without the application's tokens would leave parts of it unpainted, so
    /// the other built-in ones are refused; a file is the user's own affair.
    pub fn theme_of(&self, own: &ThemeChoice) -> Result<ThemeChoice, CliError> {
        match &self.theme {
            None | Some(ThemeArg::System) => Ok(own.clone()),
            Some(ThemeArg::SystemAccent) => Ok(own.clone().following_accent()),
            Some(ThemeArg::Builtin(Builtin::Light)) => Ok(own.pick(Some(Scheme::Light), false).clone().into()),
            Some(ThemeArg::Builtin(Builtin::Dark)) => Ok(own.pick(Some(Scheme::Dark), false).clone().into()),
            Some(ThemeArg::Builtin(Builtin::HighContrast)) if own.high_contrast().is_some() => {
                Ok(own.pick(None, true).clone().into())
            }
            Some(ThemeArg::Builtin(other)) => Err(CliError::Usage(format!(
                "--theme {}: this application has only a light and a dark look",
                other.as_str()
            ))),
            Some(file @ ThemeArg::File(_)) => file.choice(),
        }
    }
}

/// Serves the control protocol without a window: on stdin and stdout until stdin ends, at an endpoint until the
/// process is killed.
pub fn serve<A: App>(mut server: Server<A>, how: Serve) -> Result<(), CliError> {
    crate::preferences::apply_environment(server.harness_mut());
    let (input, output) = (|| io::stdin().lock(), || io::stdout().lock());
    match how {
        Serve::Lines => serve_lines(&mut server, input(), output())?,
        Serve::Mcp => serve_mcp(&mut McpServer::new(server), input(), output())?,
        Serve::At(endpoint) => serve_socket(&mut server, &endpoint, None)?,
    }
    Ok(())
}

/// What `--session-summary FILE` prints.
pub fn session_summary(path: &Path) -> Result<String, CliError> {
    let file = std::fs::File::open(path).map_err(|error| CliError::App(format!("{}: {error}", path.display())))?;
    zelazo_test::SessionSummary::read(io::BufReader::new(file))
        .map(|summary| summary.to_string())
        .map_err(|error| CliError::App(format!("{}: {error}", path.display())))
}

#[path = "cli_explore.rs"]
mod explore_cli;

pub use explore_cli::{Data, ExploreFlag, ExploreRequest, explore, explore_shrinking};

pub use crate::preferences::apply_environment;

#[path = "cli_ask.rs"]
mod ask_cli;

pub use ask_cli::{AskRequest, ask};

#[path = "cli_picture.rs"]
mod picture_cli;

pub use picture_cli::{LintRequest, Picture, TAPE_MS, TapeRequest, lint, motion_extras, picture};

#[path = "cli_screens.rs"]
mod screens_cli;

pub use screens_cli::{ScreenDefaults, Screens, ScreensFlag};

#[path = "cli_film.rs"]
mod film_cli;

pub use film_cli::{FILM_NEEDS_REPLAY, film, film_plain};
pub use zelazo_film::{FilmRequest, FilmTask};

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
