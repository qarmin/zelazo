use std::{
    collections::HashMap,
    sync::{Arc, OnceLock, PoisonError, RwLock},
};

use zelazo_scene::{Assets, NoAssets, Rgba8Image};
use zelazo_video::VideoFrame;

use crate::{
    RenderError,
    decode::{Encoding, ImageDecoder},
};

/// Images an application adds, replaces and removes while it runs (a photo read from a disk, a page a service
/// rendered): every clone is the same store, so one clone goes to the window or harness and another stays with
/// whoever loads the pictures, on any thread. A source is drawn again only when the view changes, so a picture that
/// replaces another needs a source of its own (`report-7#2`); [`SharedAssets::replace`] makes one.
#[derive(Clone, Debug, Default)]
pub struct SharedAssets<A = NoAssets> {
    images: Arc<RwLock<HashMap<String, Stored>>>,
    decoders: Arc<RwLock<Vec<Arc<dyn ImageDecoder>>>>,
    other: A,
}

#[derive(Debug)]
struct Stored {
    picture: Picture,
    version: u64,
}

#[derive(Debug)]
enum Decoder {
    Builtin(Encoding),
    Own(Arc<dyn ImageDecoder>),
}

impl Decoder {
    fn decode(&self, bytes: &[u8], size: (u32, u32)) -> Option<Rgba8Image> {
        let image = match self {
            Self::Builtin(encoding) => encoding.decode(bytes).ok()?,
            Self::Own(decoder) => decoder.decode(bytes).ok()?,
        };
        ((image.width, image.height) == size && image.is_consistent()).then_some(image)
    }
}

#[derive(Debug)]
enum Picture {
    Decoded(Arc<Rgba8Image>),
    /// Decoded the first time it is drawn; `None` there once the file turned out unreadable.
    File {
        decoder: Decoder,
        bytes: Arc<[u8]>,
        size: (u32, u32),
        decoded: OnceLock<Option<Arc<Rgba8Image>>>,
    },
}

impl Picture {
    fn size(&self) -> (u32, u32) {
        match self {
            Self::Decoded(image) => (image.width, image.height),
            Self::File { size, .. } => *size,
        }
    }

    fn image(&self) -> Option<Arc<Rgba8Image>> {
        match self {
            Self::Decoded(image) => Some(image.clone()),
            Self::File {
                decoder,
                bytes,
                size,
                decoded,
            } => decoded
                .get_or_init(|| decoder.decode(bytes, *size).map(Arc::new))
                .clone(),
        }
    }
}

impl SharedAssets {
    pub fn new() -> Self {
        Self::default()
    }
}

impl<A> SharedAssets<A> {
    /// Sources that name none of the stored images are looked up in `other`.
    pub fn or<B: Assets>(self, other: B) -> SharedAssets<B> {
        SharedAssets {
            images: self.images,
            decoders: self.decoders,
            other,
        }
    }

    /// Stores `image` as `name` and returns the source an image node draws it by: `name` the first time, `name#2`,
    /// `name#3` after each replacement, so the view that asks for the new source is drawn again.
    pub fn replace(&self, name: &str, image: Rgba8Image) -> String {
        self.store(name, Picture::Decoded(Arc::new(image)))
    }

    /// As [`SharedAssets::replace`] with a PNG file, decoded the first time it is drawn: pictures an application
    /// bundles cost nothing at its start, which a weak CPU feels (two photos took half of a start on an i.MX6). The
    /// header is read now, so [`SharedAssets::size`] answers at once; a file that turns out unreadable later is a
    /// missing asset.
    pub fn replace_png(&self, name: &str, bytes: impl Into<Arc<[u8]>>) -> Result<String, RenderError> {
        let bytes = bytes.into();
        let size = (Encoding::sniff(&bytes) == Some(Encoding::Png))
            .then(|| Encoding::Png.size(&bytes))
            .flatten()
            .ok_or_else(|| RenderError::Png(format!("{name} has no PNG header")))?;
        Ok(self.store_file(name, (Decoder::Builtin(Encoding::Png), bytes), size))
    }

    /// As [`SharedAssets::replace_png`] with a file of a format a decoder of [`SharedAssets::add_decoder`] takes,
    /// or else a PNG, JPEG or TIFF file (the `jpeg` and `tiff` features), told apart by its first bytes.
    pub fn replace_file(&self, name: &str, bytes: impl Into<Arc<[u8]>>) -> Result<String, RenderError> {
        let bytes = bytes.into();
        let own = {
            let decoders = self.decoders.read().unwrap_or_else(PoisonError::into_inner);
            decoders
                .iter()
                .find_map(|decoder| Some((Decoder::Own(Arc::clone(decoder)), decoder.size(&bytes)?)))
        };
        let (decoder, size) = if let Some(found) = own {
            found
        } else {
            let encoding = Encoding::sniff(&bytes).ok_or_else(|| {
                RenderError::Decode(format!("{name} is not a file of any decoder, nor a PNG, JPEG or TIFF"))
            })?;
            let size = encoding
                .size(&bytes)
                .ok_or_else(|| RenderError::Decode(format!("{name}: no size in its {encoding:?} header")))?;
            (Decoder::Builtin(encoding), size)
        };
        Ok(self.store_file(name, (decoder, bytes), size))
    }

    /// Files `decoder` takes are decoded by it from now on, before the built-in formats and the decoders added
    /// earlier; every clone of the store shares it.
    pub fn add_decoder(&self, decoder: impl ImageDecoder) {
        let mut decoders = self.decoders.write().unwrap_or_else(PoisonError::into_inner);
        decoders.insert(0, Arc::new(decoder));
    }

    fn store_file(&self, name: &str, (decoder, bytes): (Decoder, Arc<[u8]>), size: (u32, u32)) -> String {
        self.store(
            name,
            Picture::File {
                decoder,
                bytes,
                size,
                decoded: OnceLock::new(),
            },
        )
    }

    fn store(&self, name: &str, picture: Picture) -> String {
        let mut images = self.images.write().unwrap_or_else(PoisonError::into_inner);
        let version = images.get(name).map_or(1, |stored| stored.version + 1);
        images.insert(name.to_owned(), Stored { picture, version });
        versioned(name, version)
    }

    /// The source of the image stored as `name` now; `None` before the first [`SharedAssets::replace`].
    pub fn source(&self, name: &str) -> Option<String> {
        let images = self.images.read().unwrap_or_else(PoisonError::into_inner);
        images.get(name).map(|stored| versioned(name, stored.version))
    }

    /// Width and height of the image stored as `name`, for a view that fits a box to its picture.
    pub fn size(&self, name: &str) -> Option<(u32, u32)> {
        let images = self.images.read().unwrap_or_else(PoisonError::into_inner);
        images.get(name).map(|stored| stored.picture.size())
    }

    pub fn remove(&self, name: &str) -> bool {
        let mut images = self.images.write().unwrap_or_else(PoisonError::into_inner);
        images.remove(name).is_some()
    }

    /// Names of the stored images, sorted.
    pub fn names(&self) -> Vec<String> {
        let images = self.images.read().unwrap_or_else(PoisonError::into_inner);
        let mut names: Vec<String> = images.keys().cloned().collect();
        names.sort_unstable();
        names
    }

    /// Removes every stored image and returns how many there were.
    pub fn clear(&self) -> usize {
        let mut images = self.images.write().unwrap_or_else(PoisonError::into_inner);
        let count = images.len();
        images.clear();
        count
    }

    fn stored(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        let images = self.images.read().unwrap_or_else(PoisonError::into_inner);
        let (name, version) = match source.rsplit_once('#') {
            Some((name, version)) if images.contains_key(name) => (name, version.parse().ok()?),
            _ => (source, 1),
        };
        let stored = images.get(name)?;
        if stored.version == version {
            stored.picture.image()
        } else {
            None
        }
    }
}

fn versioned(name: &str, version: u64) -> String {
    if version == 1 {
        name.to_owned()
    } else {
        format!("{name}#{version}")
    }
}

impl<A: Assets> Assets for SharedAssets<A> {
    fn image(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        self.stored(source).or_else(|| self.other.image(source))
    }

    fn video_frame(&self, source: &str) -> Option<Arc<VideoFrame>> {
        self.other.video_frame(source)
    }

    fn video_waiting(&self, source: &str) -> bool {
        self.other.video_waiting(source)
    }

    fn canvas(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        self.other.canvas(source)
    }

    fn is_mask(&self, source: &str) -> bool {
        self.other.is_mask(source)
    }

    fn scaled_source(&self, source: &str, factor: f32) -> Option<String> {
        self.other.scaled_source(source, factor)
    }
}

#[cfg(test)]
mod tests {
    use zelazo_scene::MemoryAssets;

    use super::*;

    fn square(side: u32, value: u8) -> Rgba8Image {
        Rgba8Image {
            width: side,
            height: side,
            data: vec![value; (side * side * 4) as usize],
        }
    }

    #[test]
    fn a_replaced_image_gets_a_new_source_and_the_old_one_stops_resolving() {
        let fixed = MemoryAssets::default().with("logo", square(1, 9));
        let loader = SharedAssets::new();
        let assets = loader.clone().or(fixed);
        assert_eq!(loader.source("page"), None);
        assert!(assets.image("page").is_none());

        assert_eq!(loader.replace("page", square(2, 10)), "page");
        assert_eq!(assets.image("page").unwrap().width, 2);
        assert_eq!(loader.size("page"), Some((2, 2)));

        assert_eq!(loader.replace("page", square(3, 20)), "page#2");
        assert_eq!(loader.source("page").as_deref(), Some("page#2"));
        assert_eq!(assets.image("page#2").unwrap().width, 3);
        assert!(
            assets.image("page").is_none(),
            "a stale source is a missing asset, not the new picture"
        );

        assert_eq!(assets.image("logo").unwrap().data[0], 9, "other sources go on");
        assert!(loader.remove("page"));
        assert!(assets.image("page#2").is_none());
    }

    #[test]
    fn stored_names_are_listed_and_cleared() {
        let store = SharedAssets::new();
        store.replace("b", square(1, 1));
        store.replace("a", square(1, 2));
        assert_eq!(store.names(), ["a", "b"]);
        assert_eq!(store.clear(), 2);
        assert!(store.names().is_empty());
        assert!(store.image("a").is_none());
    }

    #[test]
    fn a_png_stored_as_it_is_tells_its_size_at_once_and_is_decoded_when_drawn() {
        let mut frame = crate::Frame::new(3, 2).unwrap();
        frame.pixmap_mut().data_as_u8_slice_mut()[..4].copy_from_slice(&[10, 20, 30, 255]);
        let png = frame.to_png().unwrap();
        let store = SharedAssets::new();
        assert_eq!(store.replace_png("photo", png.clone()).unwrap(), "photo");
        assert_eq!(store.size("photo"), Some((3, 2)));
        assert_eq!(store.image("photo").unwrap().data[..4], [10, 20, 30, 255]);
        assert_eq!(store.replace_png("photo", png).unwrap(), "photo#2");

        store.replace_png("text", b"not a png".to_vec()).unwrap_err();
        let mut cut = frame.to_png().unwrap();
        let image_data = cut.windows(4).position(|kind| kind == b"IDAT").unwrap();
        cut.truncate(image_data + 6);
        store.replace_png("cut", cut).unwrap();
        assert_eq!(
            store.size("cut"),
            Some((3, 2)),
            "the chunks before the pixels alone are read at first"
        );
        assert!(store.image("cut").is_none(), "unreadable once drawn: a missing asset");
    }

    #[test]
    fn a_png_keeps_its_pixels_with_straight_alpha() {
        let mut frame = crate::Frame::new(2, 1).unwrap();
        frame.pixmap_mut().data_as_u8_slice_mut()[..4].copy_from_slice(&[200, 100, 50, 255]);
        let image = Encoding::Png.decode(&frame.to_png().unwrap()).unwrap();
        assert!(image.is_consistent());
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.data, [200, 100, 50, 255, 0, 0, 0, 0]);
        Encoding::Png.decode(b"not a png").unwrap_err();
    }

    /// "TOY", a side, then one grey byte per pixel; counts its decodes.
    #[derive(Debug, Default)]
    struct Toy(std::sync::atomic::AtomicUsize);

    impl ImageDecoder for Toy {
        fn size(&self, bytes: &[u8]) -> Option<(u32, u32)> {
            let [b'T', b'O', b'Y', side, ..] = *bytes else {
                return None;
            };
            Some((u32::from(side), u32::from(side)))
        }

        fn decode(&self, bytes: &[u8]) -> Result<Rgba8Image, String> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let side = u32::from(*bytes.get(3).ok_or("no side")?);
            let data = bytes
                .get(4..)
                .ok_or("no pixels")?
                .iter()
                .flat_map(|&grey| [grey, grey, grey, 255])
                .collect();
            Ok(Rgba8Image {
                width: side,
                height: side,
                data,
            })
        }
    }

    #[test]
    fn a_decoder_of_the_application_takes_its_files_lazily_and_one_that_lies_about_the_size_draws_nothing() {
        let store = SharedAssets::new();
        store.replace_file("toy", b"TOY\x02abcd".to_vec()).unwrap_err();
        let loader = store.clone();
        loader.add_decoder(Toy::default());
        assert_eq!(store.replace_file("toy", b"TOY\x02abcd".to_vec()).unwrap(), "toy");
        assert_eq!(store.size("toy"), Some((2, 2)), "from the header");
        let image = store.image("toy").unwrap();
        assert_eq!(image.data[..8], [b'a', b'a', b'a', 255, b'b', b'b', b'b', 255]);
        store.image("toy").unwrap();
        let decodes = |store: &SharedAssets| {
            let decoders = store.decoders.read().unwrap();
            format!("{:?}", decoders[0])
        };
        assert!(decodes(&store).contains("Toy(1)"), "decoded once: {}", decodes(&store));
        store.replace_file("short", b"TOY\x03ab".to_vec()).unwrap();
        assert!(store.image("short").is_none(), "fewer pixels than its header says");
        let mut png = crate::Frame::new(1, 1).unwrap().to_png().unwrap();
        assert_eq!(
            store.replace_file("png", std::mem::take(&mut png)).unwrap(),
            "png",
            "PNG still built in"
        );
    }
}
