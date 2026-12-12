use crate::format::PixelFormat;

/// The bytes a frame's planes live in, shared and never copied by the toolkit: a `Vec<u8>`, a decoder's buffer that
/// goes back to its pool when the last frame holding it is dropped, a mapped surface.
pub trait FrameBuffer: Send + Sync + 'static {
    fn bytes(&self) -> &[u8];
}

impl<T: AsRef<[u8]> + Send + Sync + 'static> FrameBuffer for T {
    fn bytes(&self) -> &[u8] {
        self.as_ref()
    }
}

/// Where one plane starts in a frame's buffer and how many bytes apart its rows are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PlaneLayout {
    pub offset: usize,
    pub stride: usize,
}

/// Where the planes of a `format` frame lie when they follow each other without padding, as `VideoFrame::new` takes
/// them: for `VideoFrame::from_planes` over a decoder's tightly packed buffer.
pub fn packed_planes(format: PixelFormat, width: u32, height: u32) -> Vec<PlaneLayout> {
    let mut offset = 0;
    (0..format.plane_count())
        .map(|index| {
            let stride = format.row_bytes(index, width);
            let plane = PlaneLayout { offset, stride };
            offset += stride * format.plane_size(index, width, height).1 as usize;
            plane
        })
        .collect()
}

/// One plane of a frame: rows of `width` texels of `texel_bytes` bytes, `stride` bytes apart.
#[derive(Clone, Copy, Debug)]
pub struct Plane<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) stride: usize,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) texel_bytes: usize,
}

impl<'a> Plane<'a> {
    /// From the first texel to the last texel of the last row, padding between rows included.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn stride(&self) -> usize {
        self.stride
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn texel_bytes(&self) -> usize {
        self.texel_bytes
    }

    pub fn row_bytes(&self) -> usize {
        self.width as usize * self.texel_bytes
    }

    /// Rows follow each other with no padding.
    pub fn is_packed(&self) -> bool {
        self.stride == self.row_bytes()
    }

    /// Row `index` without its padding; empty past the last row.
    pub fn row(&self, index: usize) -> &'a [u8] {
        let start = index.saturating_mul(self.stride);
        self.data
            .get(start..start.saturating_add(self.row_bytes()))
            .unwrap_or_default()
    }
}
