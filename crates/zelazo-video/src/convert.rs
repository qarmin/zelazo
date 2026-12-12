use std::sync::OnceLock;

use crate::format::{Chroma, Coefficients, ColorMatrix, PixelFormat};
use crate::frame::VideoFrame;
use crate::plane::Plane;

#[path = "convert_lanes.rs"]
mod lanes;
use lanes::rows_in_lanes;

/// One pixel; every pixel takes the chroma sample of the block it is in, as on the GPU.
pub fn yuv_pixel(c: &Coefficients, y: u8, u: u8, v: u8) -> [u8; 4] {
    pixel(luma(c, y), chroma_shift(c, u, v))
}

fn luma(c: &Coefficients, y: u8) -> f32 {
    c.y_scale * (f32::from(y) - c.y_offset)
}

/// What the chroma adds to red, takes from green and adds to blue.
fn chroma_shift(c: &Coefficients, u: u8, v: u8) -> [f32; 3] {
    let (u, v) = (f32::from(u) - 128.0, f32::from(v) - 128.0);
    [
        c.c_scale * c.rv * v,
        c.c_scale * (c.gu * u + c.gv * v),
        c.c_scale * c.bu * u,
    ]
}

fn pixel(luma: f32, [red, green, blue]: [f32; 3]) -> [u8; 4] {
    [channel(luma + red), channel(luma - green), channel(luma + blue), 255]
}

/// Rounds half away from zero without the libm call a baseline x86-64 build makes for `round`; same result for every
/// value once it is clamped to 0..=255 (a value below zero clamps to 0 whichever way it rounds).
fn channel(value: f32) -> u8 {
    let whole = value as i32;
    (whole + i32::from(value - whole as f32 >= 0.5)).clamp(0, 255) as u8
}

/// Red depends only on V and blue only on U, so both come out of a table by chroma and luma; green is computed.
struct Tables {
    lumas: [f32; 256],
    /// By chroma, then luma: indexed by bytes, so the optimizer drops every bounds check.
    red: Box<[[u8; 256]; 256]>,
    blue: Box<[[u8; 256]; 256]>,
}

impl Tables {
    /// Made once per matrix: building them costs about as much as converting a 480x270 frame.
    fn of(matrix: ColorMatrix) -> &'static Self {
        static BT601_FULL: OnceLock<Tables> = OnceLock::new();
        static BT601_LIMITED: OnceLock<Tables> = OnceLock::new();
        static BT709_FULL: OnceLock<Tables> = OnceLock::new();
        static BT709_LIMITED: OnceLock<Tables> = OnceLock::new();
        let tables = match matrix {
            ColorMatrix::Bt601Full => &BT601_FULL,
            ColorMatrix::Bt601Limited => &BT601_LIMITED,
            ColorMatrix::Bt709Full => &BT709_FULL,
            ColorMatrix::Bt709Limited => &BT709_LIMITED,
        };
        tables.get_or_init(|| Self::new(&matrix.coefficients()))
    }

    #[expect(clippy::large_stack_arrays, reason = "two 64 KB tables built once per matrix")]
    fn new(c: &Coefficients) -> Self {
        let lumas: [f32; 256] = std::array::from_fn(|y| luma(c, y as u8));
        let row = |shift: fn([f32; 3]) -> f32| -> Box<[[u8; 256]; 256]> {
            let mut table = Box::new([[0; 256]; 256]);
            for (chroma, row) in (0..=u8::MAX).zip(table.iter_mut()) {
                let add = shift(chroma_shift(c, chroma, chroma));
                *row = lumas.map(|luma| channel(luma + add));
            }
            table
        };
        Self {
            red: row(|[red, _, _]| red),
            blue: row(|[_, _, blue]| blue),
            lumas,
        }
    }

    fn pixel(&self, y: u8, shift: Shift) -> [u8; 4] {
        let at = |table: &[[u8; 256]; 256], chroma: u8| {
            table
                .get(usize::from(chroma))
                .and_then(|row| row.get(usize::from(y)))
                .copied()
                .unwrap_or_default()
        };
        let luma = self.lumas.get(usize::from(y)).copied().unwrap_or_default();
        [
            at(&self.red, shift.v),
            channel(luma - shift.green),
            at(&self.blue, shift.u),
            255,
        ]
    }
}

#[derive(Clone, Copy)]
struct Shift {
    u: u8,
    v: u8,
    green: f32,
}

/// The chroma planes of a YUV frame, read by chroma sample.
enum ChromaPlanes<'a> {
    Neutral,
    Interleaved(Plane<'a>),
    Planar(Plane<'a>, Plane<'a>),
}

impl ChromaPlanes<'_> {
    fn of(frame: &VideoFrame) -> ChromaPlanes<'_> {
        match (frame.format().chroma(), frame.plane(1), frame.plane(2)) {
            (Chroma::Interleaved, Some(uv), _) => ChromaPlanes::Interleaved(uv),
            (Chroma::Planar, Some(u), Some(v)) => ChromaPlanes::Planar(u, v),
            _ => ChromaPlanes::Neutral,
        }
    }

    /// The sums of U and of V over the chroma samples `columns` of `row`.
    fn sums(&self, columns: std::ops::Range<usize>, row: usize) -> (u32, u32) {
        let sum = |bytes: &[u8]| bytes.iter().map(|&byte| u32::from(byte)).sum::<u32>();
        let count = columns.len() as u32;
        match self {
            Self::Neutral => (128 * count, 128 * count),
            Self::Interleaved(uv) => {
                let pairs = uv.row(row).get(columns.start * 2..columns.end * 2).unwrap_or_default();
                pairs
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .fold((0, 0), |(u, v), [cu, cv]| (u + u32::from(*cu), v + u32::from(*cv)))
            }
            Self::Planar(u, v) => (
                sum(u.row(row).get(columns.clone()).unwrap_or_default()),
                sum(v.row(row).get(columns).unwrap_or_default()),
            ),
        }
    }

    fn at(&self, column: usize, row: usize) -> (u8, u8) {
        let byte = |plane: &Plane<'_>, at: usize| plane.row(row).get(at).copied().unwrap_or(128);
        match self {
            Self::Neutral => (128, 128),
            Self::Interleaved(uv) => (byte(uv, 2 * column), byte(uv, 2 * column + 1)),
            Self::Planar(u, v) => (byte(u, column), byte(v, column)),
        }
    }
}

/// What a YUV conversion reads: the luma plane, the chroma and how many pixels share a chroma sample.
struct Source<'a> {
    tables: &'static Tables,
    coefficients: Coefficients,
    luma: Option<Plane<'a>>,
    chroma: ChromaPlanes<'a>,
    subsampling: (usize, usize),
    chroma_width: usize,
}

impl<'a> Source<'a> {
    fn of(frame: &'a VideoFrame) -> Self {
        let coefficients = frame.matrix().coefficients();
        let (across, down) = frame.format().subsampling();
        Self {
            tables: Tables::of(frame.matrix()),
            coefficients,
            luma: frame.plane(0),
            chroma: ChromaPlanes::of(frame),
            subsampling: (across as usize, down as usize),
            chroma_width: frame.chroma_size().0 as usize,
        }
    }

    fn shift(&self, column: usize, row: usize) -> Shift {
        let (u, v) = self.chroma.at(column, row);
        let green = chroma_shift(&self.coefficients, u, v)[1];
        Shift { u, v, green }
    }

    /// The shifts of every chroma sample of chroma row `row`, each row of the planes looked up once.
    fn shifts(&self, row: usize, shifts: &mut [Shift]) {
        let shift = |u: u8, v: u8| Shift {
            u,
            v,
            green: chroma_shift(&self.coefficients, u, v)[1],
        };
        match &self.chroma {
            ChromaPlanes::Neutral => shifts.fill(self.neutral()),
            ChromaPlanes::Interleaved(uv) => {
                let pairs = uv.row(row).as_chunks::<2>().0;
                for (column, out) in shifts.iter_mut().enumerate() {
                    let [u, v] = pairs.get(column).copied().unwrap_or([128, 128]);
                    *out = shift(u, v);
                }
            }
            ChromaPlanes::Planar(u, v) => {
                let (us, vs) = (u.row(row), v.row(row));
                for (column, out) in shifts.iter_mut().enumerate() {
                    let at = |bytes: &[u8]| bytes.get(column).copied().unwrap_or(128);
                    *out = shift(at(us), at(vs));
                }
            }
        }
    }

    fn neutral(&self) -> Shift {
        let green = chroma_shift(&self.coefficients, 128, 128)[1];
        Shift { u: 128, v: 128, green }
    }

    fn luma_row(&self, row: usize) -> &'a [u8] {
        self.luma.map_or_default(|plane| plane.row(row))
    }
}

/// The rows of a packed RGBA frame whose plane has padding, without it.
pub(crate) fn pack_rows(frame: &VideoFrame) -> Vec<u8> {
    let Some(plane) = frame.plane(0) else {
        return vec![0; frame.width() as usize * frame.height() as usize * 4];
    };
    (0..plane.size().1 as usize)
        .flat_map(|row| plane.row(row))
        .copied()
        .collect()
}

pub(crate) fn yuv_to_rgba(frame: &VideoFrame) -> Vec<u8> {
    // Without vector floats (32-bit ARM builds have no NEON) the table lookups are cheaper than the lanes.
    if cfg!(target_arch = "arm") {
        convert(frame, rows_by_tables)
    } else {
        convert(frame, rows_in_lanes)
    }
}

type ConvertRows = fn(&Source<'_>, usize, usize, &mut [u8]);

fn convert(frame: &VideoFrame, convert_rows: ConvertRows) -> Vec<u8> {
    let source = Source::of(frame);
    let (width, height) = (frame.width() as usize, frame.height() as usize);
    let mut rgba = vec![0_u8; width * height * 4];
    let bands = (width * height / BAND_PIXELS).clamp(1, threads());
    let band_rows = height.div_ceil(bands).next_multiple_of(2);
    let mut bands = rgba.chunks_mut(band_rows * width * 4).enumerate();
    let first = bands.next();
    std::thread::scope(|scope| {
        for (index, out) in bands {
            let source = &source;
            scope.spawn(move || convert_rows(source, index * band_rows, width, out));
        }
        if let Some((_, out)) = first {
            convert_rows(&source, 0, width, out);
        }
    });
    rgba
}

/// `rows_in_lanes` pixel by pixel through the tables.
fn rows_by_tables(source: &Source<'_>, first_row: usize, width: usize, rgba: &mut [u8]) {
    let (across, down) = source.subsampling;
    let mut shifts = vec![source.neutral(); source.chroma_width];
    let mut chroma_row = None;
    for (index, out) in rgba.chunks_exact_mut(width * 4).enumerate() {
        let row = first_row + index;
        if chroma_row != Some(row / down) {
            chroma_row = Some(row / down);
            source.shifts(row / down, &mut shifts);
        }
        let line = source.luma_row(row);
        let out = out.as_chunks_mut::<4>().0;
        if across == 2 {
            let (pairs, last) = line.as_chunks::<2>();
            let (out_pairs, out_last) = out.as_chunks_mut::<2>();
            for ((&[left, right], out), &shift) in pairs.iter().zip(out_pairs.iter_mut()).zip(&shifts) {
                *out = [source.tables.pixel(left, shift), source.tables.pixel(right, shift)];
            }
            if let (Some(&y), Some(out), Some(&shift)) = (last.first(), out_last.first_mut(), shifts.get(pairs.len())) {
                *out = source.tables.pixel(y, shift);
            }
        } else {
            for ((&y, out), shift) in line.iter().zip(out).zip(&shifts) {
                *out = source.tables.pixel(y, *shift);
            }
        }
    }
}

/// The frame's pixels at `columns` of `rows` into `rgba`, row after row: each converted on its own, so a frame drawn
/// much smaller converts only the pixels it shows, exactly as `yuv_to_rgba` converts them.
pub(crate) fn sample(frame: &VideoFrame, (columns, rows): (&[usize], &[usize]), rgba: &mut [u8]) {
    if frame.format() == PixelFormat::Rgba8 {
        let Some(plane) = frame.plane(0) else {
            return;
        };
        let pixels = rows
            .iter()
            .flat_map(|&row| columns.iter().map(move |&column| (row, column)));
        for (out, (row, column)) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
            if let Some(pixel) = plane
                .row(row)
                .get(column * 4..column * 4 + 4)
                .and_then(|bytes| bytes.try_into().ok())
            {
                *out = pixel;
            }
        }
        return;
    }
    let source = Source::of(frame);
    let stride = columns.len() * 4;
    let bands = (columns.len() * rows.len() / BAND_PIXELS).clamp(1, threads());
    let band_rows = rows.len().div_ceil(bands).max(1);
    let mut bands = rows.chunks(band_rows).zip(rgba.chunks_mut(band_rows * stride));
    let first = bands.next();
    std::thread::scope(|scope| {
        for (rows, out) in bands {
            let source = &source;
            scope.spawn(move || sample_rows(source, columns, rows, out));
        }
        if let Some((rows, out)) = first {
            sample_rows(&source, columns, rows, out);
        }
    });
}

fn sample_rows(source: &Source<'_>, columns: &[usize], rows: &[usize], rgba: &mut [u8]) {
    let (across, down) = source.subsampling;
    let stride = columns.len() * 4;
    let mut previous: Option<(usize, usize)> = None;
    for (index, &row) in rows.iter().enumerate() {
        let start = index * stride;
        if let Some((_, last)) = previous.filter(|(from, _)| *from == row) {
            rgba.copy_within(last..last + stride, start);
            previous = Some((row, start));
            continue;
        }
        let Some(out) = rgba.get_mut(start..start + stride) else {
            return;
        };
        let line = source.luma_row(row);
        for (out, &column) in out.as_chunks_mut::<4>().0.iter_mut().zip(columns) {
            let shift = source.shift(column / across, row / down);
            let y = line.get(column).copied().unwrap_or_default();
            *out = source.tables.pixel(y, shift);
        }
        previous = Some((row, start));
    }
}

/// The stored picture of level `level` as RGBA: each pixel the block of `2^level` by `2^level` pixels under it (fewer
/// at the right and bottom edges), its Y, U and V each the rounded mean over the block's pixels (a pixel brings the
/// chroma sample it is shown with), converted once. Only the planes are read, in bands of rows on several threads.
pub(crate) fn yuv_level(frame: &VideoFrame, level: u32) -> Vec<u8> {
    let source = Source::of(frame);
    let size = (frame.width() as usize, frame.height() as usize);
    let block = 1_usize << level;
    let (level_width, level_height) = (size.0.div_ceil(block), size.1.div_ceil(block));
    let mut rgba = vec![0_u8; level_width * level_height * 4];
    let bands = (size.0 * size.1 / BAND_PIXELS).clamp(1, threads());
    let band_rows = level_height.div_ceil(bands).max(1);
    let mut bands = rgba.chunks_mut(band_rows * level_width * 4).enumerate();
    let first = bands.next();
    std::thread::scope(|scope| {
        for (index, out) in bands {
            let source = &source;
            scope.spawn(move || level_rows(source, size, (level, index * band_rows), out));
        }
        if let Some((_, out)) = first {
            level_rows(&source, size, (level, 0), out);
        }
    });
    rgba
}

/// Level rows from `first` into `rgba`, as many as it holds.
fn level_rows(source: &Source<'_>, (width, height): (usize, usize), (level, first): (u32, usize), rgba: &mut [u8]) {
    let block = 1_usize << level;
    let level_width = width.div_ceil(block);
    let mut sums = vec![[0_u32; 3]; level_width];
    for (index, out) in rgba.chunks_exact_mut(level_width * 4).enumerate() {
        let y = first + index;
        sums.fill([0; 3]);
        let rows = y * block..((y + 1) * block).min(height);
        let row_count = rows.len();
        for row in rows {
            add_row(source, (row, width), block, &mut sums);
        }
        for (x, (out, sum)) in out.as_chunks_mut::<4>().0.iter_mut().zip(&sums).enumerate() {
            let count = (row_count * (((x + 1) * block).min(width) - x * block)) as u32;
            let mean = |sum: u32| ((sum + count / 2) / count.max(1)) as u8;
            let (u, v) = (mean(sum[1]), mean(sum[2]));
            let green = chroma_shift(&source.coefficients, u, v)[1];
            *out = source.tables.pixel(mean(sum[0]), Shift { u, v, green });
        }
    }
}

/// Adds the Y, U and V of every pixel of `row` to the sum of the block its column is in.
fn add_row(source: &Source<'_>, (row, width): (usize, usize), block: usize, sums: &mut [[u32; 3]]) {
    let (across, down) = source.subsampling;
    let line = source.luma_row(row);
    let lumas = line.get(..width).unwrap_or(line).chunks(block);
    for (sum, lumas) in sums.iter_mut().zip(lumas) {
        sum[0] += lumas.iter().map(|&y| u32::from(y)).sum::<u32>();
    }
    let chroma_row = row / down;
    for (x, sum) in sums.iter_mut().enumerate() {
        let (start, end) = (x * block, ((x + 1) * block).min(width));
        // A block of whole chroma samples brings each of them `across` times; an odd edge goes pixel by pixel.
        let (u, v) = if start % across == 0 && (end - start) % across == 0 {
            let (u, v) = source.chroma.sums(start / across..end / across, chroma_row);
            (u * across as u32, v * across as u32)
        } else {
            (start..end).fold((0, 0), |(u, v), column| {
                let (cu, cv) = source.chroma.at(column / across, chroma_row);
                (u + u32::from(cu), v + u32::from(cv))
            })
        };
        sum[1] += u;
        sum[2] += v;
    }
}

/// Frames of at least this many pixels per band are converted in bands of rows on several threads.
const BAND_PIXELS: usize = 1 << 18;
const MAX_BANDS: usize = 8;

fn threads() -> usize {
    static THREADS: OnceLock<usize> = OnceLock::new();
    *THREADS.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get().min(MAX_BANDS)))
}

#[cfg(test)]
#[path = "convert_tests.rs"]
mod tests;
