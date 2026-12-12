use image::{ImageFormat, RgbImage};
use std::io::Cursor;

fn main() {
    let img = RgbImage::from_fn(64, 64, |x, y| image::Rgb([x as u8, y as u8, 128]));
    for fmt in [ImageFormat::Png, ImageFormat::Jpeg] {
        let mut bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut bytes), fmt).expect("encode");
        let back = image::load_from_memory_with_format(&bytes, fmt).expect("decode");
        println!("{fmt:?}: {} bytes -> {}x{}", bytes.len(), back.width(), back.height());
    }
}
