//! Every size of an icon drawn from one SVG, none stretched from another.

use imagia::{ColorType, Decode, Encode, Format, Image, Result, SvgFit};

use crate::ico::IconPicture;

/// Title bar, taskbar and Explorer at the display scales 100% to 200%, and the large tiles.
const SIDES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];
/// From here on a PNG is stored, as other tools do: smaller, and read by every Windows since Vista.
const PNG_FROM: u32 = 128;

pub(crate) fn pictures(file: &[u8]) -> Result<Vec<IconPicture>> {
    let tree = Decode::new(file).format(Format::Svg).svg_tree()?;
    SIDES
        .into_iter()
        .map(|side| {
            let rgba = tree.render_turned(side, side, SvgFit::Contain, 0.0)?.into_rgba8();
            let png = (side >= PNG_FROM)
                .then(|| Image::from_u8(side, side, ColorType::Rgba, rgba.clone())?.encode(Encode::Png))
                .transpose()?;
            Ok(IconPicture { side, rgba, png })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_is_drawn_from_the_drawing() {
        let red = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2 2"><rect width="1" height="2" fill="#f00"/></svg>"##;
        let pictures = pictures(red).unwrap();
        assert_eq!(pictures.len(), SIDES.len());
        for picture in &pictures {
            assert_eq!(picture.rgba[..4], [255, 0, 0, 255]);
            assert_eq!(picture.rgba[picture.rgba.len() - 1], 0, "the right half is clear");
            assert_eq!(picture.png.is_some(), picture.side >= PNG_FROM);
        }
    }

    #[test]
    fn what_is_no_drawing_is_an_error() {
        pictures(b"hello").unwrap_err();
    }
}
