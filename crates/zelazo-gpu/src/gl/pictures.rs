//! Small pictures (icons, most of them) share one texture. With a texture each, every icon on a screen is a draw call
//! of its own, and a Vivante GC2000 driver spends about a tenth of a millisecond of CPU on each: a long list had
//! sixteen of them a frame. Pictures in the shared texture are drawn in the calls of the other pictures there.

use glow::HasContext;

use super::{GlLevel, texture, write_texels};
use crate::scene::instances::Place;
use crate::scene::pixels::{Pixels, premultiplied};

/// The side of the shared texture: a megabyte of RGBA, room for a hundred icons of 48 pixels.
const SIDE: u32 = 512;
/// Pictures up to this wide and high go into the shared texture.
const LARGEST: u32 = 128;

struct Shelf {
    y: u32,
    height: u32,
    /// Where the next picture of the shelf starts.
    end: u32,
}

struct Picture {
    source: String,
    /// The level of the image the pixels are.
    mip: u32,
    pixels: Pixels,
    place: Place,
}

/// The shared texture and what is in it. A place is not given back while the texture lives: a picture that changes
/// size gets a new one, and once the texture is full new pictures get textures of their own. A frame that draws none
/// of its pictures frees it all, as a texture of its own is freed. Quads of pictures are built again every frame, so
/// none keeps a place from a texture freed before.
#[derive(Default)]
pub(super) struct SharedPictures {
    texture: Option<glow::Texture>,
    shelves: Vec<Shelf>,
    bottom: u32,
    pictures: Vec<Picture>,
    used: bool,
}

impl SharedPictures {
    pub fn texture(&self) -> Option<glow::Texture> {
        self.texture
    }

    /// Starts a frame: everything goes when the frame before drew none of the pictures.
    pub fn begin_frame(&mut self, gl: &glow::Context) {
        if !std::mem::take(&mut self.used)
            && let Some(texture) = self.texture.take()
        {
            // SAFETY: the context is current and made the texture (the module's contract).
            unsafe { gl.delete_texture(texture) };
            *self = Self::default();
        }
    }

    /// Where `pixels` of `source` are in the shared texture, written there when they are not yet; `None` for a
    /// picture that does not fit or is not there with this size. Returns the bytes sent as well.
    pub fn place(
        &mut self,
        gl: &glow::Context,
        level: GlLevel,
        (source, mip): (&str, u32),
        pixels: &Pixels,
    ) -> Option<(Place, usize)> {
        let (width, height) = pixels.size();
        if !matches!(pixels, Pixels::Image(_)) || width == 0 || height == 0 || width > LARGEST || height > LARGEST {
            return None;
        }
        let known = self
            .pictures
            .iter()
            .position(|picture| picture.source == source && picture.mip == mip);
        if let Some(picture) = known.and_then(|at| self.pictures.get_mut(at)) {
            if picture.pixels.same(pixels) {
                self.used = true;
                return Some((picture.place, 0));
            }
            if (picture.place.width, picture.place.height) == (width, height) {
                picture.pixels = pixels.clone();
                let place = picture.place;
                let sent = self.write(gl, level, place, pixels)?;
                self.used = true;
                return Some((place, sent));
            }
        }
        // A texel of the picture's own edge all around it: filtering at the edge then reads the picture, not a
        // neighbour, as a texture of its own clamps to its edge.
        let (x, y) = self.allocate(width + 2, height + 2)?;
        if self.texture.is_none() {
            // SAFETY: the context is current (the module's contract).
            unsafe { gl.active_texture(glow::TEXTURE1) };
            self.texture = Some(texture(gl, (SIDE, SIDE), level.rgba(), glow::LINEAR).ok()?);
        }
        let place = Place {
            x: x + 1,
            y: y + 1,
            width,
            height,
            side: SIDE,
        };
        let sent = self.write(gl, level, place, pixels)?;
        let picture = Picture {
            source: source.to_owned(),
            mip,
            pixels: pixels.clone(),
            place,
        };
        match known.and_then(|at| self.pictures.get_mut(at)) {
            Some(old) => *old = picture,
            None => self.pictures.push(picture),
        }
        self.used = true;
        Some((place, sent))
    }

    fn allocate(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        let fits =
            |shelf: &&mut Shelf| shelf.height >= height && shelf.height <= height * 2 && SIDE - shelf.end >= width;
        if let Some(shelf) = self.shelves.iter_mut().find(fits) {
            let x = shelf.end;
            shelf.end += width;
            return Some((x, shelf.y));
        }
        if width > SIDE || self.bottom + height > SIDE {
            return None;
        }
        let y = self.bottom;
        self.bottom += height;
        self.shelves.push(Shelf { y, height, end: width });
        Some((0, y))
    }

    /// Writes the picture with its edge repeated around it; the bytes sent.
    fn write(&self, gl: &glow::Context, level: GlLevel, place: Place, pixels: &Pixels) -> Option<usize> {
        let Pixels::Image(image) = pixels else {
            return None;
        };
        let data = premultiplied(&image.data);
        let (width, height) = (place.width as usize, place.height as usize);
        let padded_width = width + 2;
        let mut padded = Vec::with_capacity(padded_width * (height + 2) * 4);
        for row in 0..height + 2 {
            let from = row.clamp(1, height) - 1;
            let line = data.get(from * width * 4..(from + 1) * width * 4)?;
            padded.extend_from_slice(line.get(..4)?);
            padded.extend_from_slice(line);
            padded.extend_from_slice(line.get(line.len() - 4..)?);
        }
        // SAFETY: the context is current and made the texture (the module's contract).
        unsafe {
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, self.texture);
        }
        let part = (place.x - 1, place.y - 1, place.width + 2, place.height + 2);
        write_texels(gl, level, level.rgba(), part, place.width + 2, &padded);
        Some(padded.len())
    }
}
