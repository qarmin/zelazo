use zelazo_protocol::Server;
use zelazo_shell::{
    WindowOptions,
    cli::{self, CliError, Common, Mode},
    run_app,
};
use zelazo_test::Harness;

use crate::{Dashboard, HISTORY, Msg, metrics::Sampler};

const USAGE: &str = "usage:
  dashboard [--gui] [--synthetic] [--stdio | --control SOCKET|127.0.0.1:PORT] [--debug-overlay] [--window WxH]
    this machine's CPU, memory and load every 500 ms (/proc on Linux), a made-up machine with --synthetic
  dashboard --png FILE [--window WxH]    one picture of two minutes of the made-up machine
  dashboard --stdio | --mcp | --headless --control SOCKET|127.0.0.1:PORT [--window WxH]    control protocol on stdin and stdout, or at a socket, the same still data
  dashboard --ask SOCKET|127.0.0.1:PORT METHOD [JSON]...    requests to a running one, its answers as text (`hello` lists the methods)
  dashboard --explore SEED [--explore-steps N] [--explore-report DIR] [--explore-deny KEY]...    the explorer without a window: only what a user can reach, checked after every step";

/// What `--help` prints: the mock options only in a build that has them.
pub fn usage() -> String {
    #[cfg(feature = "mock")]
    return format!("{USAGE}{}", crate::mock::USAGE);
    #[cfg(not(feature = "mock"))]
    USAGE.to_owned()
}

zelazo_ir::named_enum! {
    /// The dashboard's own options; the shared ones are [`Common`]'s, the mock ones `mock::Options`'.
    enum Flag: "option" {
        Synthetic => "--synthetic",
    }
}

struct Options {
    common: Common,
    synthetic: bool,
    #[cfg(feature = "mock")]
    mock: crate::mock::Options,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, CliError> {
    let mut args = args.into_iter();
    let mut options = Options {
        common: Common::default(),
        synthetic: false,
        #[cfg(feature = "mock")]
        mock: crate::mock::Options::default(),
    };
    while let Some(arg) = args.next() {
        if options.common.take(&arg, &mut args)? {
            continue;
        }
        #[cfg(feature = "mock")]
        if options.mock.take(&arg, &mut args)? {
            continue;
        }
        match cli::own::<Flag>(&arg)? {
            Flag::Synthetic => options.synthetic = true,
        }
    }
    Ok(options)
}

/// Two minutes of the made-up machine and nothing live: what pictures and protocol sessions show.
pub fn still() -> Dashboard {
    let mut dashboard = Dashboard::new();
    let mut sampler = Sampler::Synthetic { tick: 0 };
    for _ in 0..HISTORY {
        let (sample, next) = sampler.read();
        dashboard.push(sample);
        sampler = next;
    }
    dashboard
}

/// Runs the command line; the result is what to print, empty when stdout carried the protocol.
pub fn run(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    run_parsed(args).map_err(|error| error.with_usage(&usage()))
}

fn run_parsed(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    let options = parse(args)?;
    if options.common.help {
        return Ok(usage());
    }
    let size = options.common.size.unwrap_or((820, 620));
    let theme = options.common.theme()?;
    let harness = || Harness::new(still()).size(size.0, size.1).theme_choice(theme.clone());
    #[cfg(feature = "mock")]
    if let Some(done) = options.mock.record()? {
        return Ok(done);
    }
    match options.common.mode()? {
        Mode::Window { control, debug_overlay } => {
            #[cfg(feature = "mock")]
            let sampler = match options.mock.sampler()? {
                Some(mocked) => mocked,
                None => live_sampler(options.synthetic),
            };
            #[cfg(not(feature = "mock"))]
            let sampler = live_sampler(options.synthetic);
            let window = WindowOptions {
                title: "zelazo dashboard".to_owned(),
                control,
                debug_overlay,
                ..options.common.window_options()
            };
            run_app(Dashboard::new(), window, move |mut harness| {
                // The first reading starts the chain: each one schedules the next.
                let (sample, sampler) = sampler.read();
                harness.runtime_mut().send(Msg::Sampled(sample, sampler));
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

fn live_sampler(synthetic: bool) -> Sampler {
    if synthetic {
        Sampler::Synthetic { tick: 0 }
    } else {
        Sampler::system()
    }
}
