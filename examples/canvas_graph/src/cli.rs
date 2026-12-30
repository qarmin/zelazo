use zelazo_protocol::Server;
use zelazo_shell::{
    WindowOptions,
    cli::{self, CliError, Common, Mode},
    run_app,
};
use zelazo_test::Harness;

use crate::{Editor, graph::Graph};

pub const USAGE: &str = "usage:
  canvas_graph [--gui] [--stdio | --control SOCKET|127.0.0.1:PORT] [--debug-overlay] [--window WxH]
    a node graph: drag the cards, press an output port and then a node to connect them, Delete removes
  canvas_graph --png FILE [--window WxH]    one picture of the sample graph
  canvas_graph --stdio | --mcp | --headless --control SOCKET|127.0.0.1:PORT [--window WxH]    control protocol on stdin and stdout, or at a socket
  canvas_graph --ask SOCKET|127.0.0.1:PORT METHOD [JSON]...    requests to a running one, its answers as text (`hello` lists the methods)
  canvas_graph --explore SEED [--explore-steps N] [--explore-report DIR] [--explore-deny KEY]...    the explorer without a window: only what a user can reach, checked after every step";

/// Runs the command line; the result is what to print, empty when stdout carried the protocol.
pub fn run(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    run_parsed(args).map_err(|error| error.with_usage(USAGE))
}

fn run_parsed(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    let common = Common::parse(args)?;
    if common.help {
        return Ok(USAGE.to_owned());
    }
    let size = common.size.unwrap_or((780, 600));
    let theme = common.theme()?;
    let sample = || Editor::new(Graph::sample());
    let harness = || Harness::new(sample()).size(size.0, size.1).theme_choice(theme.clone());
    match common.mode()? {
        Mode::Window { control, debug_overlay } => {
            let window = WindowOptions {
                title: "zelazo graph".to_owned(),
                control,
                debug_overlay,
                ..common.window_options()
            };
            run_app(sample(), window, move |harness| {
                Server::new(harness.size(size.0, size.1).theme_choice(theme.clone())).with_replay(sample)
            })?;
            Ok(String::new())
        }
        Mode::Serve(how) => {
            let server = Server::new(harness()).with_replay(sample);
            cli::serve(server, how).map(|()| String::new())
        }
        Mode::Picture(path) => cli::picture(harness(), &path),
        Mode::Explore(request) => cli::explore_shrinking(harness, &request, cli::Data::Mock),
        Mode::Film(request) => cli::film_plain(harness, &request),
        Mode::Ask(request) => cli::ask(&request),
        Mode::SessionSummary(path) => cli::session_summary(&path),
    }
}
