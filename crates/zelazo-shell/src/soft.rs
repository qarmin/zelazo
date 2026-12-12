use std::num::NonZeroU32;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use softbuffer::{Context, Surface};
use winit::event_loop::OwnedDisplayHandle;
use winit::window::Window;
use zelazo_gpu::{GpuError, PixelRect};
use zelazo_raster_cpu::CpuRenderer;
use zelazo_scene::{DisplayList, NoAssets};
use zelazo_text::SharedText;

use crate::frame::{Content, Frame};
use crate::painter::{Report, Shown, micros};

/// Shows the CPU renderer's frame by writing it into the window's own pixel buffer (X11 shared memory, a Wayland
/// buffer), so only the damaged pixels are converted and sent and no GPU driver is loaded at all.
pub(crate) struct SoftPainter {
    window: Arc<Window>,
    surface: Surface<OwnedDisplayHandle, Arc<Window>>,
    size: (u32, u32),
    configured: Option<(u32, u32)>,
    /// The last presented frame had the debug overlay, which the next frame must cover again.
    overlaid: bool,
    /// The regions the last presented frame changed; `None` when unknown or when a buffer still holds an overlay.
    last_damage: Option<Vec<PixelRect>>,
    overlay: Option<CpuRenderer>,
    text: SharedText,
}

#[expect(clippy::needless_pass_by_value, reason = "used as `map_err(failed)`")]
fn failed(error: softbuffer::SoftBufferError) -> GpuError {
    GpuError::Surface(error.to_string())
}

impl SoftPainter {
    pub fn new(display: OwnedDisplayHandle, window: Arc<Window>, text: SharedText) -> Result<Self, GpuError> {
        let context = Context::new(display).map_err(failed)?;
        let surface = Surface::new(&context, Arc::clone(&window)).map_err(failed)?;
        let actual = window.inner_size();
        Ok(Self {
            window,
            surface,
            size: (actual.width, actual.height),
            configured: None,
            overlaid: false,
            last_damage: None,
            overlay: None,
            text,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
    }

    pub fn show(&mut self, frame: Frame) -> Result<Report, GpuError> {
        let Frame {
            size,
            content,
            damage,
            overlay,
            started,
        } = frame;
        let (Some(width), Some(height)) = (NonZeroU32::new(size.0), NonZeroU32::new(size.1)) else {
            return Ok(Report::lost(content.into_pixels(), false));
        };
        if size != self.size {
            return Ok(Report::lost(content.into_pixels(), false));
        }
        let Content::Pixels(rgba) = content else {
            return Ok(Report::lost(None, false));
        };
        let expected = size.0 as usize * size.1 as usize * 4;
        if rgba.len() != expected {
            return Err(GpuError::FrameSize {
                width: size.0,
                height: size.1,
                expected,
                actual: rgba.len(),
            });
        }
        if self.configured != Some(size) {
            self.surface.resize(width, height).map_err(failed)?;
            self.configured = Some(size);
        }
        let composed = match &overlay {
            Some(list) => Some(self.compose(&rgba, size, list)?),
            None => None,
        };
        let source = composed
            .as_ref()
            .map_or(rgba.as_slice(), zelazo_raster_cpu::Frame::data);
        let mut buffer = self.surface.buffer_mut().map_err(failed)?;
        let whole = [PixelRect {
            x: 0,
            y: 0,
            width: size.0,
            height: size.1,
        }];
        let fresh = damage
            .as_deref()
            .filter(|regions| !regions.is_empty() && !self.overlaid && composed.is_none());
        let stale = fresh.and_then(|fresh| stale_regions(buffer.age(), fresh, self.last_damage.as_deref()));
        let regions = stale.as_deref().unwrap_or(&whole);
        let mut bytes = 0;
        let mut rects = Vec::with_capacity(regions.len());
        for region in regions {
            let right = region.x.saturating_add(region.width).min(size.0);
            let bottom = region.y.saturating_add(region.height).min(size.1);
            let (Some(rect_width), Some(rect_height)) = (
                NonZeroU32::new(right.saturating_sub(region.x)),
                NonZeroU32::new(bottom.saturating_sub(region.y)),
            ) else {
                continue;
            };
            let columns = region.x as usize..right as usize;
            convert(
                source,
                &mut buffer,
                size.0 as usize,
                &columns,
                region.y as usize..bottom as usize,
            );
            bytes += rect_width.get() as usize * rect_height.get() as usize * 4;
            rects.push(softbuffer::Rect {
                x: region.x,
                y: region.y,
                width: rect_width,
                height: rect_height,
            });
        }
        let clean = !self.overlaid && composed.is_none();
        self.overlaid = composed.is_some();
        let painted = Instant::now();
        self.window.pre_present_notify();
        match (&stale, fresh) {
            (Some(_), Some(fresh)) => {
                let changed: Vec<_> = rects.iter().take(fresh.len()).copied().collect();
                buffer.present_with_damage(&changed).map_err(failed)?;
            }
            _ => buffer.present().map_err(failed)?,
        }
        // The next buffer but one showed the frames with an overlay: whole frames until neither did.
        self.last_damage = damage.filter(|_| clean);
        Ok(Report {
            shown: Some(Shown {
                bytes: bytes as u64,
                regions: rects.len() as u64,
                scene: None,
                paint_us: micros(started, painted),
                present_us: micros(painted, Instant::now()),
                gpu_us: None,
            }),
            lost: false,
            retry: false,
            pixels: Some(rgba),
        })
    }

    fn compose(
        &mut self,
        rgba: &[u8],
        size: (u32, u32),
        list: &DisplayList,
    ) -> Result<zelazo_raster_cpu::Frame, GpuError> {
        let mut frame = zelazo_raster_cpu::Frame::from_rgba(size.0, size.1, rgba.to_vec())
            .map_err(|error| GpuError::Surface(error.to_string()))?;
        let text = &self.text;
        self.overlay
            .get_or_insert_with(|| CpuRenderer::new(text.clone()))
            .draw_over(&mut frame, list, &NoAssets);
        Ok(frame)
    }
}

/// What to write into a window buffer last shown `age` frames ago so it holds this frame: the frame's damage, and
/// for a buffer two frames old (Wayland and X11 swap two) also the last frame's damage, which it missed. `None` when
/// the whole frame has to be written: a new buffer, an older one, or a last frame written whole.
pub(crate) fn stale_regions(age: u8, damage: &[PixelRect], last: Option<&[PixelRect]>) -> Option<Vec<PixelRect>> {
    match (age, last) {
        (1, _) => Some(damage.to_vec()),
        (2, Some(last)) => {
            let both: Vec<PixelRect> = damage.iter().chain(last).copied().collect();
            let kept = both.iter().enumerate().filter(|&(index, region)| {
                !both.iter().enumerate().any(|(other, cover)| {
                    other != index && covers(cover, region) && (other < index || !covers(region, cover))
                })
            });
            Some(kept.map(|(_, region)| *region).collect())
        }
        _ => None,
    }
}

fn covers(outer: &PixelRect, inner: &PixelRect) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && outer.x + outer.width >= inner.x + inner.width
        && outer.y + outer.height >= inner.y + inner.height
}

/// RGBA rows of `source` into the window's 0RGB pixels.
fn convert(source: &[u8], target: &mut [u32], width: usize, columns: &Range<usize>, rows: Range<usize>) {
    for row in rows {
        let start = row * width;
        let (Some(from), Some(to)) = (
            source.get((start + columns.start) * 4..(start + columns.end) * 4),
            target.get_mut(start + columns.start..start + columns.end),
        ) else {
            continue;
        };
        for (pixel, &bytes) in to.iter_mut().zip(from.as_chunks::<4>().0) {
            let rgba = u32::from_le_bytes(bytes);
            *pixel = (rgba & 0xff) << 16 | rgba & 0xff00 | (rgba >> 16) & 0xff;
        }
    }
}

#[cfg(test)]
mod tests {
    use zelazo_gpu::PixelRect;

    use super::{convert, stale_regions};

    fn rect(x: u32) -> PixelRect {
        PixelRect {
            x,
            y: 0,
            width: 1,
            height: 1,
        }
    }

    #[test]
    fn a_buffer_two_frames_old_also_gets_what_the_last_frame_changed() {
        let (now, last) = ([rect(1)], [rect(2)]);
        assert_eq!(stale_regions(1, &now, Some(&last)), Some(vec![rect(1)]));
        assert_eq!(stale_regions(2, &now, Some(&last)), Some(vec![rect(1), rect(2)]));
        assert_eq!(stale_regions(2, &now, None), None, "the last frame was written whole");
        let wide = PixelRect { width: 5, ..rect(0) };
        assert_eq!(
            stale_regions(2, &[wide], Some(&[rect(1), wide])),
            Some(vec![wide]),
            "each pixel once"
        );
        assert_eq!(stale_regions(0, &now, Some(&last)), None, "a new buffer");
        assert_eq!(stale_regions(3, &now, Some(&last)), None);
    }

    #[test]
    fn converts_only_the_given_columns_and_rows_to_0rgb() {
        let source: Vec<u8> = (0..2 * 3 * 4).map(|byte| byte * 10).collect();
        let mut target = vec![u32::MAX; 6];
        convert(&source, &mut target, 3, &(1..3), 1..2);
        assert_eq!(
            target,
            [u32::MAX, u32::MAX, u32::MAX, u32::MAX, 0x00a0_aab4, 0x00c8_d2dc]
        );
    }
}
