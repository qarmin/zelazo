use imagia::{ColorType, Encode, Image};

/// An RGB test picture that encodes to PNG.
pub struct Picture {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl Picture {
    pub fn new(width: u32, height: u32, fill: [u8; 3]) -> Self {
        Self {
            width,
            height,
            data: fill.repeat(width as usize * height as usize),
        }
    }

    pub fn put(&mut self, x: u32, y: u32, color: [u8; 3]) {
        let offset = (y as usize * self.width as usize + x as usize) * 3;
        self.data[offset..offset + 3].copy_from_slice(&color);
    }

    pub fn png(self) -> Vec<u8> {
        Image::from_u8(self.width, self.height, ColorType::Rgb, self.data)
            .unwrap()
            .encode(Encode::Png)
            .unwrap()
    }
}
