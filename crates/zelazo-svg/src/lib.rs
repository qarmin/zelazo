//! SVG pictures as images of the size they are shown at: an icon is drawn from its file at every size a view asks
//! for, never stretched from a bitmap. Rendering is imagia's SVG codec (system fonts only for `text`).

use std::{
    collections::HashMap,
    fmt,
    str::FromStr,
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

use zelazo_scene::{Assets, Rgba8Image};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum SvgError {
    #[error("the SVG cannot be read: {0}")]
    Parse(String),
    #[error("a picture {0}x{1} cannot be made")]
    Size(u32, u32),
}

/// What the pixels of the picture carry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Ink {
    /// White with the opacity of the drawing: an icon that takes the `foreground` of its image node.
    #[default]
    Mask,
    /// The colors of the file.
    Colors,
}

/// An SVG file that was checked to be readable; every size is decoded from its bytes.
pub struct Svg {
    data: Arc<[u8]>,
    size: (u32, u32),
}

impl fmt::Debug for Svg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (width, height) = self.size;
        write!(f, "Svg({width}x{height})")
    }
}

impl Svg {
    pub fn parse(data: &[u8]) -> Result<Self, SvgError> {
        let info = imagia::info(data).map_err(|error| SvgError::Parse(error.to_string()))?;
        if info.format != imagia::Format::Svg {
            return Err(SvgError::Parse("not an SVG file".to_owned()));
        }
        Ok(Self {
            data: data.into(),
            size: (info.width, info.height),
        })
    }

    /// The size the file gives itself.
    pub fn size(&self) -> (f32, f32) {
        (self.size.0 as f32, self.size.1 as f32)
    }

    /// The drawing as large as fits in exactly `width` by `height` pixels, its shape kept, in the middle.
    pub fn render(&self, width: u32, height: u32, ink: Ink) -> Result<Rgba8Image, SvgError> {
        if width == 0 || height == 0 {
            return Err(SvgError::Size(width, height));
        }
        let drawn = imagia::Decode::new(&self.data)
            .format(imagia::Format::Svg)
            .render_size(width, height)
            .run()
            .map_err(|error| SvgError::Parse(error.to_string()))?;
        let (drawn_width, drawn_height) = (drawn.width().min(width), drawn.height().min(height));
        let (left, top) = ((width - drawn_width) / 2, (height - drawn_height) / 2);
        let source = drawn.width() as usize;
        let rgba = drawn.into_rgba8();
        let mut data = vec![0; width as usize * height as usize * 4];
        for row in 0..drawn_height as usize {
            let from = row * source * 4;
            let to = ((top as usize + row) * width as usize + left as usize) * 4;
            let length = drawn_width as usize * 4;
            let (Some(line), Some(target)) = (rgba.get(from..from + length), data.get_mut(to..to + length)) else {
                return Err(SvgError::Size(width, height));
            };
            target.copy_from_slice(line);
        }
        if ink == Ink::Mask {
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel[..3].fill(u8::MAX);
            }
        }
        Ok(Rgba8Image { width, height, data })
    }
}

/// The name of one picture of an SVG as an image source: `gear@24x24`, `logo@120x40#colors`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SvgSource {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub ink: Ink,
}

impl SvgSource {
    /// A mask of the drawing (to be tinted by `foreground`) that fits a box of this size.
    pub fn new(name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            name: name.into(),
            width,
            height,
            ink: Ink::Mask,
        }
    }

    /// With the colors of the file instead of white.
    #[must_use]
    pub fn colors(mut self) -> Self {
        self.ink = Ink::Colors;
        self
    }
}

impl fmt::Display for SvgSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}x{}", self.name, self.width, self.height)?;
        if self.ink == Ink::Colors {
            f.write_str("#colors")?;
        }
        Ok(())
    }
}

impl From<SvgSource> for String {
    fn from(source: SvgSource) -> Self {
        source.to_string()
    }
}

/// The text is not `name@WIDTHxHEIGHT` with the optional flag `#colors`.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} does not name a picture of an SVG, such as gear@24x24")]
pub struct NotAnSvgSource(String);

impl FromStr for SvgSource {
    type Err = NotAnSvgSource;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let wrong = || NotAnSvgSource(text.to_owned());
        let mut parts = text.split('#');
        let (name, size) = parts
            .next()
            .and_then(|first| first.rsplit_once('@'))
            .ok_or_else(wrong)?;
        let (width, height) = size.split_once('x').ok_or_else(wrong)?;
        let mut source = Self::new(
            name,
            width.parse().map_err(|_| wrong())?,
            height.parse().map_err(|_| wrong())?,
        );
        for flag in parts {
            source = match flag {
                "colors" => source.colors(),
                _ => return Err(wrong()),
            };
        }
        if name.is_empty() {
            return Err(wrong());
        }
        Ok(source)
    }
}

/// SVG files by name, drawn when a size of one is first asked for and kept from then on. `or` hands every other
/// source (photos, canvases, video) on to the assets of the application.
pub struct SvgAssets<A = zelazo_scene::NoAssets> {
    files: HashMap<String, File>,
    drawn: Mutex<HashMap<String, Option<Arc<Rgba8Image>>>>,
    other: A,
}

enum File {
    Parsed(Svg),
    /// Parsed when first drawn or measured; one that does not parse draws nothing (the frame reports it missing).
    Lazy(&'static [u8], OnceLock<Option<Svg>>),
}

impl File {
    fn svg(&self) -> Option<&Svg> {
        match self {
            Self::Parsed(svg) => Some(svg),
            Self::Lazy(data, parsed) => parsed.get_or_init(|| Svg::parse(data).ok()).as_ref(),
        }
    }
}

impl Default for SvgAssets {
    fn default() -> Self {
        Self::new()
    }
}

impl SvgAssets {
    pub fn new() -> Self {
        Self {
            files: HashMap::new(),
            drawn: Mutex::default(),
            other: zelazo_scene::NoAssets,
        }
    }
}

impl<A> SvgAssets<A> {
    pub fn add(&mut self, name: impl Into<String>, data: &[u8]) -> Result<(), SvgError> {
        self.files.insert(name.into(), File::Parsed(Svg::parse(data)?));
        self.drawn.get_mut().unwrap_or_else(PoisonError::into_inner).clear();
        Ok(())
    }

    /// Like `add`, but the file is parsed only when it is first drawn or measured: an application with many icons
    /// starts without parsing the ones its first screens do not show. Check the files in a test with `add`.
    pub fn add_lazily(&mut self, name: impl Into<String>, data: &'static [u8]) {
        self.files.insert(name.into(), File::Lazy(data, OnceLock::new()));
        self.drawn.get_mut().unwrap_or_else(PoisonError::into_inner).clear();
    }

    pub fn with(mut self, name: impl Into<String>, data: &[u8]) -> Result<Self, SvgError> {
        self.add(name, data)?;
        Ok(self)
    }

    /// Sources that name none of these files are looked up in `other`.
    pub fn or<B: Assets>(self, other: B) -> SvgAssets<B> {
        SvgAssets {
            files: self.files,
            drawn: self.drawn,
            other,
        }
    }

    /// The size the file gives itself, for a view that sizes a box by the shape of its icon.
    pub fn size(&self, name: &str) -> Option<(f32, f32)> {
        self.files.get(name).and_then(File::svg).map(Svg::size)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    fn drawn(&self, source: &str) -> Option<Option<Arc<Rgba8Image>>> {
        let mut drawn = self.drawn.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = drawn.get(source) {
            return Some(found.clone());
        }
        let wanted: SvgSource = source.parse().ok()?;
        let file = self.files.get(&wanted.name)?;
        let image = file
            .svg()
            .and_then(|svg| svg.render(wanted.width, wanted.height, wanted.ink).ok())
            .map(Arc::new);
        drawn.insert(source.to_owned(), image.clone());
        Some(image)
    }
}

impl<A: Assets> Assets for SvgAssets<A> {
    fn image(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        match self.drawn(source) {
            Some(image) => image,
            None => self.other.image(source),
        }
    }

    fn video_frame(&self, source: &str) -> Option<Arc<zelazo_video::VideoFrame>> {
        self.other.video_frame(source)
    }

    fn video_waiting(&self, source: &str) -> bool {
        self.other.video_waiting(source)
    }

    fn canvas(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        self.other.canvas(source)
    }

    /// `gear@24x24` drawn at 1.5 is `gear@36x36`: the file drawn at the size the display shows it at.
    fn scaled_source(&self, source: &str, factor: f32) -> Option<String> {
        let Ok(wanted) = source.parse::<SvgSource>() else {
            return self.other.scaled_source(source, factor);
        };
        if !self.files.contains_key(&wanted.name) {
            return self.other.scaled_source(source, factor);
        }
        let pixels = |length: u32| ((length as f32 * factor).round() as u32).max(1);
        let scaled = SvgSource {
            width: pixels(wanted.width),
            height: pixels(wanted.height),
            ..wanted
        };
        Some(scaled.to_string())
    }
}
