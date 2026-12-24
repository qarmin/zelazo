//! Headless benchmarks of the whole toolkit, one JSON line per scenario: wall time per operation and deterministic
//! counters. `tools/stable_benchmark.sh` runs them for two commits, A-B-A, and compares.

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command line tool prints its results"
)]

use std::{collections::BTreeMap, fmt::Write as _, process::ExitCode, sync::Arc, time::Instant};

use serde_json::json;
use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_example_benchmarks::{Bench, Scenario as Page, WINDOW};
use zelazo_example_camera_wall::{MAX_CAMERAS, Wall, cameras::source, decoder::MjpegDecoder};
use zelazo_example_editor::{EDITOR_KEY, Notes};
use zelazo_example_file_table::{Msg as FileMsg, Source, loaded};
use zelazo_example_settings::Settings;
use zelazo_test::{Harness, HarnessError, Raster};
use zelazo_video::{FrameSource, PixelFormat, VideoFrame, Videos, packed_planes};
use zelazo_widgets::{ElementExt as _, TableInput, column, label, text_area, virtual_list};

/// Milliseconds of every operation, and counters that do not depend on the machine.
struct Run {
    samples: Vec<f64>,
    counters: BTreeMap<&'static str, u64>,
}

/// What a window that shows the CPU frame does: only damaged regions are painted again. Tests also render every frame
/// whole to check the repaint, which would double what is measured here.
fn windowed<A: App>(mut harness: Harness<A>) -> Harness<A> {
    harness.set_raster(Raster::Incremental);
    harness
}

fn timed(samples: &mut Vec<f64>, work: impl FnOnce() -> Result<(), HarnessError>) -> Result<(), HarnessError> {
    let started = Instant::now();
    work()?;
    samples.push(started.elapsed().as_secs_f64() * 1000.0);
    Ok(())
}

fn settings_hover(steps: usize) -> Result<Run, HarnessError> {
    let mut h = windowed(Harness::new(Settings::default()).size(720, 480));
    h.frame()?;
    let mut samples = Vec::new();
    let targets = ["nav-profile", "nav-appearance", "nav-about"];
    for step in 0..steps {
        let target = targets.get(step % targets.len()).copied().unwrap_or("nav-profile");
        timed(&mut samples, || {
            h.hover(target)?;
            h.frame().map(drop)
        })?;
    }
    let stats = h.stats()?;
    Ok(Run {
        samples,
        counters: BTreeMap::from([
            ("frames", h.frames_rendered() as u64),
            ("commands", stats.scene.commands as u64),
            ("nodes", stats.nodes as u64),
        ]),
    })
}

fn editor_typing(keys: usize) -> Result<Run, HarnessError> {
    let mut text = String::new();
    for line in 0..10_000 {
        let _ = writeln!(text, "{line:06}: the quick brown fox jumps over");
    }
    let mut h = windowed(Harness::new(Notes::with_text(&text)).size(900, 640));
    h.focus(EDITOR_KEY)?;
    h.press_key(Key::End, Modifiers::CTRL)?;
    let mut samples = Vec::new();
    for index in 0..keys {
        let letter = char::from(b'a' + (index % 26) as u8).to_string();
        timed(&mut samples, || {
            h.type_text(EDITOR_KEY, &letter)?;
            h.frame().map(drop)
        })?;
    }
    let stats = h.stats()?;
    Ok(Run {
        samples,
        counters: BTreeMap::from([("nodes", stats.nodes as u64), ("glyphs", stats.glyphs as u64)]),
    })
}

/// A long note in a plain text area: one text node of about 60 000 letters in 1000 paragraphs.
struct Note(String);

const NOTE_KEY: &str = "note";

impl Note {
    fn long() -> Self {
        let mut text = String::new();
        for paragraph in 0..1000 {
            let _ = writeln!(
                text,
                "{paragraph:04}: the quick brown fox jumps over the lazy dog again"
            );
        }
        Self(text)
    }
}

impl App for Note {
    type Msg = String;

    fn update(&mut self, text: String) -> Task<String> {
        self.0 = text;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        let area = text_area(cx, NOTE_KEY, "Note", self.0.clone())
            .build()
            .on_input(|text| text);
        column(cx, "page", Space::Md, [area.height(560.0)])
    }
}

/// What a key does in a long text area: `Letter` changes the text, `Selection` moves the end of a selection that
/// covers nearly all of it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AreaKey {
    Letter,
    Selection,
}

fn area_keys(kind: AreaKey, keys: usize) -> Result<Run, HarnessError> {
    let mut h = windowed(Harness::new(Note::long()).size(600, 600));
    h.focus(NOTE_KEY)?;
    h.press_key(Key::End, Modifiers::CTRL)?;
    if kind == AreaKey::Selection {
        h.press_key(Key::Char('a'), Modifiers::CTRL)?;
    }
    h.frame()?;
    let mut samples = Vec::new();
    for _ in 0..keys {
        timed(&mut samples, || {
            match kind {
                AreaKey::Letter => h.type_text(NOTE_KEY, "e")?,
                AreaKey::Selection => h.press_key(Key::Left, Modifiers::SHIFT).map(drop)?,
            }
            h.frame().map(drop)
        })?;
    }
    let stats = h.stats()?;
    Ok(Run {
        samples,
        counters: BTreeMap::from([("nodes", stats.nodes as u64), ("glyphs", stats.glyphs as u64)]),
    })
}

struct Rows;

impl App for Rows {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let list = virtual_list(cx, "rows", "Rows", 1_000_000, 20.0)
            .height(560.0)
            .build(|row| label(&format!("row-{row}"), format!("Row {row} of a million")));
        column(cx, "page", Space::Md, [list])
    }
}

fn list_scroll(steps: usize) -> Result<Run, HarnessError> {
    let mut h = windowed(Harness::new(Rows).size(600, 600));
    h.frame()?;
    let mut samples = Vec::new();
    for _ in 0..steps {
        timed(&mut samples, || {
            h.scroll("rows", 0.0, 2_000.0)?;
            h.frame().map(drop)
        })?;
    }
    let stats = h.stats()?;
    Ok(Run {
        samples,
        counters: BTreeMap::from([("nodes", stats.nodes as u64), ("commands", stats.scene.commands as u64)]),
    })
}

/// The window thread of a GPU window under the benchmark's fast wheel: the list of a million rows of five columns
/// turned 400 px a frame, laid out and made a display list without CPU painting.
fn wheel_gpu(steps: usize) -> Result<Run, HarnessError> {
    const TURN: f32 = 400.0;
    const TURNS_ONE_WAY: usize = 300;
    let mut h = Harness::new(Bench::new(&[Page::WheelMillion], WINDOW.1 as f32)).size(WINDOW.0, WINDOW.1);
    h.set_raster(Raster::OnDemand);
    h.take_damage()?;
    let list = Page::WheelMillion.wheel().unwrap_or_default();
    let mut samples = Vec::new();
    for step in 0..steps {
        let dy = if (step / TURNS_ONE_WAY).is_multiple_of(2) {
            TURN
        } else {
            -TURN
        };
        timed(&mut samples, || {
            h.scroll(list, 0.0, dy)?;
            h.take_damage().map(drop)
        })?;
    }
    let stats = h.stats()?;
    Ok(Run {
        samples,
        counters: BTreeMap::from([("nodes", stats.nodes as u64), ("commands", stats.scene.commands as u64)]),
    })
}

/// The window thread of a GPU window on a benchmark page that changes one thing a frame (a clock tick): the view built
/// again, laid out and made a display list, without CPU painting.
fn spot_gpu(page: Page, steps: usize) -> Result<Run, HarnessError> {
    let bench = Bench::new(&[page], WINDOW.1 as f32);
    let start = bench.start();
    let mut h = Harness::new(bench).size(WINDOW.0, WINDOW.1);
    h.set_raster(Raster::OnDemand);
    h.take_damage()?;
    let mut samples = Vec::new();
    for _ in 0..steps {
        timed(&mut samples, || {
            h.send(start.clone());
            h.take_damage().map(drop)
        })?;
    }
    let stats = h.stats()?;
    Ok(Run {
        samples,
        counters: BTreeMap::from([("nodes", stats.nodes as u64), ("commands", stats.scene.commands as u64)]),
    })
}

/// The window thread of a GPU window while the pointer walks over a page of 5000 buttons and nothing else happens.
fn hover_gpu(steps: usize) -> Result<Run, HarnessError> {
    const STEP: f32 = 37.0;
    const FRAME_MS: u64 = 16;
    let mut h = Harness::new(Bench::new(&[Page::UiSpot5000], WINDOW.1 as f32)).size(WINDOW.0, WINDOW.1);
    h.set_raster(Raster::OnDemand);
    h.take_damage()?;
    let (width, height) = (WINDOW.0 as f32, WINDOW.1 as f32);
    let mut samples = Vec::new();
    for step in 0..steps {
        let way = step as f32 * STEP;
        timed(&mut samples, || {
            h.advance(FRAME_MS);
            h.hover((way % width, height / 4.0 + (way / 3.0) % (height / 2.0)))?;
            h.take_damage().map(drop)
        })?;
    }
    let stats = h.stats()?;
    Ok(Run {
        samples,
        counters: BTreeMap::from([("nodes", stats.nodes as u64), ("commands", stats.scene.commands as u64)]),
    })
}

fn table_sort(sorts: usize) -> Result<Run, HarnessError> {
    let mut h = windowed(Harness::new(loaded(Source::Synthetic(200_000))).size(1000, 600));
    h.frame()?;
    let mut samples = Vec::new();
    for index in 0..sorts {
        timed(&mut samples, || {
            h.send(FileMsg::Table(TableInput::Sort(index % 4)));
            h.frame().map(drop)
        })?;
    }
    Ok(Run {
        samples,
        counters: BTreeMap::from([("rows", h.app().order.len() as u64)]),
    })
}

fn mjpeg_1080p(frames: usize) -> Result<Run, HarnessError> {
    let (width, height) = (1920_u16, 1080_u16);
    let rgb: Vec<u8> = (0..u32::from(height))
        .flat_map(|y| (0..u32::from(width)).map(move |x| [(x / 8) as u8, (y / 5) as u8, ((x + y) / 12) as u8]))
        .flatten()
        .collect();
    let jpeg = imagia::Image::from_u8(u32::from(width), u32::from(height), imagia::ColorType::Rgb, rgb)
        .and_then(|image| {
            image.encode(imagia::Encode::Jpeg {
                quality: 85,
                subsampling: imagia::Subsampling::S422,
            })
        })
        .map_err(|error| HarnessError::NoSuchNode(format!("a test JPEG: {error}")))?;
    let mut decoder = MjpegDecoder::new();
    let mut samples = Vec::new();
    for _ in 0..frames {
        timed(&mut samples, || {
            decoder
                .decode(&jpeg)
                .map(drop)
                .map_err(|error| HarnessError::NoSuchNode(error.to_string()))
        })?;
    }
    Ok(Run {
        samples,
        counters: BTreeMap::from([("jpeg_bytes", jpeg.len() as u64)]),
    })
}

/// The window's side of a camera grid (nine streams of 480x270 I420 frames on the CPU renderer, each tile drawn a bit
/// smaller than its frames, as a decoder scaled to the tile delivers them): one step publishes a frame to every
/// stream and repaints what they changed.
fn video_tiles_cpu(steps: usize) -> Result<Run, HarnessError> {
    let (width, height) = (480_u32, 270_u32);
    let luma = (width * height) as usize;
    let buffer: Arc<Vec<u8>> = Arc::new(
        (0..luma + luma / 2)
            .map(|index| if index < luma { (index % 251) as u8 } else { 128 })
            .collect(),
    );
    let planes = packed_planes(PixelFormat::I420, width, height);
    let videos = Videos::new();
    let sources: Vec<FrameSource> = (0..MAX_CAMERAS).map(|index| videos.source(&source(index))).collect();
    let mut h = windowed(Harness::new(Wall::new(MAX_CAMERAS, (width, height))).size(1280, 720)).videos(videos);
    h.frame()?;
    let mut samples = Vec::new();
    for _ in 0..steps {
        for stream in &sources {
            let frame = VideoFrame::from_planes(PixelFormat::I420, (width, height), buffer.clone(), &planes)
                .map_err(|error| HarnessError::NoSuchNode(error.to_string()))?;
            stream.push(frame);
        }
        timed(&mut samples, || h.take_video_frames().map(drop))?;
    }
    Ok(Run {
        samples,
        counters: BTreeMap::from([("streams", MAX_CAMERAS as u64)]),
    })
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    let index = ((sorted.len().saturating_sub(1)) as f64 * q).round() as usize;
    sorted.get(index).copied().unwrap_or(0.0)
}

zelazo_ir::named_enum! {
    enum Scenario: "scenario" {
        SettingsHover => "settings_hover",
        EditorTyping => "editor_typing",
        AreaTyping => "area_typing",
        AreaSelection => "area_selection",
        ListScroll => "list_scroll",
        WheelGpu => "wheel_gpu",
        UiSpotGpu => "ui_spot_gpu",
        CardSpotGpu => "card_spot_gpu",
        CardFullGpu => "card_full_gpu",
        TextWallGpu => "text_wall_gpu",
        SliderSpotGpu => "slider_spot_gpu",
        ScrollNestedGpu => "scroll_nested_gpu",
        HoverGpu => "hover_gpu",
        TableSort => "table_sort",
        Mjpeg1080p => "mjpeg_1080p",
        VideoTilesCpu => "video_tiles_cpu",
    }
}

zelazo_ir::named_enum! {
    enum Flag: "option" {
        Quick => "--quick",
        Only => "--only",
    }
}

/// `--quick` and the one scenario `--only` names.
fn options() -> Result<(bool, Option<Scenario>), String> {
    let (mut quick, mut only) = (false, None);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.parse::<Flag>().map_err(|error| error.to_string())? {
            Flag::Quick => quick = true,
            Flag::Only => {
                let name = args.next().ok_or("--only needs a scenario")?;
                only = Some(name.parse::<Scenario>().map_err(|error| error.to_string())?);
            }
        }
    }
    Ok((quick, only))
}

impl Scenario {
    fn run(self, scale: impl Fn(usize) -> usize) -> Result<Run, HarnessError> {
        match self {
            Self::SettingsHover => settings_hover(scale(300)),
            Self::EditorTyping => editor_typing(scale(300)),
            Self::AreaTyping => area_keys(AreaKey::Letter, scale(60)),
            Self::AreaSelection => area_keys(AreaKey::Selection, scale(60)),
            Self::ListScroll => list_scroll(scale(300)),
            Self::WheelGpu => wheel_gpu(scale(300)),
            Self::UiSpotGpu => spot_gpu(Page::UiSpot5000, scale(100)),
            Self::CardSpotGpu => spot_gpu(Page::CardSpot2000, scale(50)),
            Self::CardFullGpu => spot_gpu(Page::CardFull500, scale(100)),
            Self::TextWallGpu => spot_gpu(Page::TextWall, scale(100)),
            Self::SliderSpotGpu => spot_gpu(Page::CostSlider, scale(100)),
            Self::ScrollNestedGpu => spot_gpu(Page::PathScrollNested, scale(100)),
            Self::HoverGpu => hover_gpu(scale(100)),
            Self::TableSort => table_sort(scale(20)),
            Self::Mjpeg1080p => mjpeg_1080p(scale(60)),
            Self::VideoTilesCpu => video_tiles_cpu(scale(100)),
        }
    }
}

fn main() -> ExitCode {
    let (quick, only) = match options() {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let scale = |full: usize| if quick { (full / 10).max(3) } else { full };
    for &name in Scenario::ALL {
        if only.is_some_and(|wanted| wanted != name) {
            continue;
        }
        match name.run(scale) {
            Ok(mut run) => {
                run.samples.sort_by(f64::total_cmp);
                let line = json!({
                    "name": name.as_str(),
                    "ops": run.samples.len(),
                    "median_ms": quantile(&run.samples, 0.5),
                    "p90_ms": quantile(&run.samples, 0.9),
                    "counters": run.counters,
                });
                println!("{line}");
            }
            Err(error) => {
                eprintln!("{name} failed: {error}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}
