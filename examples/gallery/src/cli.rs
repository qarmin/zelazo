use zelazo_app::App;
use zelazo_protocol::Server;
use zelazo_shell::{
    WindowOptions,
    cli::{self, CliError, Common, Mode},
    run_app,
};
use zelazo_test::Harness;
use zelazo_widgets::Date;

use crate::{Gallery, Msg, PAGES};

pub const USAGE: &str = "usage:
  gallery [--gui] [--theme dark|light|neon|high_contrast|system|FILE.toml] [--stdio | --control SOCKET|127.0.0.1:PORT] [--debug-overlay] [--window WxH]
    every widget, a tab per family
  gallery --png FILE [--page N] [--theme NAME] [--scale S] [--window WxH]    one picture of page N (0 to 11) at S pixels a unit
  gallery --stdio | --mcp | --headless --control SOCKET|127.0.0.1:PORT [--theme NAME] [--scale S] [--window WxH]    control protocol on stdin and stdout, or at a socket
  gallery --ask SOCKET|127.0.0.1:PORT METHOD [JSON]...    requests to a running one, its answers as text (`hello` lists the methods)
  gallery --explore SEED [--explore-steps N] [--explore-report DIR] [--explore-deny KEY]...    the explorer without a window: only what a user can reach, checked after every step";

zelazo_ir::named_enum! {
    /// The gallery's own options; the shared ones are [`Common`]'s.
    enum Flag: "option" {
        Page => "--page",
        Scale => "--scale",
    }
}

struct Options {
    common: Common,
    page: usize,
    scale: f32,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, CliError> {
    let mut args = args.into_iter();
    let mut options = Options {
        common: Common::default(),
        page: 0,
        scale: 1.0,
    };
    while let Some(arg) = args.next() {
        if options.common.take(&arg, &mut args)? {
            continue;
        }
        match cli::own::<Flag>(&arg)? {
            Flag::Page => {
                let page: usize = cli::parsed(&arg, &mut args)?;
                if page >= PAGES.len() {
                    return Err(CliError::Usage(format!("--page takes 0 to {}", PAGES.len() - 1)));
                }
                options.page = page;
            }
            Flag::Scale => {
                let scale: f32 = cli::parsed(&arg, &mut args)?;
                if !(scale.is_finite() && (0.5..=4.0).contains(&scale)) {
                    return Err(CliError::Usage("--scale takes 0.5 to 4".to_owned()));
                }
                options.scale = scale;
            }
        }
    }
    Ok(options)
}

/// The gallery on a fixed day, so pictures do not depend on the clock.
pub fn still() -> Gallery {
    Gallery::new(Date::new(2026, 11, 13).unwrap_or(Date {
        year: 2026,
        month: 11,
        day: 13,
    }))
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
    let size = options.common.size.unwrap_or_else(|| default_size(options.scale));
    let theme = options.common.theme()?;
    let harness = || {
        Harness::new(still_on(options.page))
            .size(size.0, size.1)
            .scale(options.scale)
            .theme_choice(theme.clone())
    };
    match options.common.mode()? {
        Mode::Window { .. } if options.scale.to_bits() != 1.0_f32.to_bits() => Err(CliError::Usage(
            "--scale is for pictures and the protocol; a window takes the display's".to_owned(),
        )),
        Mode::Window { control, debug_overlay } => {
            let window = WindowOptions {
                title: "zelazo gallery".to_owned(),
                control,
                debug_overlay,
                ..options.common.window_options()
            };
            run_app(Gallery::new(Date::today_utc()), window, move |harness| {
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

/// The window of a picture in pixels: 860x620 units at `scale` pixels a unit.
fn default_size(scale: f32) -> (u32, u32) {
    ((860.0 * scale).round() as u32, (620.0 * scale).round() as u32)
}

/// [`still`] on page `page`.
fn still_on(page: usize) -> Gallery {
    let mut gallery = still();
    drop(gallery.update(Msg::Page(page)));
    gallery
}
