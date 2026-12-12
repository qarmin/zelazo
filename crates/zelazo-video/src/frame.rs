use std::fmt;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::convert::{pack_rows, yuv_level, yuv_to_rgba};
use crate::format::{ColorMatrix, PixelFormat, byte_len};
use crate::orientation::Orientation;
use crate::plane::{FrameBuffer, Plane, PlaneLayout, packed_planes};
use crate::surface::GpuSurface;

/// Larger frames are refused: no texture or CPU frame of the toolkit can hold them.
pub const MAX_SIDE: u32 = 16_384;

/// The deepest level a frame drawn shrunk is sampled from: a block of 32 by 32 pixels, which a GPU pass still reads
/// in one go.
pub const MAX_VIDEO_LEVEL: u32 = 5;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VideoError {
    #[error("a {width}x{height} frame is empty or larger than {MAX_SIDE} on a side")]
    BadSize { width: u32, height: u32 },
    #[error("a {width}x{height} {format:?} frame needs {expected} bytes, got {actual}")]
    BadLength {
        format: PixelFormat,
        width: u32,
        height: u32,
        expected: usize,
        actual: usize,
    },
    #[error("a {format:?} frame has {expected} planes, got the layout of {actual}")]
    PlaneCount {
        format: PixelFormat,
        expected: usize,
        actual: usize,
    },
    #[error("plane {plane} has a stride of {stride} bytes, less than its row of {row} or not whole texels")]
    BadStride { plane: usize, stride: usize, row: usize },
    #[error("plane {plane} ends at byte {end} of a buffer of {len}")]
    PlaneOutside { plane: usize, end: usize, len: usize },
}

enum Storage {
    Memory {
        buffer: Arc<dyn FrameBuffer>,
        layout: [PlaneLayout; 3],
    },
    Surface {
        surface: Arc<dyn GpuSurface>,
        downloaded: OnceLock<Option<Box<VideoFrame>>>,
    },
}

impl Clone for Storage {
    fn clone(&self) -> Self {
        match self {
            Self::Memory { buffer, layout } => Self::Memory {
                buffer: Arc::clone(buffer),
                layout: *layout,
            },
            Self::Surface { surface, .. } => Self::Surface {
                surface: Arc::clone(surface),
                downloaded: OnceLock::new(),
            },
        }
    }
}

/// One frame of a video stream, its planes in RAM or in a GPU surface. Immutable once made; cloning shares the
/// pixels, and the RGBA a CPU renderer needs is converted once per frame.
pub struct VideoFrame {
    width: u32,
    height: u32,
    format: PixelFormat,
    matrix: ColorMatrix,
    orientation: Orientation,
    storage: Storage,
    /// Given by the stream when the frame is published; 0 for a frame that never was.
    pub(crate) sequence: u64,
    rgba: OnceLock<Vec<u8>>,
    /// Levels converted for a CPU renderer, by level.
    levels: Mutex<Vec<(u32, Arc<[u8]>)>>,
}

fn check_size(width: u32, height: u32) -> Result<(), VideoError> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(VideoError::BadSize { width, height });
    }
    Ok(())
}

impl VideoFrame {
    /// A frame whose planes follow each other in `data` without padding.
    pub fn new(format: PixelFormat, width: u32, height: u32, data: Vec<u8>) -> Result<Self, VideoError> {
        check_size(width, height)?;
        let expected = byte_len(format, width, height);
        if data.len() != expected {
            return Err(VideoError::BadLength {
                format,
                width,
                height,
                expected,
                actual: data.len(),
            });
        }
        let mut layout = [PlaneLayout::default(); 3];
        for (slot, plane) in layout.iter_mut().zip(packed_planes(format, width, height)) {
            *slot = plane;
        }
        let storage = Storage::Memory {
            buffer: Arc::new(data),
            layout,
        };
        Ok(Self::made(format, (width, height), storage))
    }

    /// A frame over planes at any offsets and strides of `buffer`, which it keeps without copying: a decoder's own
    /// output (padded rows, planes in separate allocations of one pool block) is shown as it is.
    pub fn from_planes(
        format: PixelFormat,
        (width, height): (u32, u32),
        buffer: Arc<dyn FrameBuffer>,
        planes: &[PlaneLayout],
    ) -> Result<Self, VideoError> {
        check_size(width, height)?;
        if planes.len() != format.plane_count() {
            return Err(VideoError::PlaneCount {
                format,
                expected: format.plane_count(),
                actual: planes.len(),
            });
        }
        let len = buffer.bytes().len();
        let mut layout = [PlaneLayout::default(); 3];
        for (index, (&plane, slot)) in planes.iter().zip(&mut layout).enumerate() {
            let row = format.row_bytes(index, width);
            if plane.stride < row || !plane.stride.is_multiple_of(format.texel_bytes(index)) {
                return Err(VideoError::BadStride {
                    plane: index,
                    stride: plane.stride,
                    row,
                });
            }
            let rows = format.plane_size(index, width, height).1 as usize;
            let end = (rows - 1)
                .checked_mul(plane.stride)
                .and_then(|end| end.checked_add(plane.offset)?.checked_add(row))
                .unwrap_or(usize::MAX);
            if end > len {
                return Err(VideoError::PlaneOutside { plane: index, end, len });
            }
            *slot = plane;
        }
        Ok(Self::made(format, (width, height), Storage::Memory { buffer, layout }))
    }

    /// A frame that stays in `surface`, a decoder's GPU memory: renderers that can import it draw it without a copy,
    /// the others draw what `GpuSurface::download` gives.
    pub fn from_surface(
        format: PixelFormat,
        (width, height): (u32, u32),
        surface: Arc<dyn GpuSurface>,
    ) -> Result<Self, VideoError> {
        check_size(width, height)?;
        if let Some(planes) = surface.dma_buf().map(|dma_buf| dma_buf.planes.len())
            && planes != format.plane_count()
        {
            return Err(VideoError::PlaneCount {
                format,
                expected: format.plane_count(),
                actual: planes,
            });
        }
        let storage = Storage::Surface {
            surface,
            downloaded: OnceLock::new(),
        };
        Ok(Self::made(format, (width, height), storage))
    }

    fn made(format: PixelFormat, (width, height): (u32, u32), storage: Storage) -> Self {
        Self {
            width,
            height,
            format,
            matrix: ColorMatrix::default(),
            orientation: Orientation::UPRIGHT,
            storage,
            sequence: 0,
            rgba: OnceLock::new(),
            levels: Mutex::default(),
        }
    }

    pub fn rgba(width: u32, height: u32, data: Vec<u8>) -> Result<Self, VideoError> {
        Self::new(PixelFormat::Rgba8, width, height, data)
    }

    pub fn nv12(width: u32, height: u32, data: Vec<u8>) -> Result<Self, VideoError> {
        Self::new(PixelFormat::Nv12, width, height, data)
    }

    pub fn i420(width: u32, height: u32, data: Vec<u8>) -> Result<Self, VideoError> {
        Self::new(PixelFormat::I420, width, height, data)
    }

    #[must_use]
    pub fn with_matrix(mut self, matrix: ColorMatrix) -> Self {
        self.matrix = matrix;
        self.rgba = OnceLock::new();
        self.levels = Mutex::default();
        self
    }

    /// The frame shown turned or mirrored: the renderers read every shown pixel from where it lies in the planes, so
    /// the decoder's output is not turned by a copy.
    #[must_use]
    pub fn with_orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self.rgba = OnceLock::new();
        self.levels = Mutex::default();
        self
    }

    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// Width and height of the picture as shown: the stored size, swapped by a quarter turn.
    pub fn displayed_size(&self) -> (u32, u32) {
        self.orientation.displayed((self.width, self.height))
    }

    /// Width of the stored planes; `displayed_size` is the shown one.
    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn format(&self) -> PixelFormat {
        self.format
    }

    pub fn matrix(&self) -> ColorMatrix {
        self.matrix
    }

    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    /// Width and height of the chroma planes; the frame's size for a format without chroma planes.
    pub fn chroma_size(&self) -> (u32, u32) {
        self.format.plane_size(1, self.width, self.height)
    }

    /// The buffer the planes live in, shared with whoever made the frame; `None` for a frame in a GPU surface.
    pub fn buffer(&self) -> Option<&Arc<dyn FrameBuffer>> {
        match &self.storage {
            Storage::Memory { buffer, .. } => Some(buffer),
            Storage::Surface { .. } => None,
        }
    }

    /// The GPU surface the frame stays in; `None` for a frame in RAM.
    pub fn surface(&self) -> Option<&Arc<dyn GpuSurface>> {
        match &self.storage {
            Storage::Memory { .. } => None,
            Storage::Surface { surface, .. } => Some(surface),
        }
    }

    /// The surface's picture in RAM, downloaded on first use; `None` when that failed or did not fit the frame.
    fn downloaded<'a>(
        &self,
        surface: &Arc<dyn GpuSurface>,
        downloaded: &'a OnceLock<Option<Box<Self>>>,
    ) -> Option<&'a Self> {
        let fits = |frame: &Self| {
            (frame.format, frame.width, frame.height) == (self.format, self.width, self.height)
                && frame.buffer().is_some()
        };
        downloaded
            .get_or_init(|| surface.download().filter(fits).map(Box::new))
            .as_deref()
    }

    /// Plane `index` in RAM: 0 is luma (or RGBA), then the chroma planes of the format. A frame in a GPU surface is
    /// downloaded for it once.
    pub fn plane(&self, index: usize) -> Option<Plane<'_>> {
        let layout = match &self.storage {
            Storage::Memory { layout, .. } => layout,
            Storage::Surface { surface, downloaded } => return self.downloaded(surface, downloaded)?.plane(index),
        };
        let layout = layout.get(index).filter(|_| index < self.format.plane_count())?;
        let (width, height) = self.format.plane_size(index, self.width, self.height);
        let texel_bytes = self.format.texel_bytes(index);
        let end = layout.offset + (height as usize - 1) * layout.stride + width as usize * texel_bytes;
        Some(Plane {
            data: self.buffer()?.bytes().get(layout.offset..end)?,
            stride: layout.stride,
            width,
            height,
            texel_bytes,
        })
    }

    /// Every plane of the format in order.
    pub fn planes(&self) -> Vec<Plane<'_>> {
        (0..self.format.plane_count())
            .filter_map(|index| self.plane(index))
            .collect()
    }

    /// The frame shrunk or grown to `width` by `height`, each pixel the frame's pixel under its centre, as straight-alpha
    /// RGBA into `rgba` (`width * height * 4` bytes). Only the pixels shown are converted from YUV, so a frame drawn
    /// much smaller costs what it shows; the pixels are the very ones of `rgba8`.
    pub fn nearest_into(&self, (width, height): (u32, u32), rgba: &mut [u8]) {
        if !self.orientation.is_upright() {
            self.nearest_shown_into((width, height), rgba);
            return;
        }
        let centres = |count: u32, side: u32| -> Vec<usize> {
            let (count, side) = (count as usize, side as usize);
            (0..count)
                .map(|at| ((2 * at + 1) * side / (2 * count)).min(side - 1))
                .collect()
        };
        let (columns, rows) = (centres(width, self.width), centres(height, self.height));
        crate::convert::sample(self, (&columns, &rows), rgba);
    }

    /// A turned or mirrored frame by nearest pixels of its shown picture.
    fn nearest_shown_into(&self, (width, height): (u32, u32), rgba: &mut [u8]) {
        let (shown, (shown_width, shown_height)) = (self.rgba8(), self.displayed_size());
        let centre = |at: u32, count: u32, side: u32| {
            ((2 * u64::from(at) + 1) * u64::from(side) / (2 * u64::from(count))).min(u64::from(side) - 1) as usize
        };
        let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        for (out, (x, y)) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
            let from = (centre(y, height, shown_height) * shown_width as usize + centre(x, width, shown_width)) * 4;
            if let Some(pixel) = shown.get(from..from + 4).and_then(|bytes| bytes.try_into().ok()) {
                *out = pixel;
            }
        }
    }

    /// Whether a frame drawn shrunk is sampled from a level (`level_rgba8`): YUV and grey frames are, RGBA frames are
    /// sampled from their own pixels.
    pub fn has_levels(&self) -> bool {
        self.format != PixelFormat::Rgba8
    }

    /// The stored size of level `level`: each level halves the one before, an odd side rounding up.
    pub fn level_size(&self, level: u32) -> (u32, u32) {
        let block = 1_u32 << level.min(MAX_VIDEO_LEVEL);
        (self.width.div_ceil(block), self.height.div_ceil(block))
    }

    /// Straight RGBA of level `level` (1 to `MAX_VIDEO_LEVEL`) as shown, converted once per frame and level: every
    /// pixel the mean Y, U and V of its block of the stored picture, converted, then turned as the frame is. `None`
    /// for level 0 (that is `rgba8`) and for frames without levels.
    pub fn level_rgba8(&self, level: u32) -> Option<Arc<[u8]>> {
        if level == 0 || level > MAX_VIDEO_LEVEL || !self.has_levels() {
            return None;
        }
        let mut levels = self.levels.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, pixels)) = levels.iter().find(|(at, _)| *at == level) {
            return Some(Arc::clone(pixels));
        }
        let stored = yuv_level(self, level);
        let pixels: Arc<[u8]> = if self.orientation.is_upright() {
            stored.into()
        } else {
            self.orientation.apply(&stored, self.level_size(level)).into()
        };
        levels.push((level, Arc::clone(&pixels)));
        Some(pixels)
    }

    /// Straight-alpha RGBA of the picture as shown (`displayed_size`), row by row: the plane itself for a packed
    /// upright RGBA frame, converted on first use otherwise.
    pub fn rgba8(&self) -> &[u8] {
        let upright = self.orientation.is_upright();
        match self.plane(0) {
            Some(plane) if self.format == PixelFormat::Rgba8 && plane.is_packed() && upright => plane.data(),
            _ => self.rgba.get_or_init(|| {
                let stored = match self.format {
                    PixelFormat::Rgba8 => pack_rows(self),
                    _ => yuv_to_rgba(self),
                };
                if upright {
                    stored
                } else {
                    self.orientation.apply(&stored, (self.width, self.height))
                }
            }),
        }
    }
}

impl Clone for VideoFrame {
    fn clone(&self) -> Self {
        Self {
            width: self.width,
            height: self.height,
            format: self.format,
            matrix: self.matrix,
            orientation: self.orientation,
            storage: self.storage.clone(),
            sequence: self.sequence,
            rgba: OnceLock::new(),
            levels: Mutex::default(),
        }
    }
}

impl PartialEq for VideoFrame {
    fn eq(&self, other: &Self) -> bool {
        (
            self.width,
            self.height,
            self.format,
            self.matrix,
            self.orientation,
            self.sequence,
        ) == (
            other.width,
            other.height,
            other.format,
            other.matrix,
            other.orientation,
            other.sequence,
        ) && match (self.surface(), other.surface()) {
            (Some(a), Some(b)) => std::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b)),
            (None, None) => self
                .planes()
                .iter()
                .zip(other.planes())
                .all(|(a, b)| (0..a.height as usize).all(|row| a.row(row) == b.row(row))),
            _ => false,
        }
    }
}

impl Eq for VideoFrame {}

impl fmt::Debug for VideoFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VideoFrame")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("format", &self.format)
            .field("matrix", &self.matrix)
            .field("orientation", &self.orientation)
            .field("sequence", &self.sequence)
            .field(
                "storage",
                &match &self.storage {
                    Storage::Memory { layout, .. } => format!("memory {:?}", layout.get(..self.format.plane_count())),
                    Storage::Surface { surface, .. } => format!("surface, DMA-BUF {:?}", surface.dma_buf()),
                },
            )
            .finish_non_exhaustive()
    }
}
