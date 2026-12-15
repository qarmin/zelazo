//! Image files: PNG, JPEG and TIFF through imagia (JPEG and TIFF behind a cargo feature of the same name), told apart
//! by their first bytes.

use std::fmt;

use zelazo_scene::Rgba8Image;

use crate::RenderError;

/// An image format the application decodes itself (WebP, AVIF, a faster or hardware JPEG): `SharedAssets::add_decoder`
/// tries it before the built-in ones, and a file it takes is decoded the first time it is drawn, as theirs are.
pub trait ImageDecoder: fmt::Debug + Send + Sync + 'static {
    /// Width and height from the header, without decoding the pixels; `None` when the bytes are not this decoder's.
    fn size(&self, bytes: &[u8]) -> Option<(u32, u32)>;

    /// Straight-alpha RGBA of the size `size` gave; anything else is a missing asset.
    fn decode(&self, bytes: &[u8]) -> Result<Rgba8Image, String>;
}

/// The kinds of image file `SharedAssets::replace_file` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Png,
    Jpeg,
    Tiff,
}

impl Encoding {
    /// What the first bytes of a file say it is.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [137, 80, 78, 71, 13, 10, 26, 10, ..] => Some(Self::Png),
            [0xFF, 0xD8, 0xFF, ..] => Some(Self::Jpeg),
            [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => Some(Self::Tiff),
            _ => None,
        }
    }

    /// Width and height from the file's header, without decoding its pixels.
    pub fn size(self, bytes: &[u8]) -> Option<(u32, u32)> {
        let size = match self {
            Self::Png => png_size(bytes),
            Self::Jpeg | Self::Tiff => imagia_size(bytes),
        }?;
        (size.0 > 0 && size.1 > 0).then_some(size)
    }

    pub fn decode(self, bytes: &[u8]) -> Result<Rgba8Image, RenderError> {
        match self {
            Self::Png => pixels(bytes, imagia::Format::Png, "PNG"),
            Self::Jpeg => pixels(bytes, imagia::Format::Jpeg, "JPEG"),
            Self::Tiff => pixels(bytes, imagia::Format::Tiff, "TIFF"),
        }
    }
}

fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let word = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    Some((word(16)?, word(20)?))
}

fn imagia_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let info = imagia::info(bytes).ok()?;
    Some((info.width, info.height))
}

/// The pixels of a file of the given format, straight alpha; a JPEG is opaque, 16 bits a sample are scaled to 8.
fn pixels(bytes: &[u8], format: imagia::Format, what: &str) -> Result<Rgba8Image, RenderError> {
    let decoded = imagia::Decode::new(bytes)
        .format(format)
        .run()
        .map_err(|error| RenderError::Decode(format!("{what}: {error}")))?;
    let (width, height) = (decoded.width(), decoded.height());
    let image = Rgba8Image {
        width,
        height,
        data: decoded.into_rgba8(),
    };
    if image.is_consistent() {
        Ok(image)
    } else {
        Err(RenderError::Decode(format!(
            "{what}: {} bytes for {}x{}",
            image.data.len(),
            image.width,
            image.height
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_told_apart_by_their_first_bytes() {
        assert_eq!(
            Encoding::sniff(&[137, 80, 78, 71, 13, 10, 26, 10, 0]),
            Some(Encoding::Png)
        );
        assert_eq!(Encoding::sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(Encoding::Jpeg));
        assert_eq!(Encoding::sniff(b"II*\0rest"), Some(Encoding::Tiff));
        assert_eq!(Encoding::sniff(b"MM\0*rest"), Some(Encoding::Tiff));
        assert_eq!(Encoding::sniff(b"GIF89a"), None);
    }

    #[cfg(any(feature = "jpeg", feature = "tiff"))]
    fn gradient(width: u32, height: u32) -> Vec<u8> {
        (0..height)
            .flat_map(|y| (0..width).flat_map(move |x| [(x * 30) as u8, (y * 40) as u8, 128]))
            .collect()
    }

    #[cfg(feature = "jpeg")]
    #[test]
    fn a_jpeg_tells_its_size_from_its_header_and_decodes_close_to_what_was_encoded() {
        let bytes = imagia::Image::from_u8(8, 6, imagia::ColorType::Rgb, gradient(8, 6))
            .unwrap()
            .encode(imagia::Encode::Jpeg {
                quality: 100,
                subsampling: imagia::Subsampling::S444,
            })
            .unwrap();
        assert_eq!(Encoding::sniff(&bytes), Some(Encoding::Jpeg));
        assert_eq!(Encoding::Jpeg.size(&bytes), Some((8, 6)));
        let image = Encoding::Jpeg.decode(&bytes).unwrap();
        assert_eq!((image.width, image.height), (8, 6));
        let pixel = |x: usize, y: usize| image.data[(y * 8 + x) * 4..(y * 8 + x) * 4 + 4].to_vec();
        for (x, y) in [(0, 0), (7, 5), (3, 2)] {
            let expected = [(x * 30) as u8, (y * 40) as u8, 128, 255];
            let got = pixel(x, y);
            assert!(
                got.iter().zip(expected).all(|(g, e)| g.abs_diff(e) <= 6),
                "{x},{y}: {got:?} against {expected:?}"
            );
        }
        Encoding::Jpeg.decode(&bytes[..bytes.len() / 2]).unwrap_err();

        use zelazo_scene::Assets as _;
        let store = crate::SharedAssets::new();
        assert_eq!(store.replace_file("photo", bytes).unwrap(), "photo");
        assert_eq!(
            store.size("photo"),
            Some((8, 6)),
            "from the header, before it is decoded"
        );
        assert_eq!(store.image("photo").map(|image| image.data.len()), Some(8 * 6 * 4));
        store.replace_file("text", b"not a picture".to_vec()).unwrap_err();
    }

    #[cfg(feature = "tiff")]
    #[test]
    fn a_tiff_of_rgb_or_16_bit_gray_decodes_to_its_pixels() {
        let rgb = imagia::Image::from_u8(8, 6, imagia::ColorType::Rgb, gradient(8, 6)).unwrap();
        let bytes = rgb.encode(imagia::Encode::Tiff).unwrap();
        assert_eq!(Encoding::sniff(&bytes), Some(Encoding::Tiff));
        assert_eq!(Encoding::Tiff.size(&bytes), Some((8, 6)));
        let image = Encoding::Tiff.decode(&bytes).unwrap();
        assert_eq!(image.data[(2 * 8 + 3) * 4..(2 * 8 + 3) * 4 + 4], [90, 80, 128, 255]);

        let samples: Vec<u16> = (0..4).map(|index| index * 0x4000 + 0xFF).collect();
        let gray = imagia::Image::from_u16(2, 2, 16, imagia::ColorType::Gray, samples).unwrap();
        let image = Encoding::Tiff
            .decode(&gray.encode(imagia::Encode::Tiff).unwrap())
            .unwrap();
        assert_eq!(
            image.data[4..8],
            [0x41, 0x41, 0x41, 255],
            "16 bits scaled to 8, rounded"
        );
    }
}
