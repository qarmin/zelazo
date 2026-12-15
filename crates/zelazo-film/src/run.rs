//! A script carried out: every variant on its own thread, the frames of one moment put together for each film and
//! sent to its video file or written as pictures.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
};

use crate::{
    FilmError, Production,
    compose::Composer,
    encode::Encoder,
    request::{FilmRequest, FilmTask},
    script::{Layout, Script, Variant},
    shoot::{Frame, PixelRect, Shot, shoot},
};

/// Frames a variant may draw ahead of the slowest one: enough to keep every thread busy, few enough for memory.
const AHEAD: usize = 2;
const FRAMES_EVERY_MS: u64 = 1000;
const PROGRESS_STEPS: u64 = 10;
const DEFAULT_COLUMNS: u32 = 3;

/// Does what `request` asks with the script it names; the result says what was written.
pub fn run<P: Production>(production: &P, request: &FilmRequest) -> Result<String, FilmError> {
    let path = request.script().map_err(FilmError::Script)?;
    let script = Script::read(path)?;
    let out = request.out_dir(path);
    let written = match &request.task {
        FilmTask::Check => return check(production, &script),
        FilmTask::Render => render(production, &script, &out)?,
        FilmTask::Frames { at } => frames(production, &script, &out, at)?,
    };
    Ok(written
        .iter()
        .map(|path| format!("wrote {}", path.display()))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// Carries out every step of every variant without drawing a frame: an unknown key, a crop outside the window or an
/// action the application refuses shows up in seconds instead of after a whole film.
pub fn check<P: Production>(production: &P, script: &Script<P::Variant, P::Action>) -> Result<String, FilmError> {
    roll(production, script, &[], &mut [])?;
    Ok(format!(
        "the script is fine: {} variants, {} steps, {} films of {} ms",
        script.variants.len(),
        script.steps.len(),
        script.films.len(),
        script.duration_ms
    ))
}

/// Every film of the script as a video file in `out`; the files written.
pub fn render<P: Production>(
    production: &P,
    script: &Script<P::Variant, P::Action>,
    out: &Path,
) -> Result<Vec<PathBuf>, FilmError> {
    std::fs::create_dir_all(out)?;
    let moments: Vec<u64> = (0..script.frame_count()).map(|frame| script.frame_ms(frame)).collect();
    let mut written = Vec::new();
    roll(
        production,
        script,
        &moments,
        &mut [Sink::Video {
            out: out.to_owned(),
            written: &mut written,
        }],
    )?;
    Ok(written)
}

/// Pictures of every film at the moments `at` (every second when empty) as PNG files in `out`.
pub fn frames<P: Production>(
    production: &P,
    script: &Script<P::Variant, P::Action>,
    out: &Path,
    at: &[u64],
) -> Result<Vec<PathBuf>, FilmError> {
    std::fs::create_dir_all(out)?;
    let mut moments: Vec<u64> = if at.is_empty() {
        (0..=script.duration_ms).step_by(FRAMES_EVERY_MS as usize).collect()
    } else {
        at.iter().map(|ms| (*ms).min(script.duration_ms)).collect()
    };
    moments.sort_unstable();
    moments.dedup();
    let mut written = Vec::new();
    roll(
        production,
        script,
        &moments,
        &mut [Sink::Pictures {
            out: out.to_owned(),
            written: &mut written,
        }],
    )?;
    Ok(written)
}

enum Sink<'a> {
    Video {
        out: PathBuf,
        written: &'a mut Vec<PathBuf>,
    },
    Pictures {
        out: PathBuf,
        written: &'a mut Vec<PathBuf>,
    },
}

/// One file (or series of pictures) being made: which variants it shows and how.
struct Output {
    path: PathBuf,
    variants: Vec<usize>,
    composer: Composer,
    encoder: Option<Encoder>,
    pictures: Vec<PathBuf>,
}

fn roll<P: Production>(
    production: &P,
    script: &Script<P::Variant, P::Action>,
    moments: &[u64],
    sinks: &mut [Sink<'_>],
) -> Result<(), FilmError> {
    std::thread::scope(|scope| {
        let receivers: Vec<_> = (0..script.variants.len())
            .map(|index| {
                let (sender, receiver) = mpsc::sync_channel(AHEAD);
                scope.spawn(move || shoot(production, script, index, moments, &sender));
                receiver
            })
            .collect();
        let crops = receivers
            .iter()
            .map(|receiver| match receive(receiver)? {
                Some(Shot::Ready { crops }) => Ok(crops),
                _ => Err(FilmError::Render("a variant stopped before its first frame".to_owned())),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut outputs = match sinks.first() {
            Some(sink) => outputs(script, &crops, sink)?,
            None => Vec::new(),
        };
        for (number, &moment) in (0..).zip(moments) {
            let frames = receivers
                .iter()
                .map(|receiver| match receive(receiver)? {
                    Some(Shot::Frame(frame)) => Ok(frame),
                    _ => Err(FilmError::Render(format!("a variant stopped before {moment} ms"))),
                })
                .collect::<Result<Vec<Arc<Frame>>, _>>()?;
            for output in &mut outputs {
                put(script, output, &frames, moment)?;
            }
            report_progress(number, moments.len() as u64);
        }
        for receiver in &receivers {
            while let Some(shot) = receive(receiver)? {
                drop(shot);
            }
        }
        finish(outputs, sinks)
    })
}

/// The next shot of a variant, `None` once it is done; a variant that failed is the error it failed with.
fn receive(receiver: &mpsc::Receiver<Shot>) -> Result<Option<Shot>, FilmError> {
    match receiver.recv() {
        Ok(Shot::Failed(error)) => Err(error),
        Ok(shot) => Ok(Some(shot)),
        Err(mpsc::RecvError) => Ok(None),
    }
}

fn outputs<V, A>(script: &Script<V, A>, crops: &[Vec<PixelRect>], sink: &Sink<'_>) -> Result<Vec<Output>, FilmError> {
    let video = matches!(sink, Sink::Video { .. });
    let (Sink::Video { out, .. } | Sink::Pictures { out, .. }) = sink;
    let mut outputs = Vec::new();
    for (index, film) in script.films.iter().enumerate() {
        let failed = |message: &str| FilmError::Film {
            film: film.file.display().to_string(),
            message: message.to_owned(),
        };
        let shown: Vec<(usize, &Variant<V>)> = script
            .shown(film)
            .into_iter()
            .filter_map(|variant| Some((variant, script.variants.get(variant)?)))
            .collect();
        let groups: Vec<(Vec<(usize, &Variant<V>)>, PathBuf)> = match film.layout {
            Layout::Grid => vec![(shown, out.join(&film.file))],
            Layout::Each => shown
                .into_iter()
                .map(|variant| (vec![variant], suffixed(&out.join(&film.file), &variant.1.id)))
                .collect(),
        };
        for (variants, path) in groups {
            let rects = variants
                .iter()
                .map(|(variant, _)| crops.get(*variant).and_then(|crops| crops.get(index)).copied())
                .collect::<Option<Vec<PixelRect>>>()
                .ok_or_else(|| failed("a variant has no crop"))?;
            if rects.iter().any(|rect| {
                (rect.width, rect.height) != rects.first().map_or((0, 0), |first| (first.width, first.height))
            }) {
                return Err(failed("the crop has a different size in different variants"));
            }
            let labels = variants.iter().map(|(_, variant)| variant.label.clone()).collect();
            let columns = match film.layout {
                Layout::Grid => film.columns.unwrap_or(DEFAULT_COLUMNS),
                Layout::Each => 1,
            };
            let composer = Composer::new(rects, labels, columns, film.scale, script.has_captions());
            let encoder = if video {
                Some(Encoder::start(
                    &path,
                    composer.board.width,
                    composer.board.height,
                    script.fps,
                )?)
            } else {
                None
            };
            outputs.push(Output {
                path,
                variants: variants.into_iter().map(|(variant, _)| variant).collect(),
                composer,
                encoder,
                pictures: Vec::new(),
            });
        }
    }
    Ok(outputs)
}

fn put<V, A>(script: &Script<V, A>, output: &mut Output, frames: &[Arc<Frame>], moment: u64) -> Result<(), FilmError> {
    let shown: Vec<Arc<Frame>> = output
        .variants
        .iter()
        .filter_map(|variant| frames.get(*variant).cloned())
        .collect();
    let (width, height) = (output.composer.board.width, output.composer.board.height);
    let picture = output.composer.compose(&shown, script.caption_at(moment))?;
    match output.encoder.as_mut() {
        Some(encoder) => encoder.push(picture),
        None => {
            let path = suffixed(&output.path.with_extension("png"), &format!("{moment:06}ms"));
            zelazo_raster_cpu::Frame::from_rgba(width, height, picture.to_vec())
                .and_then(|frame| frame.save_png(&path))
                .map_err(|error| FilmError::Render(error.to_string()))?;
            output.pictures.push(path);
            Ok(())
        }
    }
}

fn finish(outputs: Vec<Output>, sinks: &mut [Sink<'_>]) -> Result<(), FilmError> {
    let Some(Sink::Video { written, .. } | Sink::Pictures { written, .. }) = sinks.first_mut() else {
        return Ok(());
    };
    for output in outputs {
        match output.encoder {
            Some(encoder) => {
                encoder.finish()?;
                written.push(output.path);
            }
            None => written.extend(output.pictures),
        }
    }
    Ok(())
}

/// `dir/stem.ext` as `dir/stem-suffix.ext`.
fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let name = match path.extension() {
        Some(extension) => format!("{stem}-{suffix}.{}", extension.to_string_lossy()),
        None => format!("{stem}-{suffix}"),
    };
    path.with_file_name(name)
}

fn report_progress(number: u64, total: u64) {
    let step = (total / PROGRESS_STEPS).max(1);
    if (number + 1).is_multiple_of(step) {
        log::info!("film: {} of {total} frames", number + 1);
    }
}
