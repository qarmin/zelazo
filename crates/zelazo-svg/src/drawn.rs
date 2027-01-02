//! The pictures files were drawn into, by source, held to a number of bytes.

use std::{collections::HashMap, sync::Arc};

use zelazo_scene::Rgba8Image;

/// Two pictures the size of a 4K screen. An illustration that grows with its window has another size, and so another
/// picture, in every frame of a resize.
const HALF_BYTES: usize = 64 << 20;
/// What a picture costs besides its pixels, so that sources that draw nothing are bounded too.
const ENTRY_BYTES: usize = 128;

/// `None` for a file that draws nothing.
type Picture = Option<Arc<Rgba8Image>>;

/// Two halves: a full one becomes the older, whose pictures go with the next full one unless they are asked for again.
#[derive(Default)]
pub(crate) struct Drawn {
    newer: HashMap<String, Picture>,
    older: HashMap<String, Picture>,
    newer_bytes: usize,
}

impl Drawn {
    pub(crate) fn get(&mut self, source: &str) -> Option<Picture> {
        if let Some(picture) = self.newer.get(source) {
            return Some(picture.clone());
        }
        let (source, picture) = self.older.remove_entry(source)?;
        self.insert(source, picture.clone());
        Some(picture)
    }

    pub(crate) fn insert(&mut self, source: String, picture: Picture) {
        let bytes = picture.as_ref().map_or(0, |picture| picture.data.len()) + ENTRY_BYTES;
        if self.newer_bytes + bytes > HALF_BYTES && !self.newer.is_empty() {
            self.older = std::mem::take(&mut self.newer);
            self.newer_bytes = 0;
        }
        if self.newer.insert(source, picture).is_none() {
            self.newer_bytes += bytes;
        }
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEGABYTE: usize = 1 << 20;

    fn picture(megabytes: usize) -> Arc<Rgba8Image> {
        Arc::new(Rgba8Image {
            width: 512,
            height: 512 * megabytes as u32,
            data: vec![0; megabytes * MEGABYTE],
        })
    }

    fn held(drawn: &Drawn) -> usize {
        let pictures = drawn.newer.values().chain(drawn.older.values()).flatten();
        pictures.map(|picture| picture.data.len()).sum()
    }

    #[test]
    fn a_resized_picture_leaves_no_trail_and_an_icon_drawn_all_along_stays() {
        let mut drawn = Drawn::default();
        drawn.insert("icon@16x16".to_owned(), Some(picture(1)));
        let icon = drawn.get("icon@16x16").flatten().expect("kept");
        for step in 0..100 {
            drawn.insert(format!("logo@{step}x{step}"), Some(picture(8)));
            let again = drawn.get("icon@16x16").flatten().expect("asked for in every frame");
            assert!(Arc::ptr_eq(&icon, &again));
            assert!(held(&drawn) <= 2 * HALF_BYTES, "{} bytes", held(&drawn));
        }
    }

    #[test]
    fn pictures_larger_than_a_half_are_kept_while_they_are_shown() {
        let mut drawn = Drawn::default();
        drawn.insert("sky".to_owned(), Some(picture(65)));
        drawn.insert("sea".to_owned(), Some(picture(65)));
        for _ in 0..3 {
            assert!(drawn.get("sky").is_some() && drawn.get("sea").is_some());
        }
    }

    #[test]
    fn sources_that_draw_nothing_are_bounded_too() {
        let mut drawn = Drawn::default();
        for step in 0..3 * HALF_BYTES / ENTRY_BYTES {
            drawn.insert(step.to_string(), None);
        }
        assert!(drawn.newer.len() + drawn.older.len() <= 2 * HALF_BYTES / ENTRY_BYTES);
    }
}
