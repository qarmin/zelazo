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
use zelazo_protocol::{
    InputDto, McpServer, Method, PosesParams, SampleParams, SampleResult, Server, serve_lines, serve_mcp,
};
use zelazo_test::Harness;
use zelazo_theme::{Builtin, Theme};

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
        Stdio => "--stdio",
        Mcp => "--mcp",
        Gui => "--gui",
        DebugOverlay => "--debug-overlay",
        Control => "--control",
        Theme => "--theme",
        WindowMode => "--window-mode",
        Unscaled => "--unscaled",
        Still => "--still",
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
                    CliError::Usage(format!("--theme {}: {}", path.display(), problems_text(&problems)))
                }),
        }
    }
}

/// Diagnostics one to a line, for a person at a terminal.
fn problems_text(problems: &zelazo_ir::Diagnostics) -> String {
    let lines: Vec<String> = problems
        .iter()
        .map(|problem| match &problem.hint {
            Some(hint) => format!("{} {} ({hint})", problem.code, problem.message),
            None => format!("{} {}", problem.code, problem.message),
        })
        .collect();
    lines.join("\n")
}

/// How the control protocol is served: JSON-RPC lines or MCP, both on stdin and stdout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Serve {
    Lines,
    Mcp,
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
}

/// The files `--png FILE [--tree FILE] [--scene FILE] [--poses STEM] [--tape FILE]` asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub png: PathBuf,
    /// The tree of the pictured frame as JSON: what a comparison of two versions of a screen reads.
    pub tree: Option<PathBuf>,
    /// The numbers of the pictured frame (`stats.json`): commands, solved and placed nodes, diagnostics.
    pub stats: Option<PathBuf>,
    /// The display list of the pictured frame with its pictures, for `just replay`.
    pub scene: Option<PathBuf>,
    /// `<stem>.png` and `<stem>.json`: every interactive node hovered, pressed and focused (the protocol's `poses`).
    pub poses: Option<PathBuf>,
    pub tape: Option<TapeRequest>,
}

impl From<&str> for Picture {
    fn from(png: &str) -> Self {
        Self {
            png: PathBuf::from(png),
            tree: None,
            stats: None,
            scene: None,
            poses: None,
            tape: None,
        }
    }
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

/// One second: longer than any motion of the stock themes.
pub const TAPE_MS: u64 = 1000;
const TAPE_STEP_MS: u64 = 16;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Common {
    pub size: Option<(u32, u32)>,
    pub png: Option<PathBuf>,
    /// Where `--png` also writes the tree of the pictured frame (`tree.json`).
    pub tree: Option<PathBuf>,
    pub stats: Option<PathBuf>,
    pub scene: Option<PathBuf>,
    pub poses: Option<PathBuf>,
    pub tape: Option<PathBuf>,
    pub tape_input: Option<String>,
    pub tape_ms: Option<u64>,
    pub tape_strip: Option<PathBuf>,
    pub serve: Option<Serve>,
    pub gui: bool,
    pub control: Option<zelazo_protocol::Endpoint>,
    pub debug_overlay: bool,
    pub theme: Option<ThemeArg>,
    pub window_mode: WindowMode,
    pub unscaled: bool,
    /// The window opens still (`ViewCx::still`); a picture is always still.
    pub still: bool,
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
            Flag::Tape => self.tape = Some(PathBuf::from(value(arg, rest)?)),
            Flag::TapeInput => self.tape_input = Some(value(arg, rest)?),
            Flag::TapeMs => self.tape_ms = Some(parsed(arg, rest)?),
            Flag::TapeStrip => self.tape_strip = Some(PathBuf::from(value(arg, rest)?)),
            Flag::Stdio => self.serve = Some(Serve::Lines),
            Flag::Mcp => self.serve = Some(Serve::Mcp),
            Flag::Gui => self.gui = true,
            Flag::DebugOverlay => self.debug_overlay = true,
            Flag::Control => {
                let endpoint = zelazo_protocol::Endpoint::parse(value(arg, rest)?.as_ref());
                self.control = Some(endpoint.map_err(|error| CliError::Usage(format!("--control: {error}")))?);
            }
            Flag::Theme => self.theme = Some(parsed(arg, rest)?),
            Flag::WindowMode => self.window_mode = parsed(arg, rest)?,
            Flag::Unscaled => self.unscaled = true,
            Flag::Still => self.still = true,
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
            return Err(CliError::Usage(format!("{flag} FILE goes with --png FILE")));
        }
        if self.tape.is_none() && (self.tape_input.is_some() || self.tape_ms.is_some()) {
            return Err(CliError::Usage(
                "--tape-input and --tape-ms go with --tape FILE".to_owned(),
            ));
        }
        if self.gui || (self.serve.is_none() && self.png.is_none()) {
            let control = match (&self.control, self.serve, &self.png) {
                (Some(endpoint), None, None) => Some(Control::Socket(endpoint.clone())),
                (None, Some(Serve::Lines), None) => Some(Control::Stdio),
                (None, None, None) => None,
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
        if self.control.is_some() || self.debug_overlay {
            return Err(CliError::Usage(
                "--control and --debug-overlay are for the window".to_owned(),
            ));
        }
        match (self.serve, &self.png) {
            (Some(_), None) if self.still => Err(CliError::Usage(
                "--still is for the window; a headless server moves as tests do".to_owned(),
            )),
            (Some(serve), None) => Ok(Mode::Serve(serve)),
            (_, Some(path)) if self.serve.is_none() => Ok(Mode::Picture(Picture {
                png: path.clone(),
                tree: self.tree.clone(),
                stats: self.stats.clone(),
                scene: self.scene.clone(),
                poses: self.poses.clone(),
                tape: self.tape_request()?,
            })),
            _ => Err(CliError::Usage("choose --png FILE or one of --stdio, --mcp".to_owned())),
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

    /// The options of a window as the command line asks for it: `--window-mode` and `--unscaled`. The rest is the
    /// application's: `WindowOptions { title, control, debug_overlay, ..common.window_options() }`.
    pub fn window_options(&self) -> WindowOptions {
        WindowOptions {
            mode: self.window_mode,
            unscaled: self.unscaled,
            still: self.still,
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
}

/// Serves the control protocol on stdin and stdout until stdin ends.
pub fn serve<A: App>(server: Server<A>, how: Serve) -> Result<(), CliError> {
    let (input, output) = (io::stdin().lock(), io::stdout().lock());
    match how {
        Serve::Lines => serve_lines(&mut { server }, input, output)?,
        Serve::Mcp => serve_mcp(&mut McpServer::new(server), input, output)?,
    }
    Ok(())
}

/// Writes one picture of the harness, and the tree, the numbers, the pose sheet and the animation tape of that
/// frame when they were asked for; says where. The picture, tree, numbers and poses are still (`ViewCx::still`);
/// the tape is not, since recording what moves by itself is what it is for.
pub fn picture<A: App>(mut harness: Harness<A>, picture: &Picture) -> Result<String, CliError> {
    harness.set_still(true);
    std::fs::write(&picture.png, harness.png()?)?;
    if let Some(path) = &picture.tree {
        std::fs::write(path, json_text(&harness.tree()?)?)?;
    }
    if let Some(path) = &picture.stats {
        std::fs::write(path, json_text(&harness.stats()?)?)?;
    }
    if let Some(path) = &picture.scene {
        harness.save_scene(path)?;
    }
    motion_extras(harness, picture.poses.as_deref(), picture.tape.as_ref())?;
    Ok(format!("wrote {}", picture.png.display()))
}

/// The pose sheet (`<stem>.png`, `<stem>.json`) and the animation tape of the screen in `harness`, when asked for: for
/// an application that writes its picture its own way.
pub fn motion_extras<A: App>(
    harness: Harness<A>,
    poses: Option<&Path>,
    tape: Option<&TapeRequest>,
) -> Result<(), CliError> {
    if poses.is_none() && tape.is_none() {
        return Ok(());
    }
    let mut server = Server::new(harness);
    if let Some(path) = poses {
        let params = PosesParams {
            path: Some(path.to_string_lossy().into_owned()),
            brief: true,
            ..PosesParams::default()
        };
        call(&mut server, Method::Poses, &params)?;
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
    Ok(())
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

#[path = "cli_explore.rs"]
mod explore_cli;

pub use explore_cli::{Data, ExploreFlag, ExploreRequest, explore, explore_shrinking};

#[path = "cli_film.rs"]
mod film_cli;

pub use film_cli::{FILM_NEEDS_REPLAY, film, film_plain};
pub use zelazo_film::{FilmRequest, FilmTask};

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
