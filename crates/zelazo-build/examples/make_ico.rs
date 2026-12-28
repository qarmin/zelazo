//! Makes the `.ico` of an application from one SVG, every size drawn from the drawing itself: `just icon FILE.svg FILE.ico`.

use std::error::Error;

use zelazo_build::{IconPicture, write_ico};
use zelazo_raster_cpu::Frame;
use zelazo_svg::{Fit, Ink, Svg};

/// Title bar, taskbar and Explorer at the display scales 100% to 200%, and the large tiles.
const SIDES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];
/// From here on a PNG is stored, as other tools do: smaller, and read by every Windows since Vista.
const PNG_FROM: u32 = 128;

fn main() -> Result<(), Box<dyn Error>> {
    let mut paths = std::env::args_os().skip(1);
    let (Some(source), Some(target), None) = (paths.next(), paths.next(), paths.next()) else {
        return Err("usage: make_ico FILE.svg FILE.ico".into());
    };
    let svg = Svg::parse(&std::fs::read(source)?)?;
    let pictures = SIDES
        .into_iter()
        .map(|side| picture(&svg, side))
        .collect::<Result<Vec<_>, _>>()?;
    std::fs::write(target, write_ico(&pictures)?)?;
    Ok(())
}

fn picture(svg: &Svg, side: u32) -> Result<IconPicture, Box<dyn Error>> {
    let rgba = svg.render(side, side, Fit::Contain, Ink::Colors)?.data;
    let png = (side >= PNG_FROM)
        .then(|| Frame::from_rgba(side, side, premultiplied(&rgba))?.to_png())
        .transpose()?;
    Ok(IconPicture { side, rgba, png })
}

fn premultiplied(rgba: &[u8]) -> Vec<u8> {
    let scaled = |channel: u8, alpha: u8| ((u16::from(channel) * u16::from(alpha) + 127) / 255) as u8;
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[red, green, blue, alpha]| [scaled(red, alpha), scaled(green, alpha), scaled(blue, alpha), alpha])
        .collect()
}
