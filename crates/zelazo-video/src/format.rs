/// How the pixels of a frame are laid out in planes. Chroma planes of a subsampled format have half the width (and
/// for 4:2:0 half the height) rounded up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PixelFormat {
    /// 8-bit RGBA with straight alpha.
    Rgba8,
    /// Luma only; shown grey.
    Gray8,
    /// A plane of Y, then one plane of interleaved U and V at half width and half height.
    Nv12,
    /// A plane of Y, then one plane of interleaved U and V at half width and full height.
    Nv16,
    /// Planes of Y, U and V; chroma at half width and half height.
    I420,
    /// Planes of Y, U and V; chroma at half width and full height (most MJPEG cameras).
    I422,
    /// Planes of Y, U and V, all full size.
    I444,
}

/// Where the chroma of a format is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chroma {
    /// No chroma: RGBA, or grey where every pixel has neutral chroma.
    None,
    /// U and V interleaved in the second plane.
    Interleaved,
    /// U in the second plane, V in the third.
    Planar,
}

impl PixelFormat {
    pub const fn plane_count(self) -> usize {
        match self.chroma() {
            Chroma::None => 1,
            Chroma::Interleaved => 2,
            Chroma::Planar => 3,
        }
    }

    pub const fn chroma(self) -> Chroma {
        match self {
            Self::Rgba8 | Self::Gray8 => Chroma::None,
            Self::Nv12 | Self::Nv16 => Chroma::Interleaved,
            Self::I420 | Self::I422 | Self::I444 => Chroma::Planar,
        }
    }

    /// How many pixels across and down share one chroma sample (1 or 2 each).
    pub const fn subsampling(self) -> (u32, u32) {
        match self {
            Self::Rgba8 | Self::Gray8 | Self::I444 => (1, 1),
            Self::Nv16 | Self::I422 => (2, 1),
            Self::Nv12 | Self::I420 => (2, 2),
        }
    }

    /// Bytes of one texel of plane `index`: 4 for RGBA, 2 for interleaved chroma, else 1.
    pub const fn texel_bytes(self, index: usize) -> usize {
        match (self, index) {
            (Self::Rgba8, _) => 4,
            (Self::Nv12 | Self::Nv16, 1) => 2,
            _ => 1,
        }
    }

    /// Width and height in texels of plane `index` of a `width` by `height` frame.
    pub const fn plane_size(self, index: usize, width: u32, height: u32) -> (u32, u32) {
        if index == 0 {
            return (width, height);
        }
        let (across, down) = self.subsampling();
        (width.div_ceil(across), height.div_ceil(down))
    }

    /// Bytes of one row of plane `index` without padding.
    pub const fn row_bytes(self, index: usize, width: u32) -> usize {
        self.plane_size(index, width, 1).0 as usize * self.texel_bytes(index)
    }
}

/// Which YUV to RGB conversion a frame needs; RGBA frames ignore it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorMatrix {
    /// JPEG and so MJPEG cameras: BT.601 over the full 0-255 range.
    #[default]
    Bt601Full,
    /// Standard definition video: BT.601, Y in 16-235 and chroma in 16-240.
    Bt601Limited,
    /// BT.709 over the full 0-255 range.
    Bt709Full,
    /// High definition video: BT.709, Y in 16-235 and chroma in 16-240.
    Bt709Limited,
}

/// The numbers of a conversion, shared by the CPU and the GPU so both give the same pixels:
/// `r = y_scale * (y - y_offset) + c_scale * rv * (v - 128)`, `g = ... - c_scale * (gu * (u - 128) + gv * (v - 128))`,
/// `b = ... + c_scale * bu * (u - 128)`, everything in 0-255.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefficients {
    pub y_offset: f32,
    pub y_scale: f32,
    pub c_scale: f32,
    pub rv: f32,
    pub gu: f32,
    pub gv: f32,
    pub bu: f32,
}

impl ColorMatrix {
    pub fn coefficients(self) -> Coefficients {
        let (kr, kb) = match self {
            Self::Bt601Full | Self::Bt601Limited => (0.299_f32, 0.114_f32),
            Self::Bt709Full | Self::Bt709Limited => (0.2126, 0.0722),
        };
        let kg = 1.0 - kr - kb;
        let (y_offset, y_scale, c_scale) = match self {
            Self::Bt601Full | Self::Bt709Full => (0.0, 1.0, 1.0),
            Self::Bt601Limited | Self::Bt709Limited => (16.0, 255.0 / 219.0, 255.0 / 224.0),
        };
        Coefficients {
            y_offset,
            y_scale,
            c_scale,
            rv: 2.0 * (1.0 - kr),
            gu: 2.0 * (1.0 - kb) * kb / kg,
            gv: 2.0 * (1.0 - kr) * kr / kg,
            bu: 2.0 * (1.0 - kb),
        }
    }
}

/// Width and height of the chroma planes of a 4:2:0 frame.
pub fn chroma_size(width: u32, height: u32) -> (u32, u32) {
    (width.div_ceil(2), height.div_ceil(2))
}

/// Bytes a tightly packed frame of this format and size has.
pub fn byte_len(format: PixelFormat, width: u32, height: u32) -> usize {
    (0..format.plane_count())
        .map(|index| format.row_bytes(index, width) * format.plane_size(index, width, height).1 as usize)
        .sum()
}
