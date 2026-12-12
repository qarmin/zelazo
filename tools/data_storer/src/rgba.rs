/// A decoded picture as 8-bit RGBA rows, the pixel container of the comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl RgbaImage {
    pub fn from_rgba8(width: u32, height: u32, data: Vec<u8>) -> Option<Self> {
        (data.len() == width as usize * height as usize * 4).then_some(Self { width, height, data })
    }

    pub fn from_pixel(width: u32, height: u32, pixel: [u8; 4]) -> Self {
        let data = pixel.repeat(width as usize * height as usize);
        Self { width, height, data }
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn height(&self) -> u32 {
        self.height
    }

    fn offset(&self, x: u32, y: u32) -> usize {
        (y as usize * self.width as usize + x as usize) * 4
    }

    pub fn get_pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let offset = self.offset(x, y);
        self.data
            .get(offset..offset + 4)
            .and_then(|pixel| <[u8; 4]>::try_from(pixel).ok())
            .unwrap_or_default()
    }

    pub fn put_pixel(&mut self, x: u32, y: u32, pixel: [u8; 4]) {
        let offset = self.offset(x, y);
        if let Some(target) = self.data.get_mut(offset..offset + 4) {
            target.copy_from_slice(&pixel);
        }
    }

    pub fn pixels(&self) -> impl Iterator<Item = [u8; 4]> + '_ {
        self.data.as_chunks::<4>().0.iter().copied()
    }

    pub fn enumerate_pixels(&self) -> impl Iterator<Item = (u32, u32, [u8; 4])> + '_ {
        let width = self.width.max(1);
        self.pixels()
            .enumerate()
            .map(move |(index, pixel)| ((index as u32) % width, (index as u32) / width, pixel))
    }
}
