use std::{path::PathBuf, sync::Arc};

use zelazo_app::App;
use zelazo_protocol::Server;
use zelazo_shell::{
    WindowOptions,
    cli::{self, CliError, Common, Mode},
    run_app,
};
use zelazo_test::Harness;

use crate::{
    FileTable, Msg, Source,
    scan::{scan, synthetic},
};

pub const USAGE: &str = "usage:
  file_table [--gui] [DIR | --synthetic N] [--stdio | --control SOCKET|127.0.0.1:PORT] [--debug-overlay] [--window WxH]
    every file under DIR (default: the current directory) in a table, scanned in the background
  file_table --png FILE [DIR | --synthetic N] [--window WxH]    one picture
  file_table --stdio | --mcp [DIR | --synthetic N] [--window WxH]    control protocol on stdin and stdout
  file_table --explore SEED [--explore-steps N] [--explore-report DIR] [--explore-deny KEY]...    the explorer without a window: only what a user can reach, checked after every step";

zelazo_ir::named_enum! {
    /// The table's own options; the shared ones are [`Common`]'s, and anything else is the directory to list.
    enum Flag: "option" {
        Synthetic => "--synthetic",
    }
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<(Common, Option<Source>), CliError> {
    let mut args = args.into_iter();
    let (mut common, mut source) = (Common::default(), None);
    while let Some(arg) = args.next() {
        if common.take(&arg, &mut args)? {
            continue;
        }
        if !arg.starts_with("--") {
            source = Some(Source::Directory(PathBuf::from(arg)));
            continue;
        }
        match cli::own::<Flag>(&arg)? {
            Flag::Synthetic => source = Some(Source::Synthetic(cli::parsed(&arg, &mut args)?)),
        }
    }
    Ok((common, source))
}

/// The application with its listing already read: what a picture or a protocol session starts from.
pub fn loaded(source: Source) -> FileTable {
    let listing = match &source {
        Source::Directory(path) => scan(path),
        Source::Synthetic(count) => synthetic(*count),
    };
    let mut app = FileTable::new(source);
    drop(app.update(Msg::Scanned(Arc::new(listing))));
    app
}

/// Runs the command line; the result is what to print, empty when stdout carried the protocol.
pub fn run(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    run_parsed(args).map_err(|error| error.with_usage(USAGE))
}

fn run_parsed(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    let (common, source) = parse(args)?;
    if common.help {
        return Ok(USAGE.to_owned());
    }
    let size = common.size.unwrap_or((1000, 600));
    let source = source.unwrap_or_else(|| Source::Directory(PathBuf::from(".")));
    match common.mode()? {
        Mode::Window { control, debug_overlay } => {
            let window = WindowOptions {
                title: "zelazo files".to_owned(),
                control,
                debug_overlay,
                ..common.window_options()
            };
            run_app(FileTable::new(source), window, |mut harness| {
                harness.runtime_mut().send(Msg::Rescan);
                Server::new(harness.size(size.0, size.1))
            })?;
            Ok(String::new())
        }
        Mode::Serve(how) => {
            cli::serve(Server::new(Harness::new(loaded(source)).size(size.0, size.1)), how).map(|()| String::new())
        }
        Mode::Picture(path) => cli::picture(Harness::new(loaded(source)).size(size.0, size.1), &path),
        Mode::Explore(request) => cli::explore_shrinking(
            || Harness::new(loaded(source.clone())).size(size.0, size.1),
            &request,
            cli::Data::Mock,
        ),
        Mode::Film(request) => cli::film_plain(|| Harness::new(loaded(source.clone())).size(size.0, size.1), &request),
    }
}
