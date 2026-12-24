//! Whether a renderer draws a display list right, without a window: against the reference, and against itself with
//! only parts of the frame painted and with everything moved. The idea of drawing every case several ways and comparing
//! each with what its plain picture predicts is of GTK's `testsuite/gsk/compare-render.c`.

use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, Frame, compare, diff_frame};
use zelazo_scene::{Assets, DisplayList, NoAssets};
use zelazo_text::SharedText;
use zelazo_theme::Color;

#[cfg(feature = "glow")]
use crate::gl::{GlFramePresenter, GlHeadless, GlLevel, GlSceneRenderer};
#[cfg(feature = "wgpu")]
use crate::{Gpu, OffscreenTarget, SceneRenderer, read_pixels};
use crate::{error::GpuError, rects::PixelRect, stats::SceneFrameStats};

zelazo_ir::named_enum! {
    /// What draws. Only one OpenGL renderer may be alive on a thread: use each up before the next is made.
    pub enum Backend: "renderer" {
        Cpu => "cpu",
        Wgpu => "wgpu",
        Gles3 => "gles3",
        Gl => "gl",
        Gles2 => "gles2",
    }
}

zelazo_ir::named_enum! {
    /// What a frame is compared with.
    pub enum Check: "check" {
        /// The frame of the CPU renderer.
        Reference => "reference",
        /// Only some regions painted over a frame of another color: they show what the whole frame shows there, the
        /// rest is left alone.
        Regions => "regions",
        /// Everything drawn some whole pixels away: the same pixels, that much away.
        Moved => "moved",
    }
}

/// How far two pictures of one scene may lie apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub max_delta: u16,
    /// Percent of the pixels with a channel more than [`VISIBLE`] levels away.
    pub visible_percent: f64,
    /// Percent of the pixels with a channel more than [`CLOSE`] levels away.
    pub close_percent: f64,
}

/// Levels of a channel a person sees.
pub const VISIBLE: u8 = 24;
/// Levels of a channel two rasterizers differ by at the edge of a glyph or a corner.
pub const CLOSE: u8 = 4;

/// How far the moved picture is moved, in pixels: odd, so nothing falls on a tile or a halved level by luck.
const STEP: (u32, u32) = (13, 7);
const REGIONS: u32 = 6;
/// The frame the regions are painted over: no theme has it.
const LEFT_ALONE: Color = Color::rgb(255, 0, 255);

impl Check {
    pub const fn limits(self) -> Limits {
        match self {
            Self::Reference => Limits {
                max_delta: 64,
                visible_percent: 0.1,
                close_percent: 1.0,
            },
            Self::Regions | Self::Moved => Limits {
                max_delta: 1,
                visible_percent: 0.0,
                close_percent: 0.0,
            },
        }
    }
}

/// What to draw.
#[derive(Clone, Copy)]
pub struct Drawing<'a> {
    pub list: &'a DisplayList,
    pub assets: &'a dyn Assets,
    pub size: (u32, u32),
    pub background: Color,
}

/// What one check found.
#[derive(Clone, Debug)]
pub struct Verdict {
    pub backend: Backend,
    pub check: Check,
    pub visible_percent: f64,
    pub close_percent: f64,
    pub max_delta: u16,
    /// Where the pixels more than [`CLOSE`] levels away lie, or any other when none is that far.
    pub bounds: Option<Rect>,
    pub stats: SceneFrameStats,
    pub expected: Frame,
    pub drawn: Frame,
}

impl Verdict {
    pub fn passed(&self) -> bool {
        let limits = self.check.limits();
        self.max_delta <= limits.max_delta
            && self.visible_percent <= limits.visible_percent
            && self.close_percent <= limits.close_percent
    }

    /// The expected picture washed out, every pixel that differs in red.
    pub fn difference(&self) -> Result<Frame, GpuError> {
        let tolerance = if self.max_delta > u16::from(CLOSE) { CLOSE } else { 0 };
        diff_frame(&self.expected, &self.drawn, tolerance).map_err(readback)
    }
}

impl std::fmt::Display for Verdict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let result = if self.passed() { "ok" } else { "FAILED" };
        write!(
            f,
            "{} {}: {result}, {:.3}% over {VISIBLE}, {:.3}% over {CLOSE}, max delta {}",
            self.backend, self.check, self.visible_percent, self.close_percent, self.max_delta
        )?;
        match self.bounds {
            Some(at) => write!(f, ", within {}x{} at {},{}", at.width, at.height, at.x, at.y),
            None => Ok(()),
        }
    }
}

fn readback(error: impl std::fmt::Display) -> GpuError {
    GpuError::Readback(error.to_string())
}

enum Made {
    Cpu(Box<CpuRenderer>),
    #[cfg(feature = "wgpu")]
    Wgpu {
        gpu: &'static Gpu,
        renderer: Box<SceneRenderer>,
        target: Option<((u32, u32), OffscreenTarget)>,
    },
    #[cfg(feature = "glow")]
    Gl {
        context: Box<GlHeadless>,
        presenter: GlFramePresenter,
        renderer: Box<GlSceneRenderer>,
    },
}

/// A renderer without a window, which keeps what it drew last.
pub struct Offscreen {
    backend: Backend,
    made: Made,
    shown: Option<Frame>,
    stats: SceneFrameStats,
}

impl Offscreen {
    /// An error where the build or the machine has no such renderer.
    pub fn new(backend: Backend, text: SharedText) -> Result<Self, GpuError> {
        let made = match backend {
            Backend::Cpu => Made::Cpu(Box::new(CpuRenderer::new(text))),
            Backend::Wgpu => Self::wgpu(text)?,
            Backend::Gles3 | Backend::Gl | Backend::Gles2 => Self::gl(backend, text)?,
        };
        Ok(Self {
            backend,
            made,
            shown: None,
            stats: SceneFrameStats::default(),
        })
    }

    #[cfg(feature = "wgpu")]
    fn wgpu(text: SharedText) -> Result<Made, GpuError> {
        let gpu = Gpu::shared_headless()?;
        let renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text);
        Ok(Made::Wgpu {
            gpu,
            renderer: Box::new(renderer),
            target: None,
        })
    }

    #[cfg(not(feature = "wgpu"))]
    fn wgpu(_text: SharedText) -> Result<Made, GpuError> {
        Err(GpuError::NoAdapter("this build has no wgpu".to_owned()))
    }

    #[cfg(feature = "glow")]
    fn gl(backend: Backend, text: SharedText) -> Result<Made, GpuError> {
        let level = GlLevel::named(backend.as_str()).ok_or_else(|| GpuError::Gl(format!("{backend} is no OpenGL")))?;
        let context = GlHeadless::with_window(level, (1, 1))?;
        let gl = context.gl();
        Ok(Made::Gl {
            presenter: GlFramePresenter::new(gl, level)?,
            renderer: Box::new(GlSceneRenderer::new(gl, level, text)?),
            context: Box::new(context),
        })
    }

    #[cfg(not(feature = "glow"))]
    fn gl(_backend: Backend, _text: SharedText) -> Result<Made, GpuError> {
        Err(GpuError::Gl("this build has no glow".to_owned()))
    }

    pub const fn backend(&self) -> Backend {
        self.backend
    }

    /// The numbers of the last frame; those the CPU renderer has no part in stay 0.
    pub const fn stats(&self) -> SceneFrameStats {
        self.stats
    }

    /// Draws the whole frame, or only `regions` over what the last call left (of the same size), and reads it back.
    pub fn draw(&mut self, drawing: Drawing<'_>, regions: Option<&[PixelRect]>) -> Result<Frame, GpuError> {
        let Drawing {
            list,
            assets,
            size,
            background,
        } = drawing;
        match &mut self.made {
            Made::Cpu(renderer) => {
                let kept = self
                    .shown
                    .take()
                    .filter(|shown| (shown.width(), shown.height()) == size);
                let frame = if let (Some(regions), Some(mut frame)) = (regions, kept) {
                    let regions: Vec<Rect> = regions.iter().map(rect_of).collect();
                    renderer.repaint(&mut frame, list, &regions, background, assets);
                    frame
                } else {
                    let rendered = renderer.render(list, size.0, size.1, background, assets);
                    rendered.map_err(readback)?.frame
                };
                self.shown = Some(frame.clone());
                Ok(frame)
            }
            #[cfg(feature = "wgpu")]
            Made::Wgpu { gpu, renderer, target } => {
                let target = match target {
                    Some((made, target)) if *made == size => target,
                    other => {
                        let made = OffscreenTarget::new(&gpu.device, size.0, size.1);
                        &other.insert((size, made)).1
                    }
                };
                self.stats = renderer.prepare(&gpu.device, &gpu.queue, list, assets, size, background);
                let mut encoder = gpu
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                match regions {
                    Some(regions) => renderer.draw_regions(&mut encoder, &target.view, regions),
                    None => renderer.draw(&mut encoder, &target.view),
                }
                gpu.queue.submit([encoder.finish()]);
                Frame::from_rgba(size.0, size.1, read_pixels(&gpu.device, &gpu.queue, target)?).map_err(readback)
            }
            #[cfg(feature = "glow")]
            Made::Gl {
                context,
                presenter,
                renderer,
            } => {
                let gl = context.gl();
                let (canvas, _) = presenter.canvas(gl, size)?;
                self.stats = renderer.prepare(gl, list, assets, size, background);
                if let Some(error) = renderer.take_refused() {
                    return Err(error);
                }
                match regions {
                    Some(regions) => renderer.draw_regions(gl, &canvas, regions),
                    None => renderer.draw(gl, &canvas),
                }
                Frame::from_rgba(size.0, size.1, canvas.read_pixels(gl)?).map_err(readback)
            }
        }
    }

    /// Draws `drawing` the way `check` says and compares it with what it should be; `reference` is the frame of the
    /// CPU renderer.
    pub fn check(&mut self, check: Check, drawing: Drawing<'_>, reference: &Frame) -> Result<Verdict, GpuError> {
        let (expected, drawn) = match check {
            Check::Reference => (reference.clone(), self.draw(drawing, None)?),
            Check::Regions => {
                let whole = self.draw(drawing, None)?;
                let empty = Drawing {
                    list: &DisplayList::default(),
                    assets: &NoAssets,
                    background: LEFT_ALONE,
                    ..drawing
                };
                let blank = self.draw(empty, None)?;
                let regions = regions(drawing.size);
                let drawn = self.draw(drawing, Some(&regions))?;
                (pasted(&blank, &whole, &regions)?, drawn)
            }
            Check::Moved => {
                let whole = self.draw(drawing, None)?;
                let (x, y) = (STEP.0.min(drawing.size.0 - 1), STEP.1.min(drawing.size.1 - 1));
                let list = drawing.list.moved(x as f32, y as f32);
                let moved = self.draw(Drawing { list: &list, ..drawing }, None)?;
                let (width, height) = (drawing.size.0 - x, drawing.size.1 - y);
                let part = |frame: &Frame, x, y| frame.crop(x, y, width, height).map_err(readback);
                (part(&whole, 0, 0)?, part(&moved, x, y)?)
            }
        };
        let far = compare(&expected, &drawn, VISIBLE).map_err(readback)?;
        let near = compare(&expected, &drawn, CLOSE).map_err(readback)?;
        let any = compare(&expected, &drawn, 0).map_err(readback)?;
        let bounds = near.bounds.or(any.bounds);
        Ok(Verdict {
            backend: self.backend,
            check,
            visible_percent: far.percent(),
            close_percent: near.percent(),
            max_delta: any.max_delta,
            bounds: bounds.map(|at| Rect::new(at.x as f32, at.y as f32, at.width as f32, at.height as f32)),
            stats: self.stats,
            expected,
            drawn,
        })
    }
}

fn rect_of(region: &PixelRect) -> Rect {
    Rect::new(
        region.x as f32,
        region.y as f32,
        region.width as f32,
        region.height as f32,
    )
}

/// Regions spread over a frame of `size`, some over each other, the same ones every time.
fn regions(size: (u32, u32)) -> Vec<PixelRect> {
    // Steps of the golden ratio leave no large part of the frame out and fall on no grid.
    let spread = |index: u32, of: u32| (f64::from(index) * 0.618_034).fract() * f64::from(of);
    (0..REGIONS)
        .filter_map(|index| {
            let (x, y) = (
                spread(index + 1, size.0),
                f64::from(index) / f64::from(REGIONS) * f64::from(size.1),
            );
            let (width, height) = (
                spread(index + 3, size.0 / 2) + 9.0,
                f64::from(size.1) / f64::from(REGIONS) * 1.3,
            );
            PixelRect::covering(x as f32, y as f32, width as f32, height as f32, size)
        })
        .collect()
}

/// `under` with the pixels of `over` in `regions`.
fn pasted(under: &Frame, over: &Frame, regions: &[PixelRect]) -> Result<Frame, GpuError> {
    let mut data = under.data().to_vec();
    let stride = under.width() as usize * 4;
    for region in regions {
        for row in region.y..region.y + region.height {
            let start = row as usize * stride + region.x as usize * 4;
            let span = start..start + region.width as usize * 4;
            if let (Some(to), Some(from)) = (data.get_mut(span.clone()), over.data().get(span)) {
                to.copy_from_slice(from);
            }
        }
    }
    Frame::from_rgba(under.width(), under.height(), data).map_err(readback)
}

/// The fewest commands of `list` for which `fails` still holds, found by leaving out ever smaller runs of them; `list`
/// itself when it does not fail.
pub fn shrink(list: &DisplayList, mut fails: impl FnMut(&DisplayList) -> bool) -> DisplayList {
    let mut left = list.clone();
    if !fails(&left) {
        return left;
    }
    let mut run = left.commands.len().div_ceil(2);
    while run > 0 {
        let mut at = 0;
        while at < left.commands.len() {
            let mut without = left.clone();
            without.commands.drain(at..(at + run).min(left.commands.len()));
            if fails(&without) {
                left = without;
            } else {
                at += run;
            }
        }
        run = if run == 1 { 0 } else { run.div_ceil(2) };
    }
    left
}

#[cfg(test)]
mod tests {
    use zelazo_ir::NodeKey;
    use zelazo_scene::{Command, Op, Part, Radii};

    use super::*;

    fn fills(count: u8) -> DisplayList {
        (0..count)
            .map(|index| {
                let op = Op::Fill {
                    rect: Rect::new(f32::from(index) * 9.5, f32::from(index) * 4.0, 30.0, 12.0),
                    radii: Radii::all(4.0),
                    color: Color::rgba(200, index * 20, 90, 200),
                };
                Command::new(NodeKey::new(format!("n{index}")), Part::Fill, None, op)
            })
            .collect()
    }

    #[test]
    fn shrinking_leaves_only_the_commands_the_failure_needs() {
        let list = fills(12);
        let holds = |list: &DisplayList, key: &str| list.commands.iter().any(|command| command.key.as_str() == key);
        let small = shrink(&list, |list| holds(list, "n3") && holds(list, "n10"));
        let keys: Vec<&str> = small.commands.iter().map(|command| command.key.as_str()).collect();
        assert_eq!(keys, ["n3", "n10"]);
        assert_eq!(shrink(&list, |_| false), list);
        assert_eq!(shrink(&list, |_| true).commands.len(), 0);
    }

    #[test]
    fn the_reference_renderer_passes_its_own_checks_and_a_wrong_picture_fails() {
        let list = fills(8);
        let drawing = Drawing {
            list: &list,
            assets: &NoAssets,
            size: (120, 60),
            background: Color::rgb(20, 24, 30),
        };
        let mut cpu = Offscreen::new(Backend::Cpu, SharedText::new()).unwrap();
        let reference = cpu.draw(drawing, None).unwrap();
        for check in Check::ALL {
            let verdict = cpu.check(*check, drawing, &reference).unwrap();
            assert!(verdict.passed(), "{verdict}");
        }
        let wrong = Drawing {
            list: &fills(7),
            ..drawing
        };
        let verdict = cpu.check(Check::Reference, wrong, &reference).unwrap();
        assert!(!verdict.passed(), "{verdict}");
        assert!(verdict.to_string().contains("FAILED") && verdict.bounds.is_some());
    }

    #[test]
    fn a_frame_smaller_than_the_step_is_still_checked() {
        let list = fills(1);
        let drawing = Drawing {
            list: &list,
            assets: &NoAssets,
            size: (3, 2),
            background: Color::rgb(20, 24, 30),
        };
        let mut cpu = Offscreen::new(Backend::Cpu, SharedText::new()).unwrap();
        let reference = cpu.draw(drawing, None).unwrap();
        for check in Check::ALL {
            assert!(cpu.check(*check, drawing, &reference).unwrap().passed());
        }
    }
}
