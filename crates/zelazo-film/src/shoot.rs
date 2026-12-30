//! One variant driven through the script on its own thread: the steps at their moments, a frame at each moment asked
//! for, everything sent to the thread that puts the films together.

use std::sync::{Arc, mpsc::SyncSender};

use zelazo_test::Harness;

use crate::{
    FilmError, Production,
    pointer::Pointer,
    script::{Action, Crop, Generic, Script, Step},
};

/// A rectangle of a frame in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// What a variant sends: first the size of its frames and the part each film shows, then its frames in order.
pub(crate) enum Shot {
    Ready { crops: Vec<PixelRect> },
    Frame(Arc<Frame>),
    Failed(FilmError),
}

pub(crate) struct Frame {
    pub width: u32,
    pub data: Vec<u8>,
}

/// Drives variant `index` through the script and sends a frame at each of `moments` (milliseconds, ascending); the
/// steps after the last moment run too, so a check without frames still carries out every step.
pub(crate) fn shoot<P: Production>(
    production: &P,
    script: &Script<P::Variant, P::Action>,
    index: usize,
    moments: &[u64],
    out: &SyncSender<Shot>,
) {
    if let Err(error) = drive(production, script, index, moments, out) {
        drop(out.send(Shot::Failed(error)));
    }
}

fn drive<P: Production>(
    production: &P,
    script: &Script<P::Variant, P::Action>,
    index: usize,
    moments: &[u64],
    out: &SyncSender<Shot>,
) -> Result<(), FilmError> {
    let Some(variant) = script.variants.get(index) else {
        return Err(FilmError::Render(format!("there is no variant {index}")));
    };
    let failed = |message: String| FilmError::Variant {
        variant: variant.id.clone(),
        message,
    };
    let (harness, mut stage) = production.harness(variant.setup.as_ref()).map_err(failed)?;
    let mut harness = harness.incremental();
    if let Some((width, height)) = script.size {
        harness.resize(width, height);
    }
    harness.settle();
    let crops = script
        .films
        .iter()
        .map(|film| {
            crop(&mut harness, film.crop.as_ref()).map_err(|message| FilmError::Film {
                film: film.file.display().to_string(),
                message: format!("variant {:?}: {message}", variant.id),
            })
        })
        .collect::<Result<_, _>>()?;
    if out.send(Shot::Ready { crops }).is_err() {
        return Ok(());
    }
    let mut clock = Clock {
        now: 0,
        next: 0,
        pointer: script.cursor.then(Pointer::default),
    };
    for &moment in moments {
        clock.run_until(production, &mut harness, &mut stage, &script.steps, moment)?;
        let frame = harness.frame().map_err(|error| FilmError::Render(error.to_string()))?;
        let (width, mut data) = (frame.width(), frame.data().to_vec());
        if let Some(pointer) = &clock.pointer {
            pointer.draw(
                &mut harness,
                script.steps.get(clock.next..).unwrap_or_default(),
                clock.now,
                &mut data,
                width,
            );
        }
        let frame = Frame { width, data };
        if out.send(Shot::Frame(Arc::new(frame))).is_err() {
            return Ok(());
        }
    }
    clock.run_until(production, &mut harness, &mut stage, &script.steps, script.duration_ms)
}

struct Clock {
    now: u64,
    next: usize,
    pointer: Option<Pointer>,
}

impl Clock {
    /// Every step due by `until` carried out at its own moment, then the clock moved on to `until`.
    fn run_until<P: Production>(
        &mut self,
        production: &P,
        harness: &mut Harness<P::App>,
        stage: &mut P::Stage,
        steps: &[Step<P::Action>],
        until: u64,
    ) -> Result<(), FilmError> {
        while let Some(step) = steps.get(self.next).filter(|step| step.at_ms <= until) {
            harness.advance(step.at_ms - self.now);
            self.now = step.at_ms;
            if let Some(pointer) = &mut self.pointer {
                pointer.arrive(harness, step);
            }
            act(production, harness, stage, &step.action).map_err(|message| FilmError::Step {
                index: self.next,
                message,
            })?;
            self.next += 1;
        }
        harness.advance(until - self.now);
        self.now = until;
        Ok(())
    }
}

fn act<P: Production>(
    production: &P,
    harness: &mut Harness<P::App>,
    stage: &mut P::Stage,
    action: &Action<P::Action>,
) -> Result<(), String> {
    let generic = match action {
        Action::App(action) => return production.act(harness, stage, action),
        Action::Generic(generic) => generic,
    };
    let result = match generic {
        Generic::Caption { .. } => Ok(()),
        Generic::Press { target } => harness.click(target.as_str()).map(drop),
        Generic::Type { target, text } => harness.type_text(target.as_str(), text),
        Generic::Replace { target, text } => harness.set_value(target.as_str(), text.as_str()),
        Generic::Key { chord } => harness.press_key(chord.key, chord.modifiers).map(drop),
        Generic::Scroll { target, dx, dy } => harness.rect(target.as_str()).and_then(|rect| {
            harness
                .scroll_at(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0, *dx, *dy)
                .map(drop)
        }),
    };
    result.map_err(|error| error.to_string())
}

fn crop<A: zelazo_app::App>(harness: &mut Harness<A>, crop: Option<&Crop>) -> Result<PixelRect, String> {
    let (width, height) = {
        let frame = harness.frame().map_err(|error| error.to_string())?;
        (frame.width(), frame.height())
    };
    let whole = PixelRect {
        x: 0,
        y: 0,
        width,
        height,
    };
    let rect = match crop {
        None => return Ok(whole),
        Some(Crop::Rect([x, y, w, h])) => PixelRect {
            x: *x,
            y: *y,
            width: *w,
            height: *h,
        },
        Some(Crop::Node(key)) => {
            let rect = harness.rect(key.as_str()).map_err(|error| error.to_string())?;
            let scale = harness.scale_factor();
            let pixel = |value: f32| (value * scale).round().max(0.0) as u32;
            PixelRect {
                x: pixel(rect.x),
                y: pixel(rect.y),
                width: pixel(rect.width),
                height: pixel(rect.height),
            }
        }
    };
    if rect.width == 0 || rect.height == 0 || rect.x + rect.width > width || rect.y + rect.height > height {
        return Err(format!(
            "the crop {}x{} at {},{} does not lie inside the {width}x{height} window",
            rect.width, rect.height, rect.x, rect.y
        ));
    }
    Ok(rect)
}
