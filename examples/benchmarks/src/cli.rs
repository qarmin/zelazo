use zelazo_protocol::Server;
use zelazo_shell::cli::{self, CliError, Common, Mode};
use zelazo_test::Harness;
use zelazo_video::Videos;

use crate::{Bench, Scenario, WINDOW};

pub const USAGE: &str = "usage:
  benchmarks [--seconds S] [--only SCENARIO]...
    opens a window and runs every scenario (or the ones named, in that order) for S seconds each (default 3), then
    prints the frames a second and paint times and exits; run it in debug and in release to compare. The window shows
    only the page of the scenario that runs, from its start; Ctrl+PageDown and Ctrl+PageUp step through the scenarios
    scenarios: wheel_million, editor_wheel, text_wall, animation, chart, video_1080p60, video_2160p30, idle, buttons_spot, big_label,
    table_wheel, tree_wheel, fade, nested,
    ui_spot_100, ui_spot_5000, ui_spot_20000, ui_full_1000, ui_progress_1000, ui_switch_200, cost_label, cost_button, cost_checkbox,
    cost_text_input, cost_slider, cost_dropdown, cost_progress, cost_switch, path_layout_boxes, path_grid, path_opacity_groups, path_gradients,
    path_scroll_nested, card_spot_500, card_spot_2000, card_full_500, ui_spot_memo_5000, ui_spot_memo_20000,
    card_spot_memo_2000, ui_popup_5000, two_windows (a second window open beside the main one), editor_typing
  benchmarks --csv ...     the same, one CSV line per scenario (scenario,fps,frames,paint_median_ms,paint_worst_ms,paint_p95_ms,paint_p99_ms,interval_p50_ms,interval_p95_ms,interval_max_ms,backend)
  benchmarks --png FILE    one picture of the first scenario (what `just check` does)
  benchmarks --explore SEED [--explore-steps N] [--explore-report DIR] [--explore-deny KEY]...    the explorer without a window: only what a user can reach, checked after every step";

zelazo_ir::named_enum! {
    /// The benchmarks' own options; the shared ones are [`Common`]'s.
    enum Flag: "option" {
        Seconds => "--seconds",
        Only => "--only",
        Csv => "--csv",
    }
}

struct Options {
    common: Common,
    seconds: f64,
    only: Vec<Scenario>,
    csv: bool,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, CliError> {
    let mut args = args.into_iter();
    let mut options = Options {
        common: Common::default(),
        seconds: 3.0,
        only: Vec::new(),
        csv: false,
    };
    while let Some(arg) = args.next() {
        if options.common.take(&arg, &mut args)? {
            continue;
        }
        match cli::own::<Flag>(&arg)? {
            Flag::Seconds => options.seconds = cli::parsed(&arg, &mut args)?,
            Flag::Only => options.only.push(cli::parsed(&arg, &mut args)?),
            Flag::Csv => options.csv = true,
        }
    }
    Ok(options)
}

/// Runs the command line; the result is what to print.
pub fn run(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    run_parsed(args).map_err(|error| error.with_usage(USAGE))
}

fn run_parsed(args: impl IntoIterator<Item = String>) -> Result<String, CliError> {
    let options = parse(args)?;
    if options.common.help {
        return Ok(USAGE.to_owned());
    }
    let size = options.common.size.unwrap_or(WINDOW);
    let theme = options.common.theme()?;
    let videos = Videos::new();
    let bench = Bench::new(&options.only, size.1 as f32);
    match options.common.mode()? {
        Mode::Picture(path) => cli::picture(
            Harness::new(bench)
                .size(size.0, size.1)
                .theme_choice(theme)
                .videos(videos),
            &path,
        ),
        Mode::Explore(request) => cli::explore(
            Harness::new(bench)
                .size(size.0, size.1)
                .theme_choice(theme)
                .videos(videos),
            &request,
            cli::Data::Mock,
        ),
        Mode::Film(_) => Err(CliError::Usage(cli::FILM_NEEDS_REPLAY.to_owned())),
        Mode::Ask(request) => cli::ask(&request),
        Mode::SessionSummary(path) => cli::session_summary(&path),
        Mode::Serve(how) => {
            let start = bench.start();
            let mut harness = Harness::new(bench).size(size.0, size.1).theme_choice(theme);
            harness.send(start);
            cli::serve(Server::new(harness), how).map(|()| String::new())
        }
        Mode::Window { .. } if options.common.theme.is_some() => Err(CliError::Usage(
            "--theme is for pictures and the protocol; the window is measured in the theme of the published numbers"
                .to_owned(),
        )),
        Mode::Window { debug_overlay, .. } => {
            let scenarios = if options.only.is_empty() {
                Scenario::ALL.to_vec()
            } else {
                options.only
            };
            measure_in_window(
                bench,
                size,
                &scenarios,
                options.seconds,
                debug_overlay,
                videos,
                options.csv,
            )
        }
    }
}

fn measure_in_window(
    bench: Bench,
    size: (u32, u32),
    scenarios: &[Scenario],
    seconds: f64,
    debug_overlay: bool,
    videos: Videos,
    csv: bool,
) -> Result<String, CliError> {
    use std::sync::{Arc, Mutex, PoisonError};

    use zelazo_shell::{Control, WindowOptions, run_app};

    use crate::{driver, video};

    let endpoint = control_endpoint()?;
    let driven = endpoint.clone();
    let scenarios = scenarios.to_vec();
    let outcome: Arc<Mutex<Option<Result<String, String>>>> = Arc::default();
    let reported = Arc::clone(&outcome);
    // Named so a per-thread profile tells the driver's polling apart from the window's own work.
    std::thread::Builder::new()
        .name("bench-driver".to_owned())
        .spawn(move || {
            let result = driver::run(&driven, &scenarios, seconds).map(|(results, backend)| {
                if csv {
                    driver::csv(&results, &backend)
                } else {
                    driver::table(&results, &backend)
                }
            });
            *reported.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
        })
        .map_err(|error| CliError::App(format!("the driver thread did not start: {error}")))?;
    video::start(&videos);
    let window = WindowOptions {
        title: "zelazo benchmarks".to_owned(),
        control: Some(Control::Socket(endpoint)),
        debug_overlay,
        ..WindowOptions::default()
    };
    let start = bench.start();
    run_app(bench, window, move |harness| {
        let mut harness = harness.size(size.0, size.1).videos(videos);
        harness.send(start);
        Server::new(harness)
    })?;
    let result = outcome.lock().unwrap_or_else(PoisonError::into_inner).take();
    match result {
        Some(Ok(table)) => Ok(table),
        Some(Err(error)) => Err(CliError::App(error)),
        None => Err(CliError::App(
            "the window closed before the benchmarks ended".to_owned(),
        )),
    }
}

/// A Unix socket where there is one, else a free port of this machine: the driver thread must know the address
/// before the window opens it.
fn control_endpoint() -> Result<zelazo_protocol::Endpoint, CliError> {
    if cfg!(unix) {
        let path = std::env::temp_dir().join(format!("zelazo-benchmarks-{}.sock", std::process::id()));
        return Ok(zelazo_protocol::Endpoint::Unix(path));
    }
    let free = std::net::TcpListener::bind("127.0.0.1:0").and_then(|probe| probe.local_addr());
    free.map(zelazo_protocol::Endpoint::Tcp)
        .map_err(|error| CliError::App(format!("no free port for the control connection: {error}")))
}
