use std::path::PathBuf;

use zelazo_protocol::Server;
use zelazo_shell::{
    WindowOptions,
    cli::{self, CliError, Common, Mode},
    run_app,
};
use zelazo_test::Harness;

use crate::{
    LogViewer, Msg,
    feed::{Feed, Line, synthetic_line},
};

pub const USAGE: &str = "usage:
  log_viewer [--gui] [FILE | --rate N] [--stdio | --control SOCKET|127.0.0.1:PORT] [--debug-overlay] [--window WxH]
    FILE as it grows (like tail -f), or a made-up service writing N lines every 100 ms (default 20)
  log_viewer --png FILE [--lines N] [--window WxH]    one picture of N made-up lines (default 500)
  log_viewer --stdio | --mcp | --headless --control SOCKET|127.0.0.1:PORT [--lines N] [--window WxH]    control protocol on stdin and stdout, or at a socket
  log_viewer --ask SOCKET|127.0.0.1:PORT METHOD [JSON]...    requests to a running one, its answers as text (`hello` lists the methods)
  log_viewer --explore SEED [--explore-steps N] [--explore-report DIR] [--explore-deny KEY]...    the explorer without a window: only what a user can reach, checked after every step";

zelazo_ir::named_enum! {
    /// The log viewer's own options; the shared ones are [`Common`]'s, and anything else is the file to follow.
    enum Flag: "option" {
        Rate => "--rate",
        Lines => "--lines",
    }
}

struct Options {
    common: Common,
    file: Option<PathBuf>,
    rate: Option<u64>,
    lines: Option<u64>,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, CliError> {
    let mut args = args.into_iter();
    let mut options = Options {
        common: Common::default(),
        file: None,
        rate: None,
        lines: None,
    };
    while let Some(arg) = args.next() {
        if options.common.take(&arg, &mut args)? {
            continue;
        }
        if !arg.starts_with("--") {
            options.file = Some(PathBuf::from(arg));
            continue;
        }
        match cli::own::<Flag>(&arg)? {
            Flag::Rate => options.rate = Some(cli::parsed(&arg, &mut args)?),
            Flag::Lines => options.lines = Some(cli::parsed(&arg, &mut args)?),
        }
    }
    Ok(options)
}

/// `count` made-up lines and nothing live: what pictures and protocol sessions show.
pub fn still(count: u64) -> LogViewer {
    let mut viewer = LogViewer::new(None);
    viewer.append((0..count).map(|n| Line::new(synthetic_line(n))).collect());
    viewer
}

/// Runs the command line; the result is what to print, empty when stdout carried the protocol.
pub fn run(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    run_parsed(args).map_err(|error| error.with_usage(USAGE))
}

fn run_parsed(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    let options = parse(args)?;
    if options.common.help {
        return Ok(USAGE.to_owned());
    }
    let size = options.common.size.unwrap_or((1000, 600));
    let theme = options.common.theme()?;
    let pictured = || {
        Harness::new(still(options.lines.unwrap_or(500)))
            .size(size.0, size.1)
            .theme_choice(theme.clone())
    };
    match options.common.mode()? {
        Mode::Window { control, debug_overlay } => {
            let feed = match options.file {
                Some(path) => Feed::File {
                    path,
                    offset: 0,
                    pending: String::new(),
                },
                None => Feed::Synthetic {
                    next: 0,
                    per_tick: options.rate.unwrap_or(20),
                },
            };
            let window = WindowOptions {
                title: "zelazo log".to_owned(),
                control,
                debug_overlay,
                ..options.common.window_options()
            };
            run_app(LogViewer::new(None), window, move |mut harness| {
                // An empty arrival starts the chain of reads: each one schedules the next.
                harness.runtime_mut().send(Msg::Arrived(Vec::new(), feed));
                Server::new(harness.size(size.0, size.1).theme_choice(theme))
            })?;
            Ok(String::new())
        }
        Mode::Serve(how) => cli::serve(Server::new(pictured()), how).map(|()| String::new()),
        Mode::Picture(path) => cli::picture(pictured(), &path),
        Mode::Explore(request) => cli::explore_shrinking(pictured, &request, cli::Data::Mock),
        Mode::Film(request) => cli::film_plain(pictured, &request),
        Mode::Ask(request) => cli::ask(&request),
        Mode::SessionSummary(path) => cli::session_summary(&path),
    }
}
