//! Icon files: taken apart into the resources of an executable, and made from pictures of several sizes.

#[cfg(any(feature = "svg", test))]
use crate::coff::put32;
use crate::coff::{Resource, ResourceType, put16};

const HEADER: usize = 6;
const FILE_ENTRY: usize = 16;
/// The part of an entry that a file and a resource share; then comes the offset (a file) or the id (a resource).
const SHARED_ENTRY: usize = 12;
#[cfg(any(feature = "svg", test))]
const TYPE_ICON: u16 = 1;
#[cfg(any(feature = "svg", test))]
const BITS: u16 = 32;
#[cfg(any(feature = "svg", test))]
const MAX_SIDE: u32 = 256;
#[cfg(any(feature = "svg", test))]
const BITMAP_HEADER: u32 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum IcoError {
    #[error("not an icon file (.ico)")]
    NotAnIcon,
    #[error("the icon file is cut off")]
    CutOff,
    #[error("an icon is square and 1 to 256 pixels wide, with 4 bytes a pixel")]
    Picture,
}

/// One size of an icon.
#[cfg(any(feature = "svg", test))]
#[derive(Clone, Debug)]
pub(crate) struct IconPicture {
    /// Both sides, in pixels.
    pub side: u32,
    /// RGBA, 8 bits each, row after row.
    pub rgba: Vec<u8>,
    /// The same picture as a PNG file, which is stored instead of the pixels: usual for 256, where it saves 200 KB.
    pub png: Option<Vec<u8>>,
}

pub(crate) fn is_ico(file: &[u8]) -> bool {
    file.starts_with(&[0, 0, 1, 0])
}

pub(crate) fn resources(file: &[u8], group: u16) -> Result<Vec<Resource>, IcoError> {
    let header = file.get(..HEADER).ok_or(IcoError::NotAnIcon)?;
    let [0, 0, 1, 0, low, high] = *header else {
        return Err(IcoError::NotAnIcon);
    };
    let count = u16::from_le_bytes([low, high]);
    if count == 0 {
        return Err(IcoError::NotAnIcon);
    }
    let mut directory = header.to_vec();
    let mut resources = Vec::new();
    let entries = file
        .get(HEADER..HEADER + usize::from(count) * FILE_ENTRY)
        .ok_or(IcoError::CutOff)?;
    for (id, entry) in (1..).zip(entries.as_chunks::<FILE_ENTRY>().0) {
        let [.., s0, s1, s2, s3, o0, o1, o2, o3] = *entry;
        let size = u32::from_le_bytes([s0, s1, s2, s3]) as usize;
        let offset = u32::from_le_bytes([o0, o1, o2, o3]) as usize;
        let end = offset.checked_add(size).ok_or(IcoError::CutOff)?;
        let data = file.get(offset..end).ok_or(IcoError::CutOff)?.to_vec();
        directory.extend(entry.iter().take(SHARED_ENTRY));
        put16(&mut directory, id);
        resources.push(Resource {
            kind: ResourceType::Icon,
            id,
            data,
        });
    }
    resources.push(Resource {
        kind: ResourceType::IconGroup,
        id: group,
        data: directory,
    });
    Ok(resources)
}

/// An `.ico` file with all the pictures.
#[cfg(any(feature = "svg", test))]
pub(crate) fn write(pictures: &[IconPicture]) -> Result<Vec<u8>, IcoError> {
    let mut out = Vec::new();
    put16(&mut out, 0);
    put16(&mut out, TYPE_ICON);
    put16(&mut out, pictures.len() as u16);
    let mut offset = HEADER + pictures.len() * FILE_ENTRY;
    let mut images = Vec::new();
    for picture in pictures {
        let pixels = u64::from(picture.side).pow(2) * 4;
        if !(1..=MAX_SIDE).contains(&picture.side) || picture.rgba.len() as u64 != pixels {
            return Err(IcoError::Picture);
        }
        let image = picture.png.clone().unwrap_or_else(|| bitmap(picture));
        // 256 does not fit in a byte and is written as 0.
        let side = u8::try_from(picture.side).unwrap_or(0);
        out.extend([side, side, 0, 0]);
        put16(&mut out, 1);
        put16(&mut out, BITS);
        put32(&mut out, image.len() as u32);
        put32(&mut out, offset as u32);
        offset += image.len();
        images.push(image);
    }
    out.extend(images.into_iter().flatten());
    Ok(out)
}

/// A bitmap without its file header: BGRA from the bottom row up, then a mask of one bit a pixel.
#[cfg(any(feature = "svg", test))]
fn bitmap(picture: &IconPicture) -> Vec<u8> {
    let side = picture.side as usize;
    let mask_row = side.div_ceil(32) * 4;
    let mut out = Vec::new();
    put32(&mut out, BITMAP_HEADER);
    put32(&mut out, picture.side);
    // Twice the height, for the picture and its mask.
    put32(&mut out, picture.side * 2);
    put16(&mut out, 1);
    put16(&mut out, BITS);
    out.extend([0; 24]);
    for row in picture.rgba.chunks_exact(side * 4).rev() {
        for &[red, green, blue, alpha] in row.as_chunks::<4>().0 {
            out.extend([blue, green, red, alpha]);
        }
    }
    for row in picture.rgba.chunks_exact(side * 4).rev() {
        let mut mask = vec![0_u8; mask_row];
        for (x, &[.., alpha]) in row.as_chunks::<4>().0.iter().enumerate() {
            if alpha == 0
                && let Some(byte) = mask.get_mut(x / 8)
            {
                *byte |= 0x80 >> (x % 8);
            }
        }
        out.extend(mask);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(side: u32, png: Option<Vec<u8>>) -> IconPicture {
        IconPicture {
            side,
            rgba: vec![7; (side * side * 4) as usize],
            png,
        }
    }

    #[test]
    fn a_written_icon_comes_apart_into_its_pictures() {
        let file = write(&[picture(16, None), picture(256, Some(b"a png".to_vec()))]).unwrap();
        let resources = resources(&file, 5).unwrap();
        let [small, large, group] = resources.as_slice() else {
            panic!("{} resources", resources.len());
        };
        assert_eq!(small.data.len(), 40 + 16 * 16 * 4 + 16 * 4);
        assert_eq!(large.data, b"a png");
        assert_eq!((group.kind, group.id), (ResourceType::IconGroup, 5));
        assert_eq!(group.data.len(), HEADER + 2 * 14);
        assert_eq!(group.data[HEADER + 14], 0, "256 is written as 0");
        assert_eq!(group.data[HEADER + 14 + SHARED_ENTRY..], 2_u16.to_le_bytes());
    }

    #[test]
    fn a_bitmap_is_bgra_from_the_bottom_with_a_mask() {
        let mut rgba = vec![0; 16];
        rgba[..4].copy_from_slice(&[1, 2, 3, 255]);
        let bytes = bitmap(&IconPicture {
            side: 2,
            rgba,
            png: None,
        });
        let pixels = &bytes[BITMAP_HEADER as usize..];
        assert_eq!(pixels[8..12], [3, 2, 1, 255]);
        assert_eq!(pixels[16..], [0b1100_0000, 0, 0, 0, 0b0100_0000, 0, 0, 0]);
    }

    #[test]
    fn a_broken_file_is_an_error() {
        let file = write(&[picture(16, None)]).unwrap();
        assert_eq!(resources(b"\x89PNG\r\n", 1).err(), Some(IcoError::NotAnIcon));
        assert_eq!(resources(&file[..file.len() - 1], 1).err(), Some(IcoError::CutOff));
        assert_eq!(resources(&file[..10], 1).err(), Some(IcoError::CutOff));
        assert_eq!(write(&[picture(257, None)]), Err(IcoError::Picture));
    }
}
