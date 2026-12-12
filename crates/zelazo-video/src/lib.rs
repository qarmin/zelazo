//! Video frames (RGBA, grey and YUV in planes at any strides, in a buffer shared with whoever decoded them or in a
//! decoder's GPU surface) and the hub through which the threads that produce them hand them to a window.

mod convert;
mod format;
mod frame;
mod hub;
mod orientation;
mod plane;
mod pool;
mod producer;
mod showing;
mod surface;
mod viewer;

pub use convert::yuv_pixel;
pub use format::{Chroma, Coefficients, ColorMatrix, PixelFormat, byte_len, chroma_size};
pub use frame::{MAX_SIDE, MAX_VIDEO_LEVEL, VideoError, VideoFrame};
pub use hub::{FrameSource, Presented, StreamStats, Videos};
pub use orientation::{Orientation, Rotation, SourceMap};
pub use plane::{FrameBuffer, Plane, PlaneLayout, packed_planes};
pub use pool::{Pool, Pooled};
pub use producer::ProducerReport;
pub use showing::Showing;
pub use surface::{DRM_FORMAT_MOD_LINEAR, DmaBuf, DmaBufPlane, GpuSurface, RenderDevice};
pub use viewer::Viewer;
