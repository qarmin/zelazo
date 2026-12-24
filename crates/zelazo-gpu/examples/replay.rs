//! Draws a saved scene (`--scene FILE`, `Harness::save_scene`, the protocol's `screenshot` with `scene`) without the
//! application that made it: as a picture, compared between the renderers, cut down to the commands a failure needs,
//! or timed. `just replay` shows the usage.
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the answers and complaints of a command line tool"
)]

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant},
};

use zelazo_gpu::{
    GpuError,
    verify::{Backend, Check, Drawing, Offscreen, Verdict, shrink},
};
use zelazo_raster_cpu::{Frame, RenderError, SavedScene, SavedSceneError};
use zelazo_scene::DisplayList;
use zelazo_text::SharedText;

const USAGE: &str = "\
replay info FILE                    what the scene draws
replay render FILE OUT.png          one picture (--renderer cpu by default)
replay compare FILE [DIR]           every renderer and check; pictures of what failed go to DIR (tmp/replay)
replay shrink FILE OUT.json         the fewest commands that still fail the checks
replay bench FILE [RUNS]            time to draw the frame, first and again (20 runs)
options: --renderer cpu|wgpu|gles3|gl|gles2 and --check reference|regions|moved, both may repeat;
         --scale N draws it N times larger; --font FILE adds a font the application used, may repeat";
const RUNS: usize = 20;

zelazo_ir::named_enum! {
    enum Action: "command" {
        Info => "info",
        Render => "render",
        Compare => "compare",
        Shrink => "shrink",
        Bench => "bench",
    }
}

zelazo_ir::named_enum! {
    enum Flag: "option" {
        Renderer => "--renderer",
        Check => "--check",
        Scale => "--scale",
        Font => "--font",
    }
}

#[derive(Debug, thiserror::Error)]
enum ReplayError {
    #[error("{0}\n{USAGE}")]
    Usage(String),
    #[error("{path}: {reason}")]
    File { path: PathBuf, reason: std::io::Error },
    #[error(transparent)]
    Scene(#[from] SavedSceneError),
    #[error(transparent)]
    Gpu(#[from] GpuError),
    #[error(transparent)]
    Picture(#[from] RenderError),
    #[error("a font cannot be used: {0}")]
    Font(String),
}

struct Asked {
    action: Action,
    file: PathBuf,
    /// What follows the file: where to write, or how many runs.
    extra: Option<String>,
    backends: Vec<Backend>,
    checks: Vec<Check>,
    scale: f32,
    fonts: Vec<PathBuf>,
}

impl Asked {
    fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, ReplayError> {
        let usage = |error: &dyn std::fmt::Display| ReplayError::Usage(error.to_string());
        let (mut plain, mut backends, mut checks) = (Vec::new(), Vec::new(), Vec::new());
        let (mut scale, mut fonts) = (1.0_f32, Vec::new());
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if !arg.starts_with("--") {
                plain.push(arg);
                continue;
            }
            let flag: Flag = arg.parse().map_err(|error| usage(&error))?;
            let value = args.next().ok_or_else(|| usage(&format!("{flag} needs a value")))?;
            match flag {
                Flag::Renderer => backends.push(value.parse().map_err(|error| usage(&error))?),
                Flag::Check => checks.push(value.parse().map_err(|error| usage(&error))?),
                Flag::Scale => {
                    let number = value.parse::<f32>().ok().filter(|scale| (0.25..=8.0).contains(scale));
                    scale = number.ok_or_else(|| usage(&"--scale takes 0.25 to 8"))?;
                }
                Flag::Font => fonts.push(PathBuf::from(value)),
            }
        }
        let mut plain = plain.into_iter();
        let (Some(action), Some(file)) = (plain.next(), plain.next()) else {
            return Err(usage(&"a command and a file are needed"));
        };
        if checks.is_empty() {
            checks = Check::ALL.to_vec();
        }
        Ok(Self {
            action: action.parse().map_err(|error| usage(&error))?,
            file: PathBuf::from(file),
            extra: plain.next(),
            backends,
            checks,
            scale,
            fonts,
        })
    }

    fn backends(&self) -> &[Backend] {
        if self.backends.is_empty() {
            Backend::ALL
        } else {
            &self.backends
        }
    }

    fn output(&self) -> Result<PathBuf, ReplayError> {
        let missing = || ReplayError::Usage(format!("{} needs a file to write", self.action));
        self.extra.as_ref().map(PathBuf::from).ok_or_else(missing)
    }
}

struct Loaded {
    scene: SavedScene,
    text: SharedText,
}

impl Loaded {
    fn load(asked: &Asked) -> Result<Self, ReplayError> {
        let read = |path: &Path| {
            std::fs::read(path).map_err(|reason| ReplayError::File {
                path: path.to_path_buf(),
                reason,
            })
        };
        let text = String::from_utf8_lossy(&read(&asked.file)?).into_owned();
        let mut scene = SavedScene::from_json(&text)?;
        scene.list = scene.list.scaled(asked.scale);
        let side = |length: u32| ((length as f32 * asked.scale).round() as u32).max(1);
        scene.size = (side(scene.size.0), side(scene.size.1));
        let engine = SharedText::new();
        for path in &asked.fonts {
            let font = read(path)?;
            engine
                .with(|engine| engine.add_font(font))
                .map_err(|error| ReplayError::Font(error.to_string()))?;
        }
        Ok(Self { scene, text: engine })
    }

    fn drawing<'a>(&'a self, list: &'a DisplayList) -> Drawing<'a> {
        Drawing {
            list,
            assets: &self.scene.assets,
            size: self.scene.size,
            background: self.scene.background,
        }
    }

    fn reference(&self, list: &DisplayList) -> Result<Frame, ReplayError> {
        let mut cpu = Offscreen::new(Backend::Cpu, self.text.clone())?;
        Ok(cpu.draw(self.drawing(list), None)?)
    }
}

fn info(loaded: &Loaded) {
    let (width, height) = loaded.scene.size;
    println!("{width}x{height}, {:?}", loaded.scene.list.stats());
    for command in &loaded.scene.list.commands {
        let rect = command.op.rect();
        println!(
            "{} {:?} {}x{} at {},{}",
            command.key, command.part, rect.width, rect.height, rect.x, rect.y
        );
    }
}

fn compare(asked: &Asked, loaded: &Loaded) -> Result<bool, ReplayError> {
    let out = PathBuf::from(asked.extra.as_deref().unwrap_or("tmp/replay"));
    let list = &loaded.scene.list;
    let reference = loaded.reference(list)?;
    let mut passed = true;
    for backend in asked.backends() {
        let mut offscreen = match Offscreen::new(*backend, loaded.text.clone()) {
            Ok(made) => made,
            Err(error) => {
                println!("{backend}: not here, {error}");
                continue;
            }
        };
        for check in &asked.checks {
            let verdict = offscreen.check(*check, loaded.drawing(list), &reference)?;
            println!("{verdict}");
            if !verdict.passed() {
                passed = false;
                save(&verdict, &out)?;
            }
        }
    }
    Ok(passed)
}

fn save(verdict: &Verdict, out: &Path) -> Result<(), ReplayError> {
    let name = |what: &str| out.join(format!("{}-{}-{what}.png", verdict.backend, verdict.check));
    verdict.expected.save_png(&name("expected"))?;
    verdict.drawn.save_png(&name("drawn"))?;
    verdict.difference()?.save_png(&name("difference"))?;
    println!("  {}", name("difference").display());
    Ok(())
}

/// Shrinks for the first renderer and check that fail.
fn shrink_first(asked: &Asked, loaded: &Loaded) -> Result<bool, ReplayError> {
    let out = asked.output()?;
    for backend in asked.backends() {
        let Ok(mut offscreen) = Offscreen::new(*backend, loaded.text.clone()) else {
            println!("{backend}: not here");
            continue;
        };
        for check in &asked.checks {
            let mut fails = |list: &DisplayList| {
                let reference = loaded.reference(list).ok();
                let verdict = reference.and_then(|frame| offscreen.check(*check, loaded.drawing(list), &frame).ok());
                verdict.is_some_and(|verdict| !verdict.passed())
            };
            if !fails(&loaded.scene.list) {
                continue;
            }
            let small = shrink(&loaded.scene.list, fails);
            println!(
                "{backend} {check}: {} of {} commands are enough",
                small.commands.len(),
                loaded.scene.list.commands.len()
            );
            let scene = &loaded.scene;
            let kept = SavedScene::new(&small, &scene.assets, scene.size, scene.background);
            std::fs::write(&out, kept.to_json()?).map_err(|reason| ReplayError::File { path: out, reason })?;
            return Ok(true);
        }
    }
    println!("nothing fails");
    Ok(false)
}

fn bench(asked: &Asked, loaded: &Loaded) -> Result<(), ReplayError> {
    let runs = match &asked.extra {
        Some(text) => text
            .parse::<usize>()
            .ok()
            .filter(|runs| *runs > 0)
            .ok_or_else(|| ReplayError::Usage(format!("{text:?} is no number of runs")))?,
        None => RUNS,
    };
    println!("reading the pixels back is part of every time");
    for backend in asked.backends() {
        let Ok(mut offscreen) = Offscreen::new(*backend, loaded.text.clone()) else {
            println!("{backend}: not here");
            continue;
        };
        let drawing = loaded.drawing(&loaded.scene.list);
        let mut draw = || -> Result<Duration, ReplayError> {
            let start = Instant::now();
            offscreen.draw(drawing, None)?;
            Ok(start.elapsed())
        };
        let first = draw()?;
        let mut again = (0..runs).map(|_| draw()).collect::<Result<Vec<_>, _>>()?;
        again.sort_unstable();
        let ms = |time: Option<&Duration>| time.map_or(0.0, |time| time.as_secs_f64() * 1000.0);
        println!(
            "{backend}: first {:.2} ms, again median {:.2} ms, fastest {:.2} ms, slowest {:.2} ms, {} quads in {} draw calls",
            ms(Some(&first)),
            ms(again.get(runs / 2)),
            ms(again.first()),
            ms(again.last()),
            offscreen.stats().instances,
            offscreen.stats().draw_calls
        );
    }
    Ok(())
}

fn run() -> Result<bool, ReplayError> {
    let asked = Asked::parse(std::env::args().skip(1))?;
    let loaded = Loaded::load(&asked)?;
    match asked.action {
        Action::Info => info(&loaded),
        Action::Render => {
            let backend = asked.backends.first().copied().unwrap_or(Backend::Cpu);
            let mut offscreen = Offscreen::new(backend, loaded.text.clone())?;
            let frame = offscreen.draw(loaded.drawing(&loaded.scene.list), None)?;
            frame.save_png(&asked.output()?)?;
        }
        Action::Compare => return compare(&asked, &loaded),
        Action::Shrink => return shrink_first(&asked, &loaded),
        Action::Bench => bench(&asked, &loaded)?,
    }
    Ok(true)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}
