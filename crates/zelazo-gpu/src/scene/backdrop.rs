//! What a backdrop asks of a GPU renderer: the quads before it drawn again into a texture of the window, blurred
//! across into another and down into a texture of its own box, which its quad then shows as a picture.

use zelazo_layout::Rect;
use zelazo_scene::{Command, MAX_BACKDROP_BLUR, Op, Radii, backdrop_reach};

use crate::{
    rects::PixelRect,
    scene::instances::{Instance, Place, Resources, boxed},
};

/// Texture numbers from here on name the blurred box of a backdrop (this number plus its place among the frame's
/// backdrops), not a picture.
pub(crate) const BACKDROP: u32 = 1 << 30;

/// One backdrop of a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Job {
    /// The whole pixels of its box the window shows, which its texture holds.
    pub shown: PixelRect,
    pub rect: Rect,
    pub radii: Radii,
    pub blur: f32,
    /// Its quad: the quads before it are what it blurs.
    pub quad: u32,
}

impl Job {
    pub(crate) fn sigma(&self) -> f32 {
        self.blur.clamp(0.0, MAX_BACKDROP_BLUR)
    }

    pub(crate) fn reach(&self) -> u32 {
        backdrop_reach(self.blur) as u32
    }

    /// The whole pixels of the window the passes read: the box grown by the reach, cut to a window of `size`.
    pub(crate) fn read(&self, size: (u32, u32)) -> PixelRect {
        let reach = self.reach();
        let (left, top) = (self.shown.x.saturating_sub(reach), self.shown.y.saturating_sub(reach));
        let right = (self.shown.x + self.shown.width + reach).min(size.0);
        let bottom = (self.shown.y + self.shown.height + reach).min(size.1);
        PixelRect {
            x: left,
            y: top,
            width: right.saturating_sub(left),
            height: bottom.saturating_sub(top),
        }
    }

    /// The rows the downward pass reads in the columns of the box: where the pass across writes.
    pub(crate) fn across(&self, size: (u32, u32)) -> PixelRect {
        let read = self.read(size);
        PixelRect {
            x: self.shown.x,
            y: read.y,
            width: self.shown.width,
            height: read.height,
        }
    }
}

/// The frame's backdrops in paint order, each with the quad that shows it.
pub(crate) fn with_quads(mut jobs: Vec<Job>, textured: &[(u32, u32)]) -> Vec<Job> {
    for &(quad, texture) in textured {
        if let Some(job) = texture
            .checked_sub(BACKDROP)
            .and_then(|index| jobs.get_mut(index as usize))
        {
            job.quad = quad;
        }
    }
    jobs
}

/// The quad of a backdrop command, its `visible` part of the `window`, showing the texture it returns.
pub(crate) fn backdrop_quad(
    command: &Command,
    visible: Rect,
    window: Rect,
    resources: &mut impl Resources,
    out: &mut Vec<Instance>,
) -> Option<u32> {
    let Op::Backdrop {
        rect,
        radii,
        blur,
        tint,
    } = command.op
    else {
        return None;
    };
    let frame = (window.width as u32, window.height as u32);
    let shown = PixelRect::covering(visible.x, visible.y, visible.width, visible.height, frame)?;
    let job = Job {
        shown,
        rect,
        radii,
        blur,
        quad: 0,
    };
    let texture = resources.backdrop(job)?;
    let shape = Rect::new(shown.x as f32, shown.y as f32, shown.width as f32, shown.height as f32);
    out.push(boxed(command, shape, tint, Place::params(None)));
    Some(texture)
}
