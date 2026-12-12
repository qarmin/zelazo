use rayon::prelude::*;

/// BT.601 limited-range 4:2:0 planes.
pub struct Planes {
    pub w: u32,
    pub h: u32,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

impl Planes {
    pub fn from_rgba(rgba: &[u8], w: u32, h: u32) -> Self {
        let (w, h) = (w as usize, h as usize);
        let (cw, ch) = (w / 2, h / 2);
        let mut y = vec![0u8; w * h];
        let mut u = vec![0u8; cw * ch];
        let mut v = vec![0u8; cw * ch];
        y.par_chunks_mut(w).enumerate().for_each(|(row, out)| {
            for (o, p) in out.iter_mut().zip(rgba[row * w * 4..].chunks_exact(4)) {
                *o = luma(p[0], p[1], p[2]);
            }
        });
        u.par_chunks_mut(cw).zip(v.par_chunks_mut(cw)).enumerate().for_each(|(row, (uo, vo))| {
            for cx in 0..cw {
                let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
                for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let i = ((row * 2 + dy) * w + cx * 2 + dx) * 4;
                    (r, g, b) = (r + rgba[i] as u32, g + rgba[i + 1] as u32, b + rgba[i + 2] as u32);
                }
                let (r, g, b) = ((r / 4) as i32, (g / 4) as i32, (b / 4) as i32);
                uo[cx] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128).clamp(0, 255) as u8;
                vo[cx] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128).clamp(0, 255) as u8;
            }
        });
        Self { w: w as u32, h: h as u32, y, u, v }
    }

    pub fn interleaved_uv(&self) -> Vec<u8> {
        self.u.iter().zip(&self.v).flat_map(|(&u, &v)| [u, v]).collect()
    }

    pub fn to_rgba(&self) -> Vec<u8> {
        let (w, cw) = (self.w as usize, self.w as usize / 2);
        let mut out = vec![255u8; w * self.h as usize * 4];
        out.par_chunks_mut(w * 4).enumerate().for_each(|(row, o)| {
            for x in 0..w {
                let c = (self.y[row * w + x] as i32 - 16) * 298;
                let d = self.u[(row / 2) * cw + x / 2] as i32 - 128;
                let e = self.v[(row / 2) * cw + x / 2] as i32 - 128;
                o[x * 4] = ((c + 409 * e + 128) >> 8).clamp(0, 255) as u8;
                o[x * 4 + 1] = ((c - 100 * d - 208 * e + 128) >> 8).clamp(0, 255) as u8;
                o[x * 4 + 2] = ((c + 516 * d + 128) >> 8).clamp(0, 255) as u8;
            }
        });
        out
    }
}

fn luma(r: u8, g: u8, b: u8) -> u8 {
    (16 + ((66 * r as u32 + 129 * g as u32 + 25 * b as u32 + 128) >> 8)) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_flat_colour() {
        let rgba: Vec<u8> = (0..16).flat_map(|_| [200u8, 100, 50, 255]).collect();
        let back = Planes::from_rgba(&rgba, 4, 4).to_rgba();
        for (a, b) in rgba.iter().zip(&back) {
            assert!((*a as i32 - *b as i32).abs() <= 3, "{a} vs {b}");
        }
    }
}
