use std::time::Instant;

use zelazo_gpu::{Gpu, OffscreenTarget, SceneRenderer, WgpuDevice, wgpu};
use zelazo_protocol::Server;
use zelazo_shell::{
    WindowOptions,
    cli::{self, CliError, Common, Mode},
    run_app,
};
use zelazo_test::Harness;
use zelazo_video::Videos;

use crate::{
    MAX_STREAMS, Player,
    decoder::SyntheticDecoder,
    streams::{Streams, source},
};

pub const USAGE: &str = "usage:
  decoder_pool [--gui] [--streams N] [--res 360|720|1080] [--fps F] [--ram] [--full-size] [--stdio | --control SOCKET|127.0.0.1:PORT]
               [--debug-overlay] [--window WxH]
    N synthetic decoders (1-4, default 4) at F frames per second (default 30): into textures of the window's GPU
    when wgpu draws it, else (or with --ram) into pooled RAM buffers with padded rows; a stream shown smaller than R
    is decoded at the size of its tile, as a decoder's scaler would, unless --full-size
  decoder_pool --png FILE [--streams N] [--res R] [--window WxH]    one picture with one frame per stream
  decoder_pool --stdio | --mcp | --headless --control SOCKET|127.0.0.1:PORT [--streams N] [--res R] [--window WxH]    control protocol, still frames
  decoder_pool --ask SOCKET|127.0.0.1:PORT METHOD [JSON]...    requests to a running one, its answers as text (`hello` lists the methods)
  decoder_pool --bench FRAMES [--streams N] [--res R]    headless wgpu: time and bytes per frame, RAM against textures";

zelazo_ir::named_enum! {
    enum Resolution: "resolution" {
        P360 => "360",
        P720 => "720",
        P1080 => "1080",
    }
}

impl Resolution {
    const fn size(self) -> (u32, u32) {
        match self {
            Self::P360 => (640, 360),
            Self::P720 => (1280, 720),
            Self::P1080 => (1920, 1080),
        }
    }
}

zelazo_ir::named_enum! {
    enum Flag: "option" {
        Res => "--res",
        Streams => "--streams",
        Fps => "--fps",
        Ram => "--ram",
        Bench => "--bench",
        FullSize => "--full-size",
    }
}

struct Options {
    common: Common,
    size: (u32, u32),
    streams: usize,
    fps: f64,
    ram_only: bool,
    full_size: bool,
    bench: Option<usize>,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, CliError> {
    let mut args = args.into_iter();
    let mut options = Options {
        common: Common::default(),
        size: Resolution::P720.size(),
        streams: MAX_STREAMS,
        fps: 30.0,
        ram_only: false,
        full_size: false,
        bench: None,
    };
    while let Some(arg) = args.next() {
        if options.common.take(&arg, &mut args)? {
            continue;
        }
        match cli::own::<Flag>(&arg)? {
            Flag::Res => options.size = cli::parsed::<Resolution>(&arg, &mut args)?.size(),
            Flag::Streams => options.streams = cli::parsed::<usize>(&arg, &mut args)?.clamp(1, MAX_STREAMS),
            Flag::Fps => options.fps = cli::parsed(&arg, &mut args)?,
            Flag::Ram => options.ram_only = true,
            Flag::FullSize => options.full_size = true,
            Flag::Bench => options.bench = Some(cli::parsed::<usize>(&arg, &mut args)?.max(1)),
        }
    }
    Ok(options)
}

/// One frame per stream, from RAM, published before the first picture: deterministic output without threads.
pub fn still_videos(streams: usize, size: (u32, u32)) -> Result<Videos, CliError> {
    let videos = Videos::new();
    for index in 0..streams {
        let frame = SyntheticDecoder::new(index, size).decode().map_err(CliError::app)?;
        videos.publish(&source(index), frame);
    }
    Ok(videos)
}

/// Frames decoded into RAM or into textures, drawn by wgpu without a window: what a frame of the window costs.
fn bench(options: &Options, frames: usize) -> Result<String, CliError> {
    let gpu = Gpu::shared_headless().map_err(CliError::app)?;
    let device = gpu.render_device().native::<WgpuDevice>().cloned();
    let window = options.common.size.unwrap_or((1280, 800));
    let mut lines = vec![format!(
        "{}, {} streams of {}x{} NV12",
        gpu.describe(),
        options.streams,
        options.size.0,
        options.size.1
    )];
    for on_gpu in [false, true] {
        let videos = Videos::new();
        let mut decoders: Vec<_> = (0..options.streams)
            .map(|index| SyntheticDecoder::new(index, options.size))
            .collect();
        let mut harness = Harness::new(Player::new(options.streams, options.size))
            .size(window.0, window.1)
            .videos(videos.clone());
        let target = OffscreenTarget::new(&gpu.device, window.0, window.1);
        let mut renderer: Option<SceneRenderer> = None;
        let (mut decoding, mut drawing, mut bytes) = (0.0, 0.0, 0);
        for _ in 0..frames {
            let started = Instant::now();
            for (index, decoder) in decoders.iter_mut().enumerate() {
                let frame = match (&device, on_gpu) {
                    (Some(device), true) => decoder.decode_on(device),
                    _ => decoder.decode(),
                };
                videos.publish(&source(index), frame.map_err(CliError::app)?);
            }
            let decoded = Instant::now();
            let text = harness.text_engine();
            let (list, background, assets) = harness.paint_input().map_err(CliError::app)?;
            let renderer =
                renderer.get_or_insert_with(|| SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text));
            let stats = renderer.prepare(&gpu.device, &gpu.queue, list, assets, window, background);
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            renderer.draw(&mut encoder, &target.view);
            gpu.queue.submit([encoder.finish()]);
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(CliError::app)?;
            decoding += decoded.duration_since(started).as_secs_f64();
            drawing += decoded.elapsed().as_secs_f64();
            bytes += stats.texture_bytes;
        }
        let made: usize = decoders
            .iter()
            .map(|decoder| decoder.buffers.made() + decoder.textures.made())
            .sum();
        let per = |seconds: f64| seconds * 1000.0 / frames as f64;
        lines.push(format!(
            "{}: decode {:.2} ms, upload and draw {:.2} ms, {} KB uploaded per frame, {made} pool items made for {} frames",
            if on_gpu { "textures" } else { "RAM" },
            per(decoding),
            per(drawing),
            bytes / frames / 1024,
            frames * options.streams
        ));
    }
    Ok(lines.join("\n"))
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
    if let Some(frames) = options.bench {
        return bench(&options, frames);
    }
    let size = options.common.size.unwrap_or((1280, 800));
    let theme = options.common.theme()?;
    let mut player = Player::new(options.streams, options.size);
    match options.common.mode()? {
        Mode::Window { control, debug_overlay } => {
            let videos = Videos::new();
            player.streams = Some(Streams::start(
                &videos,
                MAX_STREAMS,
                options.size,
                options.fps,
                (options.ram_only, options.full_size),
            ));
            let window = WindowOptions {
                title: "zelazo decoder pool".to_owned(),
                control,
                debug_overlay,
                ..options.common.window_options()
            };
            run_app(player, window, |harness| {
                Server::new(harness.size(size.0, size.1).theme_choice(theme.clone()).videos(videos))
            })?;
            Ok(String::new())
        }
        mode => {
            let videos = still_videos(MAX_STREAMS, options.size)?;
            let harness = Harness::new(player)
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
