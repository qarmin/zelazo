use std::path::Path;

use imagia::{Decode, Encode, Limits};

pub const PREVIEW_FILE: &str = "thumbnail.webp";
const PREVIEW_MAX_SIDE: u32 = 800;
pub const MAX_DECODE_BYTES: u64 = 256 * 1024 * 1024;
pub const RASTER_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

#[derive(Debug, PartialEq, Eq)]
pub enum Preview {
    Created,
    SourceIsSmallEnough,
}

#[derive(Debug, thiserror::Error)]
pub enum PreviewError {
    #[error(transparent)]
    Image(#[from] imagia::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub fn create_preview(source: &Path, destination: &Path) -> Result<Preview, PreviewError> {
    let bytes = imagia::read_file(source, MAX_DECODE_BYTES)?;
    let header = imagia::info(&bytes)?;
    if header.width <= PREVIEW_MAX_SIDE && header.height <= PREVIEW_MAX_SIDE {
        return Ok(Preview::SourceIsSmallEnough);
    }
    let preview = imagia::thumbnail_image(&bytes, PREVIEW_MAX_SIDE, PREVIEW_MAX_SIDE)?;
    let webp = imagia::Image::from_u8(
        preview.image.width(),
        preview.image.height(),
        imagia::ColorType::Rgba,
        preview.image.into_rgba8(),
    )?
    .encode(Encode::Webp)?;
    std::fs::write(destination, webp)?;
    Ok(Preview::Created)
}

pub fn is_raster(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| RASTER_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()))
}

pub fn decode_limits() -> Limits {
    Limits {
        max_bytes: MAX_DECODE_BYTES,
        ..Limits::default()
    }
}

pub fn decode_image(path: &Path) -> Result<imagia::Image, imagia::Error> {
    let bytes = imagia::read_file(path, MAX_DECODE_BYTES)?;
    Decode::new(&bytes).limits(decode_limits()).run()
}
