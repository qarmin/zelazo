//! Conversions between straight and premultiplied 8-bit colors with fixed integer or float steps, the same on every machine.

use vello_cpu::Pixmap;

pub(crate) fn premultiply_channel(channel: u8, alpha: u8) -> u8 {
    let product = u32::from(channel) * u32::from(alpha) + 128;
    ((product + (product >> 8)) >> 8) as u8
}

pub(crate) fn premultiply([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    [
        premultiply_channel(r, a),
        premultiply_channel(g, a),
        premultiply_channel(b, a),
        a,
    ]
}

pub(crate) fn demultiply([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    if a == u8::MAX {
        return [r, g, b, a];
    }
    if a == 0 {
        return [0; 4];
    }
    let scale = f64::from(a) / 255.0;
    let channel = |value: u8| (f64::from(value) / scale + 0.5).min(255.0) as u8;
    [channel(r), channel(g), channel(b), a]
}

/// A pixmap of tightly packed premultiplied RGBA bytes; `None` when the sides do not fit its 16-bit sizes or the data its size.
pub(crate) fn pixmap_from_bytes(width: u32, height: u32, data: &[u8]) -> Option<Pixmap> {
    let mut pixmap = new_pixmap(width, height)?;
    let target = pixmap.data_as_u8_slice_mut();
    if target.len() != data.len() {
        return None;
    }
    target.copy_from_slice(data);
    pixmap.recompute_may_have_transparency();
    Some(pixmap)
}

pub(crate) fn new_pixmap(width: u32, height: u32) -> Option<Pixmap> {
    let (width, height) = (u16::try_from(width).ok()?, u16::try_from(height).ok()?);
    (width > 0 && height > 0).then(|| Pixmap::new(width, height))
}

/// Fills a pixmap with one premultiplied color.
pub(crate) fn fill_pixmap(pixmap: &mut Pixmap, color: [u8; 4]) {
    for pixel in pixmap.data_as_u8_slice_mut().as_chunks_mut::<4>().0 {
        *pixel = color;
    }
    pixmap.set_may_have_transparency(true);
}
