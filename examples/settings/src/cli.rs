use std::path::PathBuf;

use zelazo_protocol::{McpServer, Server, serve_lines, serve_mcp};
use zelazo_shell::{
    Control, Shell, WindowOptions,
    cli::{self, AskRequest, Common, ExploreRequest, LintRequest, Serve, TapeRequest},
};
use zelazo_test::{Harness, HarnessError};
use zelazo_theme::{Builtin, Theme};

use crate::{
    app::Settings,
    screens::{WINDOW, registry, state_harness},
    service::Profile,
};

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("{0}")]
    Usage(String),
    #[error("no screen state {0:?}; run with --list to see them")]
    UnknownScreen(String),
    #[error(transparent)]
    Harness(#[from] HarnessError),
    #[error("cannot write {path}: {reason}")]
    Write { path: PathBuf, reason: String },
    #[error("the control connection failed: {0}")]
    Serve(#[from] std::io::Error),
    #[error(transparent)]
    Window(#[from] zelazo_shell::ShellError),
}

impl From<cli::CliError> for CliError {
    fn from(error: cli::CliError) -> Self {
        Self::Usage(error.to_string())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ServeMode {
    Stdio,
    Mcp,
    Socket(zelazo_protocol::Endpoint),
}

#[derive(Debug, PartialEq)]
pub enum Command {
    Serve {
        mode: ServeMode,
        screen: Option<String>,
        theme: Builtin,
        window: (u32, u32),
    },
    /// The application in a window, with the control protocol next to it when a mode is given.
    Gui {
        control: Option<ServeMode>,
        screen: Option<String>,
        theme: Builtin,
        window: (u32, u32),
        debug_overlay: bool,
    },
    /// The explorer from the start screen or a screen state, without a window.
    Explore {
        request: ExploreRequest,
        screen: Option<String>,
        theme: Builtin,
        window: (u32, u32),
    },
    /// Requests to a settings window or server that already runs.
    Ask(AskRequest),
    Help,
    List,
    /// Every screen state in every built-in theme, at 1 and at `scale` pixels a unit when that is another.
    CaptureAll {
        directory: PathBuf,
        window: (u32, u32),
        scale: f32,
    },
    Screen {
        id: String,
        theme: Builtin,
        window: (u32, u32),
        scale: f32,
        png: Option<PathBuf>,
        tree: Option<PathBuf>,
        stats: Option<PathBuf>,
        scene: Option<PathBuf>,
        poses: Option<PathBuf>,
        lint: Option<LintRequest>,
        tape: Option<TapeRequest>,
    },
}

pub const USAGE: &str = "usage:
  settings --list
  settings --screen <screen>__<state> [--theme dark|light|neon|high_contrast] [--locale pl|en|pseudo] [--window WxH] [--scale S] [--png FILE] [--tree FILE] [--stats FILE] [--scene FILE] [--poses STEM] [--lint desktop|phone [--fit]] [--tape FILE [--tape-input JSON] [--tape-ms N]]
  settings ... [--latency MS] [--fail-rate 0..1]    delay and share of errors of the save service, for every mode below
  settings --capture-all DIR [--window WxH] [--scale S]    every state in every theme, also at S pixels a unit
  settings --explore SEED [--explore-steps N] [--explore-report DIR] [--explore-deny KEY]... [--explore-only KEY]... [--screen <screen>__<state>] [--theme NAME] [--window WxH]
    the explorer (zelazo_test::Explore) without a window: only what a user can reach, checked after every step
  settings --stdio | --mcp | --control SOCKET|127.0.0.1:PORT [--screen <screen>__<state>] [--theme dark|light|neon|high_contrast] [--locale pl|en|pseudo] [--window WxH]
    control protocol (JSON-RPC, one JSON message per line) on stdin and stdout, the same over MCP, or on a Unix socket or a loopback TCP port
  settings --ask SOCKET|127.0.0.1:PORT METHOD [JSON]...    requests to a running one, its answers as text (`hello` lists the methods)
  settings [--gui] [--stdio | --control SOCKET|127.0.0.1:PORT] [--debug-overlay] [--screen <screen>__<state>] [--theme dark|light|neon|high_contrast] [--locale pl|en|pseudo] [--window WxH]
    the application in a window; with --stdio or --control the same protocol drives the window; F12 shows what was
    repainted and how long it took, --debug-overlay starts with that shown";

zelazo_ir::named_enum! {
    /// The options only this example has; the shared ones are [`Common`]'s.
    enum Flag: "option" {
        List => "--list",
        Screen => "--screen",
        Locale => "--locale",
        CaptureAll => "--capture-all",
        Scale => "--scale",
        Latency => "--latency",
        FailRate => "--fail-rate",
    }
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, CliError> {
    let mut args = args.into_iter();
    let mut common = Common::default();
    let (mut id, mut capture, mut list, mut scale) = (None, None, false, 1.0_f32);
    let (mut latency, mut fail_rate) = (0_u64, 0.0_f64);
    while let Some(arg) = args.next() {
        if common.take(&arg, &mut args)? {
            continue;
        }
        match cli::own::<Flag>(&arg)? {
            Flag::List => list = true,
            Flag::Screen => id = Some(cli::value(&arg, &mut args)?),
            Flag::Locale => {
                let locale = cli::value(&arg, &mut args)?;
                if !crate::tr::set_default_locale(&locale) {
                    return Err(CliError::Usage(format!(
                        "{locale:?} is not one of {:?}",
                        crate::tr::LOCALES
                    )));
                }
            }
            Flag::CaptureAll => capture = Some(PathBuf::from(cli::value(&arg, &mut args)?)),
            Flag::Latency => latency = cli::parsed(&arg, &mut args)?,
            Flag::FailRate => fail_rate = cli::parsed(&arg, &mut args)?,
            Flag::Scale => {
                scale = cli::parsed(&arg, &mut args)?;
                if !(scale.is_finite() && (0.5..=4.0).contains(&scale)) {
                    return Err(CliError::Usage(format!("--scale {scale}: from 0.5 to 4 pixels a unit")));
                }
            }
        }
    }
    if common.help {
        return Ok(Command::Help);
    }
    if let Some(request) = common.ask {
        return Ok(Command::Ask(request));
    }
    Profile::new(latency, fail_rate)
        .ok_or_else(|| CliError::Usage(format!("--fail-rate {fail_rate}: from 0 to 1")))?
        .make_current();
    let tape = common.tape_request()?;
    let theme = match common.theme {
        None => Builtin::Dark,
        Some(cli::ThemeArg::Builtin(which)) => which,
        Some(cli::ThemeArg::System | cli::ThemeArg::SystemAccent | cli::ThemeArg::File(_)) => {
            return Err(CliError::Usage(
                "a screen state is pictured in a built-in theme; --theme takes dark, light or neon here".to_owned(),
            ));
        }
    };
    let lint = common.lint_request()?;
    let (window, png, tree, stats, scene, poses) = (
        common.size.unwrap_or(WINDOW),
        common.png,
        common.tree,
        common.stats,
        common.scene,
        common.poses,
    );
    let serve = match (common.serve, common.control) {
        (None, None) => None,
        (Some(Serve::Lines), None) => Some(ServeMode::Stdio),
        (Some(Serve::Mcp), None) => Some(ServeMode::Mcp),
        (Some(Serve::At(path)), None) | (None, Some(path)) => Some(ServeMode::Socket(path)),
        (Some(_), Some(_)) => {
            return Err(CliError::Usage("choose one of --stdio, --mcp, --control".to_owned()));
        }
    };
    let alone = !(list
        || capture.is_some()
        || png.is_some()
        || tree.is_some()
        || stats.is_some()
        || scene.is_some()
        || poses.is_some()
        || lint.is_some()
        || tape.is_some());
    if common.explore.given() {
        if common.gui || serve.is_some() || !alone {
            return Err(CliError::Usage(
                "--explore takes --screen, --theme and --window, nothing else".to_owned(),
            ));
        }
        return Ok(Command::Explore {
            request: common.explore,
            screen: id,
            theme,
            window,
        });
    }
    if common.gui {
        if !alone || serve == Some(ServeMode::Mcp) {
            return Err(CliError::Usage(
                "--gui takes --stdio or --control, --screen, --theme and --window".to_owned(),
            ));
        }
        return Ok(Command::Gui {
            control: serve,
            screen: id,
            theme,
            window,
            debug_overlay: common.debug_overlay,
        });
    }
    if common.debug_overlay {
        return Err(CliError::Usage("--debug-overlay needs --gui".to_owned()));
    }
    if let Some(mode) = serve {
        if !alone {
            return Err(CliError::Usage(
                "--stdio, --mcp and --control cannot be combined with other commands".to_owned(),
            ));
        }
        return Ok(Command::Serve {
            mode,
            screen: id,
            theme,
            window,
        });
    }
    match (list, capture, id) {
        (true, None, None) => Ok(Command::List),
        (false, Some(directory), None) => Ok(Command::CaptureAll {
            directory,
            window,
            scale,
        }),
        (false, None, Some(id)) => Ok(Command::Screen {
            id,
            theme,
            window,
            scale,
            png,
            tree,
            stats,
            scene,
            poses,
            lint,
            tape,
        }),
        // Nothing asked: the application in its window, as `--gui`.
        (false, None, None) => Ok(Command::Gui {
            control: None,
            screen: None,
            theme,
            window,
            debug_overlay: false,
        }),
        _ => Err(CliError::Usage(
            "--list, --screen and --capture-all cannot be combined".to_owned(),
        )),
    }
}

fn start_harness(screen: Option<&str>, theme: Builtin, window: (u32, u32)) -> Result<Harness<Settings>, CliError> {
    let theme = Theme::builtin(theme);
    let Some(id) = screen else {
        return Ok(Harness::new(Settings::default()).theme(theme).size(window.0, window.1));
    };
    let (name, state) = id
        .split_once("__")
        .ok_or_else(|| CliError::UnknownScreen(id.to_owned()))?;
    state_harness(name, state, theme, window)?.ok_or_else(|| CliError::UnknownScreen(id.to_owned()))
}

/// Serves the control protocol until the controller disconnects; prints nothing, because stdout carries the protocol.
fn serve(mode: &ServeMode, screen: Option<&str>, theme: Builtin, window: (u32, u32)) -> Result<String, CliError> {
    let server = Server::new(start_harness(screen, theme, window)?)
        .with_registry(registry()?)
        .with_replay(Settings::default);
    match mode {
        ServeMode::Stdio => {
            let mut server = server;
            serve_lines(&mut server, std::io::stdin().lock(), std::io::stdout().lock())?;
        }
        ServeMode::Mcp => {
            let mut server = McpServer::new(server);
            serve_mcp(&mut server, std::io::stdin().lock(), std::io::stdout().lock())?;
        }
        ServeMode::Socket(endpoint) => {
            let mut server = server;
            zelazo_protocol::serve_socket(&mut server, endpoint, None)?;
        }
    }
    Ok(String::new())
}

fn gui(
    control: Option<ServeMode>,
    screen: Option<&str>,
    theme: Builtin,
    window: (u32, u32),
    debug_overlay: bool,
) -> Result<String, CliError> {
    let server = Server::new(start_harness(screen, theme, window)?)
        .with_registry(registry()?)
        .with_replay(Settings::default);
    let options = WindowOptions {
        title: "zelazo settings".to_owned(),
        control: control.map(|mode| match mode {
            ServeMode::Socket(path) => Control::Socket(path),
            ServeMode::Stdio | ServeMode::Mcp => Control::Stdio,
        }),
        debug_overlay,
        ..WindowOptions::default()
    };
    Shell::new()?.run(server, options)?;
    Ok(String::new())
}

fn write(path: &PathBuf, bytes: &[u8]) -> Result<(), CliError> {
    let fail = |reason: String| CliError::Write {
        path: path.clone(),
        reason,
    };
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|error| fail(error.to_string()))?;
    }
    std::fs::write(path, bytes).map_err(|error| fail(error.to_string()))
}

/// Runs a command and returns the text to print.
pub fn run(command: Command) -> Result<String, CliError> {
    match command {
        Command::Help => Ok(USAGE.to_owned()),
        Command::Ask(request) => Ok(cli::ask(&request)?),
        Command::Explore {
            request,
            screen,
            theme,
            window,
        } => {
            start_harness(screen.as_deref(), theme, window)?;
            let build = || {
                start_harness(screen.as_deref(), theme, window)
                    .unwrap_or_else(|_| Harness::new(Settings::default()).theme(Theme::builtin(theme)))
            };
            Ok(cli::explore_shrinking(build, &request, cli::Data::Mock)?)
        }
        Command::Gui {
            control,
            screen,
            theme,
            window,
            debug_overlay,
        } => {
            crate::tr::follow_system();
            gui(control, screen.as_deref(), theme, window, debug_overlay)
        }
        Command::Serve {
            mode,
            screen,
            theme,
            window,
        } => serve(&mode, screen.as_deref(), theme, window),
        Command::List => Ok(registry()?
            .names()
            .iter()
            .map(|(screen, state)| format!("{screen}__{state}"))
            .collect::<Vec<_>>()
            .join("\n")),
        Command::CaptureAll {
            directory,
            window,
            scale,
        } => {
            let scales: &[f32] = if scale.to_bits() == 1.0_f32.to_bits() {
                &[1.0]
            } else {
                &[1.0, scale]
            };
            let manifest = registry()?.capture_all(
                &Builtin::ALL
                    .iter()
                    .map(|which| Theme::builtin(*which))
                    .collect::<Vec<_>>(),
                scales,
                window,
                &directory,
            )?;
            let problems: usize = manifest.shots.iter().map(|shot| shot.errors + shot.warnings).sum();
            Ok(format!(
                "{} screenshots written to {} ({problems} diagnostics)",
                manifest.shots.len(),
                directory.display()
            ))
        }
        Command::Screen {
            id,
            theme,
            window,
            scale,
            png,
            tree,
            stats,
            scene,
            poses,
            lint,
            tape,
        } => {
            let (screen, state) = id.split_once("__").ok_or_else(|| CliError::UnknownScreen(id.clone()))?;
            let registry = registry()?;
            let case = registry
                .find(screen, state)
                .ok_or_else(|| CliError::UnknownScreen(id.clone()))?;
            let captured = case.shoot(&Theme::builtin(theme), window, scale)?;
            for (path, bytes) in [
                (&png, captured.png.as_slice()),
                (&tree, captured.tree_json.as_bytes()),
                (&stats, captured.stats_json.as_bytes()),
            ] {
                if let Some(path) = path {
                    write(path, bytes)?;
                }
            }
            if let Some(path) = &scene {
                let mut harness = state_harness(screen, state, Theme::builtin(theme), window)?
                    .ok_or_else(|| CliError::UnknownScreen(id.clone()))?;
                harness.set_scale(scale);
                harness.resize(
                    (window.0 as f32 * scale).round() as u32,
                    (window.1 as f32 * scale).round() as u32,
                );
                harness.save_scene(path)?;
            }
            let mut told = if let Some(request) = lint {
                let mut harness = state_harness(screen, state, Theme::builtin(theme), window)?
                    .ok_or_else(|| CliError::UnknownScreen(id.clone()))?;
                format!("\n{}", cli::lint(&mut harness, request)?)
            } else {
                String::new()
            };
            if poses.is_some() || tape.is_some() {
                let harness = state_harness(screen, state, Theme::builtin(theme), window)?
                    .ok_or_else(|| CliError::UnknownScreen(id.clone()))?;
                for fault in cli::motion_extras(harness, poses.as_deref(), tape.as_ref())? {
                    told.push('\n');
                    told.push_str(&fault);
                }
            }
            Ok(format!(
                "{id} ({theme}): {} diagnostics{told}",
                captured.diagnostics.len()
            ))
        }
    }
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
