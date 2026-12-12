use crate::layout::Rect;
use std::collections::VecDeque;
use std::num::NonZeroU32;
use std::time::Instant;

/// Retained 0x00RRGGBB framebuffer plus the damage history needed to refill softbuffer's age-N buffers.
pub struct Presenter {
    pub store: Vec<u32>,
    pub w: u32,
    pub h: u32,
    history: VecDeque<Vec<Rect>>,
    pub last_age: u8,
}

pub struct PresentTimes {
    pub copy_ms: f64,
    pub present_ms: f64,
}

impl Presenter {
    pub fn new(w: u32, h: u32) -> Self {
        Self { store: vec![0; (w * h) as usize], w, h, history: VecDeque::new(), last_age: 0 }
    }

    pub fn full(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    pub fn present<D: raw_window_handle::HasDisplayHandle, W: raw_window_handle::HasWindowHandle>(
        &mut self,
        surface: &mut softbuffer::Surface<D, W>,
        damage: &[Rect],
        overlay: impl FnOnce(&mut [u32], u32),
    ) -> Result<PresentTimes, softbuffer::SoftBufferError> {
        let t0 = Instant::now();
        let mut buffer = surface.buffer_mut()?;
        let age = buffer.age() as usize;
        self.last_age = age as u8;
        let full = [self.full()];
        let owned;
        let to_copy: &[Rect] = if age == 0 || age - 1 > self.history.len() {
            &full
        } else {
            owned = damage.iter().chain(self.history.iter().take(age - 1).flatten()).copied().collect::<Vec<_>>();
            &owned
        };
        let w = self.w as usize;
        for r in to_copy {
            let r = r.clamp_to(self.w, self.h);
            for y in r.y..r.bottom() {
                let row = y as usize * w;
                buffer[row + r.x as usize..row + r.right() as usize].copy_from_slice(&self.store[row + r.x as usize..row + r.right() as usize]);
            }
        }
        overlay(&mut buffer, self.w);
        self.history.push_front(damage.to_vec());
        self.history.truncate(8);
        let copy_ms = t0.elapsed().as_secs_f64() * 1e3;
        let t1 = Instant::now();
        let rects: Vec<softbuffer::Rect> = damage
            .iter()
            .map(|r| r.clamp_to(self.w, self.h))
            .filter(|r| !r.is_empty())
            .map(|r| softbuffer::Rect { x: r.x, y: r.y, width: NonZeroU32::new(r.w).expect("nonzero"), height: NonZeroU32::new(r.h).expect("nonzero") })
            .collect();
        if age == 0 || rects.is_empty() {
            buffer.present()?;
        } else {
            buffer.present_with_damage(&rects)?;
        }
        Ok(PresentTimes { copy_ms, present_ms: t1.elapsed().as_secs_f64() * 1e3 })
    }
}

pub fn xrgb_to_rgba(px: &[u32]) -> Vec<u8> {
    px.iter().flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8, 255]).collect()
}
