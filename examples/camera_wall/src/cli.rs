use std::time::Instant;

use zelazo_protocol::Server;
use zelazo_shell::{
    WindowOptions,
    cli::{self, CliError, Common, Mode},
    run_app,
};
use zelazo_test::Harness;
use zelazo_video::{Orientation, Rotation, Videos};

use crate::{
    MAX_CAMERAS, Wall,
    cameras::{Cameras, Feed, LOOP_FRAMES, encode, encode_loop, picture, source},
    decoder::{MjpegDecoder, MjpegOutput},
};

pub const USAGE: &str = "usage:
  camera_wall [--gui] [--cameras N] [--res 360|720|1080|4k] [--fps F] [--rgba] [--turn 90|180|270]
              [--mirror] [--decode-all] [--full-frames] [--stdio | --control SOCKET|127.0.0.1:PORT] [--debug-overlay] [--window WxH]
    N simulated MJPEG cameras (1-9, default 4) decoded on their own threads at F frames per second (default 30);
    frames go to the GPU as I420 (1.5 bytes per pixel), with --rgba as RGBA (no repacking, 4 bytes per pixel); --turn and
    --mirror show every camera turned clockwise or mirrored, as one mounted on its side or a front camera, without a copy;
    a camera frame that would replace one the window has not taken yet is dropped undecoded, unless --decode-all;
    imagia decodes at 1/2, 1/4 or 1/8 of the size where that still covers the tile, unless --full-frames
  camera_wall --png FILE [--cameras N] [--res R] [--window WxH]    one picture with one frame per camera
  camera_wall --stdio | --mcp | --headless --control SOCKET|127.0.0.1:PORT [--cameras N] [--res R] [--window WxH]    control protocol, still frames
  camera_wall --ask SOCKET|127.0.0.1:PORT METHOD [JSON]...    requests to a running one, its answers as text (`hello` lists the methods)
  camera_wall --decode-bench [--res R] [--frames N] [--rgba]    milliseconds to decode one MJPEG frame
  camera_wall --explore SEED [--explore-steps N] [--explore-report DIR] [--explore-deny KEY]...    the explorer without a window: only what a user can reach, checked after every step";

zelazo_ir::named_enum! {
    /// The resolutions the simulated cameras send.
    enum Resolution: "resolution" {
        P360 => "360",
        P720 => "720",
        P1080 => "1080",
        K4 => "4k",
    }
}

impl Resolution {
    const fn size(self) -> (u32, u32) {
        match self {
            Self::P360 => (640, 360),
            Self::P720 => (1280, 720),
            Self::P1080 => (1920, 1080),
            Self::K4 => (3840, 2160),
        }
    }
}

zelazo_ir::named_enum! {
    /// The wall's own options; the shared ones are [`Common`]'s.
    enum Flag: "option" {
        Res => "--res",
        Cameras => "--cameras",
        Fps => "--fps",
        Frames => "--frames",
        DecodeBench => "--decode-bench",
        Rgba => "--rgba",
        Turn => "--turn",
        Mirror => "--mirror",
        DecodeAll => "--decode-all",
        FullFrames => "--full-frames",
    }
}

zelazo_ir::named_enum! {
    /// Clockwise quarter turns of `--turn`.
    enum Turn: "turn" {
        Quarter => "90",
        Half => "180",
        ThreeQuarters => "270",
    }
}

impl Turn {
    const fn rotation(self) -> Rotation {
        match self {
            Self::Quarter => Rotation::Clockwise90,
            Self::Half => Rotation::Clockwise180,
            Self::ThreeQuarters => Rotation::Clockwise270,
        }
    }
}

struct Options {
    common: Common,
    resolution: (u32, u32),
    cameras: usize,
    fps: f64,
    bench_frames: usize,
    bench: bool,
    output: MjpegOutput,
    orientation: Orientation,
    decode_all: bool,
    full_frames: bool,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, CliError> {
    let mut args = args.into_iter();
    let mut options = Options {
        common: Common::default(),
        resolution: Resolution::P720.size(),
        cameras: 4,
        fps: 30.0,
        bench_frames: 60,
        bench: false,
        output: MjpegOutput::I420,
        orientation: Orientation::UPRIGHT,
        decode_all: false,
        full_frames: false,
    };
    while let Some(arg) = args.next() {
        if options.common.take(&arg, &mut args)? {
            continue;
        }
        match cli::own::<Flag>(&arg)? {
            Flag::Res => options.resolution = cli::parsed::<Resolution>(&arg, &mut args)?.size(),
            Flag::Cameras => options.cameras = cli::parsed::<usize>(&arg, &mut args)?.clamp(1, MAX_CAMERAS),
            Flag::Fps => options.fps = cli::parsed(&arg, &mut args)?,
            Flag::Frames => options.bench_frames = cli::parsed(&arg, &mut args)?,
            Flag::DecodeBench => options.bench = true,
            Flag::Rgba => options.output = MjpegOutput::Rgba,
            Flag::Turn => options.orientation.rotation = cli::parsed::<Turn>(&arg, &mut args)?.rotation(),
            Flag::Mirror => options.orientation.mirrored = true,
            Flag::DecodeAll => options.decode_all = true,
            Flag::FullFrames => options.full_frames = true,
        }
    }
    Ok(options)
}

/// One frame per camera, published before the first picture: deterministic output without threads.
pub fn still_videos(cameras: usize, (width, height): (u32, u32)) -> Result<Videos, CliError> {
    let videos = Videos::new();
    let mut decoder = MjpegDecoder::new();
    for index in 0..cameras {
        let jpeg = encode(&picture(width, height, (index * 5) % LOOP_FRAMES), width, height).map_err(CliError::app)?;
        videos.publish(&source(index), decoder.decode(&jpeg).map_err(CliError::app)?);
    }
    Ok(videos)
}

/// Every camera's frame shown as `orientation` says: the same pixels, published again turned.
fn turn_all(videos: &Videos, cameras: usize, orientation: Orientation) {
    for index in 0..cameras {
        if let Some(frame) = videos.latest(&source(index)) {
            videos.publish(&source(index), (*frame).clone().with_orientation(orientation));
        }
    }
}

fn decode_bench(options: &Options) -> Result<String, CliError> {
    let (width, height) = options.resolution;
    let frames = encode_loop(width, height).map_err(CliError::app)?;
    let mut decoder = MjpegDecoder::with_output(options.output);
    let started = Instant::now();
    for jpeg in frames.iter().cycle().take(options.bench_frames.max(1)) {
        decoder.decode(jpeg).map_err(CliError::app)?;
    }
    let per_frame = started.elapsed().as_secs_f64() * 1000.0 / options.bench_frames.max(1) as f64;
    let bytes: usize = frames.iter().map(Vec::len).sum::<usize>() / frames.len().max(1);
    Ok(format!(
        "{width}x{height} to {:?}: {per_frame:.2} ms per frame ({:.0}% of a core at 30 fps), {} KB per JPEG",
        options.output,
        per_frame * 30.0 / 10.0,
        bytes / 1024
    ))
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
    if options.bench {
        return decode_bench(&options);
    }
    let size = options.common.size.unwrap_or((1280, 800));
    let theme = options.common.theme()?;
    let mut wall = Wall::new(options.cameras, options.resolution);
    match options.common.mode()? {
        Mode::Window { control, debug_overlay } => {
            let videos = Videos::new();
            let frames = encode_loop(options.resolution.0, options.resolution.1).map_err(CliError::app)?;
            let feed = Feed {
                fps: options.fps,
                output: options.output,
                orientation: options.orientation,
                decode_all: options.decode_all,
                full_frames: options.full_frames,
            };
            wall.cameras = Some(Cameras::start(&videos, &frames, MAX_CAMERAS, feed));
            let window = WindowOptions {
                title: "zelazo camera wall".to_owned(),
                control,
                debug_overlay,
                ..options.common.window_options()
            };
            run_app(wall, window, |harness| {
                Server::new(harness.size(size.0, size.1).theme_choice(theme.clone()).videos(videos))
            })?;
            Ok(String::new())
        }
        mode => {
            let videos = still_videos(MAX_CAMERAS, options.resolution)?;
            turn_all(&videos, MAX_CAMERAS, options.orientation);
            let harness = Harness::new(wall)
                .size(size.0, size.1)
                .theme_choice(theme)
                .videos(videos);
            match mode {
                Mode::Serve(how) => cli::serve(Server::new(harness), how).map(|()| String::new()),
                Mode::Picture(path) => cli::picture(harness, &path),
                Mode::Explore(request) => cli::explore(harness, &request, cli::Data::Mock),
                Mode::Film(_) => Err(CliError::Usage(cli::FILM_NEEDS_REPLAY.to_owned())),
                Mode::Ask(request) => cli::ask(&request),
                Mode::SessionSummary(path) => cli::session_summary(&path),
                Mode::Window { .. } => Err(CliError::Usage("choose --png FILE or one of --stdio, --mcp".to_owned())),
            }
        }
    }
}
