use zelazo_protocol::Server;
use zelazo_shell::{
    WindowOptions,
    cli::{self, CliError, Common, Mode},
    run_app,
};
use zelazo_test::Harness;

use crate::Notes;

pub const USAGE: &str = "usage:
  editor [--gui] [--stdio | --control SOCKET|127.0.0.1:PORT] [--debug-overlay] [--window WxH]
    the editor in a window; the control protocol can drive it; F12 shows what was repainted and how long it took,
    --debug-overlay starts with that shown
  editor --png FILE [--window WxH]    one picture of the editor
  editor --stdio | --mcp [--window WxH]    control protocol (JSON-RPC, one JSON message per line) on stdin and stdout
  editor --explore SEED [--explore-steps N] [--explore-report DIR] [--explore-deny KEY]...    the explorer without a window: only what a user can reach, checked after every step";

/// Runs the command line; the result is what to print, empty when stdout carried the protocol.
pub fn run(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    run_parsed(args).map_err(|error| error.with_usage(USAGE))
}

fn run_parsed(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    let common = Common::parse(args)?;
    if common.help {
        return Ok(USAGE.to_owned());
    }
    let size = common.size.unwrap_or((760, 520));
    match common.mode()? {
        Mode::Window { control, debug_overlay } => {
            let options = WindowOptions {
                title: "zelazo editor".to_owned(),
                control,
                debug_overlay,
                ..common.window_options()
            };
            run_app(Notes::default(), options, |harness| {
                Server::new(harness.size(size.0, size.1))
            })?;
            Ok(String::new())
        }
        Mode::Serve(how) => {
            cli::serve(Server::new(Harness::new(Notes::default()).size(size.0, size.1)), how).map(|()| String::new())
        }
        Mode::Picture(path) => cli::picture(Harness::new(Notes::default()).size(size.0, size.1), &path),
        Mode::Explore(request) => cli::explore_shrinking(
            || Harness::new(Notes::default()).size(size.0, size.1),
            &request,
            cli::Data::Mock,
        ),
        Mode::Film(request) => cli::film_plain(|| Harness::new(Notes::default()).size(size.0, size.1), &request),
    }
}
