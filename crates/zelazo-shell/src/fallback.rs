//! What draws a window after its renderer failed: the same one on a new device, when it had drawn well for a while (a
//! driver reset, a card that came back after sleep), else the next simpler one. The application and its state stay,
//! and since every renderer draws the same frame, the user sees at most a slower window.

use std::{sync::Arc, time::Duration};

use zelazo_gpu::Attempt;
use zelazo_text::SharedText;

use crate::{
    gfx::{Gfx, Soft, describe_attempt},
    render::{Link, Reporter},
};

/// `ZELAZO_FAIL_FRAME=3,2`: the first painter of a window fails on its third frame, the one after it on its second,
/// to see what an application and its window make of it.
pub(crate) const FAIL_VARIABLE: &str = "ZELAZO_FAIL_FRAME";

/// A renderer that fails sooner than this after it was made is not made again.
const STEADY_AFTER: Duration = Duration::from_secs(30);

/// Which frame of the `nth` painter of a window is to fail, counted from 1.
pub(crate) fn fails_at(nth: u32) -> Option<u32> {
    let frames = std::env::var(FAIL_VARIABLE).ok()?;
    fails_in(&frames, nth)
}

fn fails_in(frames: &str, nth: u32) -> Option<u32> {
    let frame = frames.split(',').nth(usize::try_from(nth).ok()?)?;
    frame.trim().parse().ok().filter(|&frame| frame > 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    all(not(test), not(all(feature = "wgpu", feature = "glow"))),
    expect(dead_code, reason = "a build without a renderer never draws with it")
)]
pub(crate) enum Drawer {
    Wgpu,
    /// wgpu on a software adapter (WARP).
    WgpuSoftware,
    Glow,
    /// The frame of the CPU renderer as an OpenGL texture.
    CpuGl,
    Cpu,
}

impl Drawer {
    /// What a window drawn by this turns to. On Windows a window wgpu presented to through DXGI shows nothing else
    /// (decision 98), and a canvas keeps the kind of context it first gave.
    fn next(self) -> Option<Self> {
        match self {
            Self::Wgpu if cfg!(windows) => Some(Self::WgpuSoftware),
            Self::Wgpu if !cfg!(target_family = "wasm") => Some(Self::Glow),
            Self::Glow | Self::CpuGl => Some(Self::Cpu),
            Self::Wgpu | Self::WgpuSoftware | Self::Cpu => None,
        }
    }

    /// What to try, in order, after this one failed `age` after it was made.
    fn after_failure(self, age: Duration) -> impl Iterator<Item = Self> {
        let again = (age >= STEADY_AFTER).then_some(self);
        again
            .into_iter()
            .chain(std::iter::successors(self.next(), |drawer| drawer.next()))
    }

    /// For the startup report, when it draws because another renderer failed.
    pub fn drawing(self) -> &'static str {
        match self {
            Self::Wgpu => "the GPU, the display list drawn by wgpu on a new device: the one before failed",
            Self::WgpuSoftware => "wgpu on a software adapter: the graphics card failed",
            Self::Glow => "the GPU, the display list drawn by glow (OpenGL): the renderer before failed",
            Self::CpuGl => "the CPU reference renderer, uploaded to an OpenGL texture: the context before failed",
            Self::Cpu => "the CPU reference renderer: the renderer before failed",
        }
    }
}

impl Gfx {
    /// Puts another painter in place of the one that failed, on the same window; the errors of every try when there
    /// is none.
    pub(crate) fn replace_painter(&mut self, text: &SharedText) -> Result<(), String> {
        let threaded = self.link.threaded();
        // The surface and the thread of the old painter must be gone before another one takes the window.
        self.link = Link::none();
        let mut tried = Vec::new();
        for drawer in self.drawer.after_failure(self.made_at.elapsed()) {
            let soft = Soft {
                text: text.clone(),
                threaded,
                proxy: Reporter {
                    painter: self.reporter.painter + 1,
                    ..self.reporter.clone()
                },
                attempts: Vec::new(),
                drawing: drawer.drawing(),
            };
            match Self::drawn_by(drawer, &self.display, &self.window, soft) {
                Ok(mut made) => {
                    if let Err(error) = made.resize(self.size.0, self.size.1) {
                        tried.push(error.to_string());
                        continue;
                    }
                    *self = made;
                    return Ok(());
                }
                Err(attempts) => tried.extend(attempts.iter().map(describe_attempt)),
            }
        }
        Err(tried.join("; "))
    }

    fn drawn_by(
        drawer: Drawer,
        display: &winit::event_loop::OwnedDisplayHandle,
        window: &Arc<winit::window::Window>,
        soft: Soft,
    ) -> Result<Self, Vec<Attempt>> {
        match drawer {
            Drawer::Wgpu => Self::by_wgpu(display, window, soft, false),
            Drawer::WgpuSoftware => Self::by_wgpu(display, window, soft, true),
            Drawer::Glow => Self::by_glow(display, window, soft, true),
            Drawer::CpuGl => Self::by_glow(display, window, soft, false),
            Drawer::Cpu => Self::by_cpu(display, window, soft),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tried(drawer: Drawer, age: Duration) -> Vec<Drawer> {
        drawer.after_failure(age).collect()
    }

    #[test]
    fn a_renderer_that_fails_at_once_gives_way_to_the_next_simpler_one() {
        let wgpu: &[Drawer] = if cfg!(windows) {
            &[Drawer::WgpuSoftware]
        } else {
            &[Drawer::Glow, Drawer::Cpu]
        };
        assert_eq!(tried(Drawer::Wgpu, Duration::ZERO), wgpu);
        assert_eq!(tried(Drawer::CpuGl, Duration::ZERO), [Drawer::Cpu]);
        assert!(tried(Drawer::Cpu, Duration::ZERO).is_empty());
    }

    #[test]
    fn a_renderer_that_drew_for_a_while_is_made_again_first() {
        let first = |drawer| tried(drawer, STEADY_AFTER).first().copied();
        for drawer in [Drawer::Wgpu, Drawer::Glow, Drawer::CpuGl, Drawer::Cpu] {
            assert_eq!(first(drawer), Some(drawer));
        }
    }

    #[test]
    fn the_variable_names_the_failing_frame_of_every_painter_in_turn() {
        assert_eq!(fails_in("3, 2", 0), Some(3));
        assert_eq!(fails_in("3, 2", 1), Some(2));
        assert_eq!(fails_in("3, 2", 2), None);
        assert_eq!(fails_in("0", 0), None);
        assert_eq!(fails_in("soon", 0), None);
    }
}
