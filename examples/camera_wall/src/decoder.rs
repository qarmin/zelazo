//! This application's own decoder, plugged into zelazo through `VideoFrame`: MJPEG frames (one JPEG each, as USB and
//! IP cameras send them) decoded with imagia, pure Rust. Colour JPEGs come out as I420 in full-range BT.601, so a
//! window uploads 1.5 bytes per pixel and converts on the GPU; frames without the default Huffman tables (MJPEG often
//! omits them) decode as well.

use std::sync::Arc;

use imagia::{ColorType, Decode, Format, Pixels, Scale};
use zelazo_video::{ColorMatrix, PixelFormat, Pool, Pooled, VideoError, VideoFrame, chroma_size, packed_planes};

#[derive(Debug, thiserror::Error)]
pub enum MjpegError {
    #[error("the frame is not a JPEG this decoder can read: {0}")]
    Decode(String),
    #[error(transparent)]
    Frame(#[from] VideoError),
}

/// What colour frames become. I420 sends 1.5 bytes per pixel to the GPU and converts there; RGBA skips the repacking
/// on the CPU (about 4 ms of 15 for a 4K frame) but uploads 4 bytes per pixel. Grey JPEGs come as grey planes but
/// for RGBA.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MjpegOutput {
    #[default]
    I420,
    Rgba,
}

/// Decodes one frame after another into buffers of its pool, which come back once the window has shown a newer
/// frame, so a stream allocates nothing per frame.
#[derive(Default)]
pub struct MjpegDecoder {
    interleaved: Vec<u8>,
    buffers: Pool<Vec<u8>>,
    output: MjpegOutput,
    at_least: Option<(u32, u32)>,
}

impl MjpegDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_output(output: MjpegOutput) -> Self {
        Self {
            output,
            ..Self::default()
        }
    }

    /// Frames are wanted at least this large (the box the window shows them in, `Showing::Visible`): the JPEG is
    /// then decoded at 1/2, 1/4 or 1/8 of its size inside the DCT where that still covers it, far cheaper than a full
    /// frame the GPU would shrink anyway.
    pub fn set_at_least(&mut self, size: Option<(u32, u32)>) {
        self.at_least = size;
    }

    /// The buffers the frames are decoded into.
    pub fn buffers(&self) -> &Pool<Vec<u8>> {
        &self.buffers
    }

    pub fn decode(&mut self, jpeg: &[u8]) -> Result<VideoFrame, MjpegError> {
        let decode_error = |error: imagia::Error| MjpegError::Decode(error.to_string());
        let mut decode = Decode::new(jpeg).format(Format::Jpeg);
        if let Some((wanted_width, wanted_height)) = self.at_least {
            let header = imagia::info(jpeg).map_err(decode_error)?;
            decode = decode.scale(Scale::fitting_integer(
                header.width,
                header.height,
                wanted_width,
                wanted_height,
            ));
        }
        let image = decode.run().map_err(decode_error)?;
        let size = (image.width(), image.height());
        let frame = match (image.color(), image.pixels(), self.output) {
            (ColorType::Gray, Pixels::U8(luma), MjpegOutput::I420) => {
                let mut buffer = self
                    .buffers
                    .take(|buffer| buffer.len() == luma.len(), || vec![0; luma.len()]);
                if let Some(bytes) = buffer.get_mut() {
                    bytes.copy_from_slice(luma);
                }
                packed(PixelFormat::Gray8, size, buffer)?
            }
            (ColorType::Rgb, Pixels::U8(rgb), MjpegOutput::I420) => {
                ycbcr_from_rgb_into(rgb, &mut self.interleaved);
                let mut buffer = self.buffers.take(|_| true, Vec::new);
                if let Some(planes) = buffer.get_mut() {
                    i420_from_ycbcr_into(&self.interleaved, size.0, size.1, planes);
                }
                packed(PixelFormat::I420, size, buffer)?
            }
            _ => {
                let rgba = image.into_rgba8();
                let buffer = exact(&self.buffers, rgba.len(), |into| {
                    into.copy_from_slice(&rgba);
                    Ok::<(), MjpegError>(())
                })?;
                packed(PixelFormat::Rgba8, size, buffer)?
            }
        };
        Ok(frame.with_matrix(ColorMatrix::Bt601Full))
    }
}

/// Full-range BT.601 YCbCr of interleaved RGB, in integer arithmetic.
fn ycbcr_from_rgb_into(rgb: &[u8], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(rgb.len());
    for &[r, g, b] in rgb.as_chunks::<3>().0 {
        let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
        let y = (77 * r + 150 * g + 29 * b + 128) >> 8;
        let cb = ((-43 * r - 85 * g + 128 * b + 128) >> 8) + 128;
        let cr = ((128 * r - 107 * g - 21 * b + 128) >> 8) + 128;
        out.extend([y, cb, cr].map(|channel| channel.clamp(0, 255) as u8));
    }
}

/// A buffer of the pool of exactly `len` bytes, filled by `fill`.
pub(crate) fn exact<E>(
    pool: &Pool<Vec<u8>>,
    len: usize,
    fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
) -> Result<Pooled<Vec<u8>>, E> {
    let mut buffer = pool.take(|buffer| buffer.len() == len, || vec![0; len]);
    if let Some(bytes) = buffer.get_mut() {
        fill(bytes)?;
    }
    Ok(buffer)
}

/// A frame over `buffer`, its planes following each other without padding.
pub(crate) fn packed(format: PixelFormat, size: (u32, u32), buffer: Pooled<Vec<u8>>) -> Result<VideoFrame, VideoError> {
    VideoFrame::from_planes(format, size, Arc::new(buffer), &packed_planes(format, size.0, size.1))
}

/// Planar Y, then U and V averaged over each 2x2 block (a lone last row or column averages what it has). One pass
/// over two rows at a time, so every byte of the interleaved frame is read once.
pub fn i420_from_ycbcr(interleaved: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    i420_from_ycbcr_into(interleaved, width, height, &mut out);
    out
}

/// As [`i420_from_ycbcr`] into `out`, whose allocation is kept.
pub fn i420_from_ycbcr_into(interleaved: &[u8], width: u32, height: u32, out: &mut Vec<u8>) {
    let (w, h) = (width as usize, height as usize);
    let (cw, ch) = chroma_size(width, height);
    let (cw, ch) = (cw as usize, ch as usize);
    out.resize(w * h + 2 * cw * ch, 0);
    if w == 0 {
        return;
    }
    let (luma, chroma) = out.split_at_mut(w * h);
    let (u_plane, v_plane) = chroma.split_at_mut(cw * ch);
    let stride = w * 3;
    let average =
        |a: u8, b: u8, c: u8, d: u8| ((u16::from(a) + u16::from(b) + u16::from(c) + u16::from(d) + 2) / 4) as u8;
    let rows = interleaved.chunks(2 * stride).zip(luma.chunks_mut(2 * w));
    for ((u_row, v_row), (source, luma_rows)) in u_plane.chunks_mut(cw).zip(v_plane.chunks_mut(cw)).zip(rows) {
        let (top, bottom) = source.split_at(stride.min(source.len()));
        let (top_luma, bottom_luma) = luma_rows.split_at_mut(w.min(luma_rows.len()));
        let single_row = bottom.is_empty();
        let bottom = if single_row { top } else { bottom };
        let (top_pairs, top_last) = top.as_chunks::<6>();
        let (bottom_pairs, bottom_last) = bottom.as_chunks::<6>();
        let (top_luma_pairs, top_luma_last) = top_luma.as_chunks_mut::<2>();
        let (bottom_luma_pairs, _) = bottom_luma.as_chunks_mut::<2>();
        // The pixel pairs go first: zip asks its first iterator first, and a target taken then lost would be wrong.
        let mut chroma_out = u_row.iter_mut().zip(v_row.iter_mut());
        if single_row {
            for ((&[y0, u0, v0, y1, u1, v1], luma_pair), (u, v)) in
                top_pairs.iter().zip(top_luma_pairs.iter_mut()).zip(chroma_out.by_ref())
            {
                *luma_pair = [y0, y1];
                *u = average(u0, u1, u0, u1);
                *v = average(v0, v1, v0, v1);
            }
        } else {
            let pixels = top_pairs.iter().zip(bottom_pairs);
            let lumas = top_luma_pairs.iter_mut().zip(bottom_luma_pairs.iter_mut());
            for (((&[y0, u0, v0, y1, u1, v1], &[y2, u2, v2, y3, u3, v3]), (top_pair, bottom_pair)), (u, v)) in
                pixels.zip(lumas).zip(chroma_out.by_ref())
            {
                *top_pair = [y0, y1];
                *bottom_pair = [y2, y3];
                *u = average(u0, u1, u2, u3);
                *v = average(v0, v1, v2, v3);
            }
        }
        if let (Some((u, v)), &[y0, u0, v0], &[y2, u2, v2]) = (chroma_out.next(), top_last, bottom_last) {
            *u = average(u0, u0, u2, u2);
            *v = average(v0, v0, v2, v2);
            if let Some(last) = top_luma_last.first_mut() {
                *last = y0;
            }
            if let (false, Some(last)) = (single_row, bottom_luma.last_mut()) {
                *last = y2;
            }
        }
    }
}
