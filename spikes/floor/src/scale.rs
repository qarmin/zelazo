use crate::layout::Rect;
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Nearest,
    Rows,
    FirNearest,
    FirBilinear,
    FirBox,
}

impl Mode {
    pub fn from_env() -> Self {
        match std::env::var("FLOOR_CPU_MODE").as_deref() {
            Ok("rows") => Mode::Rows,
            Ok("fir-nearest") => Mode::FirNearest,
            Ok("fir-bilinear") => Mode::FirBilinear,
            Ok("fir-box") => Mode::FirBox,
            _ => Mode::Nearest,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Nearest => "nearest",
            Mode::Rows => "rows",
            Mode::FirNearest => "fir-nearest",
            Mode::FirBilinear => "fir-bilinear",
            Mode::FirBox => "fir-box",
        }
    }
}

/// RGBA bytes (little endian u32: r | g<<8 | b<<16 | a<<24) to 0x00RRGGBB.
#[inline(always)]
fn to_xrgb(p: u32) -> u32 {
    ((p & 0xff) << 16) | (p & 0xff00) | ((p >> 16) & 0xff)
}

pub struct TileScaler {
    pub rect: Rect,
    mode: Mode,
    bands: usize,
    scratch: Vec<u32>,
    xmap: Vec<u32>,
    resizers: Vec<Resizer>,
}

impl TileScaler {
    pub fn new(rect: Rect, mode: Mode, bands: usize, src_w: u32) -> Self {
        Self {
            rect,
            mode,
            bands,
            scratch: vec![0; (rect.w * rect.h) as usize],
            xmap: (0..rect.w).map(|x| ((x as u64 * 2 + 1) * src_w as u64 / (rect.w as u64 * 2)) as u32).collect(),
            resizers: (0..bands).map(|_| Resizer::new()).collect(),
        }
    }

    /// Scales `src` (RGBA8, sw x sh) into the tile scratch as 0x00RRGGBB, optionally with `bands` rayon tasks.
    pub fn scale(&mut self, src: &[u8], sw: u32, sh: u32) {
        let (tw, th) = (self.rect.w as usize, self.rect.h as usize);
        let band_rows = th.div_ceil(self.bands);
        let (mode, xmap) = (self.mode, &self.xmap);
        if self.bands == 1 {
            scale_band(mode, xmap, &mut self.resizers[0], src, sw, sh, tw, th, 0, &mut self.scratch);
            return;
        }
        self.scratch
            .par_chunks_mut(band_rows * tw)
            .zip(self.resizers.par_iter_mut())
            .enumerate()
            .for_each(|(i, (out, resizer))| scale_band(mode, xmap, resizer, src, sw, sh, tw, th, i * band_rows, out));
    }

    pub fn blit_to(&self, store: &mut [u32], stride: u32) {
        let (tw, r) = (self.rect.w as usize, self.rect);
        for (row, line) in self.scratch.chunks_exact(tw).enumerate() {
            let o = (r.y as usize + row) * stride as usize + r.x as usize;
            store[o..o + tw].copy_from_slice(line);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn scale_band(mode: Mode, xmap: &[u32], resizer: &mut Resizer, src: &[u8], sw: u32, sh: u32, tw: usize, th: usize, y0: usize, out: &mut [u32]) {
    let rows = out.len() / tw;
    match mode {
        Mode::Nearest => {
            for (r, line) in out.chunks_exact_mut(tw).enumerate() {
                let sy = ((y0 + r) * 2 + 1) * sh as usize / (th * 2);
                for (x, o) in line.iter_mut().enumerate() {
                    let sx = (x * 2 + 1) * sw as usize / (tw * 2);
                    let i = (sy * sw as usize + sx) * 4;
                    *o = to_xrgb(u32::from_le_bytes([src[i], src[i + 1], src[i + 2], src[i + 3]]));
                }
            }
        }
        Mode::Rows => {
            let src32: &[u32] = bytemuck::try_cast_slice(src).expect("aligned source");
            for (r, line) in out.chunks_exact_mut(tw).enumerate() {
                let sy = ((y0 + r) * 2 + 1) * sh as usize / (th * 2);
                let srow = &src32[sy * sw as usize..(sy + 1) * sw as usize];
                for (o, &sx) in line.iter_mut().zip(xmap) {
                    *o = to_xrgb(srow[sx as usize]);
                }
            }
        }
        Mode::FirNearest | Mode::FirBilinear | Mode::FirBox => {
            let alg = match mode {
                Mode::FirNearest => ResizeAlg::Nearest,
                Mode::FirBilinear => ResizeAlg::Convolution(FilterType::Bilinear),
                _ => ResizeAlg::Convolution(FilterType::Box),
            };
            let src_img = ImageRef::new(sw, sh, src, PixelType::U8x4).expect("src image");
            let top = y0 as f64 * sh as f64 / th as f64;
            let height = rows as f64 * sh as f64 / th as f64;
            let opts = ResizeOptions::new().resize_alg(alg).crop(0.0, top, sw as f64, height);
            let bytes: &mut [u8] = bytemuck::cast_slice_mut(out);
            let mut dst = Image::from_slice_u8(tw as u32, rows as u32, bytes, PixelType::U8x4).expect("dst image");
            resizer.resize(&src_img, &mut dst, &opts).expect("resize");
            for o in out.iter_mut() {
                *o = to_xrgb(*o);
            }
        }
    }
}
