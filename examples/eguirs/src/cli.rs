use zelazo_protocol::Server;
use zelazo_shell::{
    WindowOptions,
    cli::{self, CliError, Common, Mode},
    run_app,
};
use zelazo_test::Harness;

use crate::{EguiRs, demos::Demo};

const DEMO_FLAG: &str = "--demo";

pub const USAGE: &str = "usage:
  eguirs [--gui] [--demo KEY] [--theme dark|light|neon|high_contrast|system|FILE.toml] [--stdio | --control SOCKET|127.0.0.1:PORT] [--debug-overlay] [--window WxH]
    the demo of egui.rs rebuilt with zelazo widgets (zelazors), to compare the two
  eguirs --png FILE [--theme NAME] [--window WxH]    one picture
  eguirs --stdio | --mcp | --headless --control SOCKET|127.0.0.1:PORT [--theme NAME] [--window WxH]    control protocol on stdin and stdout, or at a socket
  eguirs --ask SOCKET|127.0.0.1:PORT METHOD [JSON]...    requests to a running one, its answers as text (`hello` lists the methods)
  eguirs --explore SEED [--explore-steps N] [--explore-report DIR] [--explore-deny KEY]...    the explorer without a window";

const DEFAULT_SIZE: (u32, u32) = (1100, 760);

/// Runs the command line; the result is what to print, empty when stdout carried the protocol.
pub fn run(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    run_parsed(args).map_err(|error| error.with_usage(USAGE))
}

fn run_parsed(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    let mut args = args.into_iter();
    let mut common = Common::default();
    let mut demo = None;
    while let Some(arg) = args.next() {
        if arg == DEMO_FLAG {
            let key: String = cli::parsed(&arg, &mut args)?;
            demo = Some(Demo::from_key(&key).ok_or_else(|| CliError::Usage(format!("no demo {key}")))?);
        } else if !common.take(&arg, &mut args)? {
            return Err(CliError::Usage(format!("unknown option {arg}")));
        }
    }
    if common.help {
        return Ok(USAGE.to_owned());
    }
    let size = common.size.unwrap_or(DEFAULT_SIZE);
    let theme = common.theme()?;
    let app = move || demo.map_or_else(EguiRs::new, EguiRs::showing);
    let harness = || Harness::new(app()).size(size.0, size.1).theme_choice(theme.clone());
    match common.mode()? {
        Mode::Window { control, debug_overlay } => {
            let window = WindowOptions {
                title: "zelazors".to_owned(),
                control,
                debug_overlay,
                ..common.window_options()
            };
            run_app(app(), window, move |harness| {
                Server::new(harness.size(size.0, size.1).theme_choice(theme))
            })?;
            Ok(String::new())
        }
        Mode::Serve(how) => cli::serve(Server::new(harness()), how).map(|()| String::new()),
        Mode::Picture(path) => cli::picture(harness(), &path),
        Mode::Explore(request) => cli::explore_shrinking(harness, &request, cli::Data::Mock),
        Mode::Film(request) => cli::film_plain(harness, &request),
        Mode::Ask(request) => cli::ask(&request),
        Mode::SessionSummary(path) => cli::session_summary(&path),
    }
}
