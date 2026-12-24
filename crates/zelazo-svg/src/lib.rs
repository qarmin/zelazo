//! SVG pictures as images of the size they are shown at: an icon is drawn from its file at every size a view asks
//! for, never stretched from a bitmap. Rendering is imagia's SVG codec (system fonts only for `text`).

use std::{
    borrow::Cow,
    collections::HashMap,
    fmt,
    str::FromStr,
    sync::{Arc, Mutex, OnceLock, PoisonError, RwLock},
};

use imagia::{SvgFit, SvgTree};
use zelazo_ir::ImageSource;
use zelazo_scene::{Assets, Rgba8Image};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum SvgError {
    #[error("the SVG cannot be read: {0}")]
    Parse(String),
    #[error("a picture {0}x{1} cannot be made")]
    Size(u32, u32),
}

/// How a drawing takes a box of another shape than its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fit {
    /// As large as fits, its shape kept, in the middle of the box.
    #[default]
    Contain,
    /// Stretched to the box on both axes.
    Stretch,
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

/// A parsed SVG file, drawn at any size without parsing it again.
pub struct Svg {
    tree: SvgTree,
}

impl fmt::Debug for Svg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (width, height) = self.size();
        write!(f, "Svg({width}x{height})")
    }
}

impl Svg {
    pub fn parse(data: &[u8]) -> Result<Self, SvgError> {
        if imagia::Format::detect(data) != Some(imagia::Format::Svg) {
            return Err(SvgError::Parse("not an SVG file".to_owned()));
        }
        imagia::Decode::new(data)
            .format(imagia::Format::Svg)
            .svg_tree()
            .map(|tree| Self { tree })
            .map_err(|error| SvgError::Parse(error.to_string()))
    }

    /// The size the file gives itself, not rounded.
    pub fn size(&self) -> (f32, f32) {
        let (width, height) = self.tree.size();
        (width as f32, height as f32)
    }

    /// The drawing in exactly `width` by `height` pixels.
    pub fn render(&self, width: u32, height: u32, fit: Fit, ink: Ink) -> Result<Rgba8Image, SvgError> {
        self.render_turned(width, height, fit, ink, 0)
    }

    /// [`Self::render`] with the fitted drawing turned clockwise about the middle of the box by `degrees`; what a
    /// turn carries out of the box is cut off.
    pub fn render_turned(
        &self,
        width: u32,
        height: u32,
        fit: Fit,
        ink: Ink,
        degrees: u16,
    ) -> Result<Rgba8Image, SvgError> {
        let drawn = self.tree.render_turned(width, height, fit.into(), f32::from(degrees));
        Self::picture(drawn, (width, height), ink)
    }

    /// [`Self::render_turned`] on a picture grown evenly on every side to hold the whole turned box
    /// ([`SvgSource::picture_size`]), so nothing of the drawing is cut off; the drawing keeps the size it has in
    /// `width` by `height`.
    pub fn render_turned_whole(
        &self,
        width: u32,
        height: u32,
        fit: Fit,
        ink: Ink,
        degrees: u16,
    ) -> Result<Rgba8Image, SvgError> {
        let drawn = self
            .tree
            .render_turned_whole(width, height, fit.into(), f32::from(degrees));
        Self::picture(drawn, SvgTree::turned_size(width, height, f32::from(degrees)), ink)
    }

    fn picture(
        drawn: imagia::Result<imagia::Image>,
        (width, height): (u32, u32),
        ink: Ink,
    ) -> Result<Rgba8Image, SvgError> {
        let mut data = drawn.map_err(|_| SvgError::Size(width, height))?.into_rgba8();
        if ink == Ink::Mask {
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel[..3].fill(u8::MAX);
            }
        }
        Ok(Rgba8Image { width, height, data })
    }
}

impl From<Fit> for SvgFit {
    fn from(fit: Fit) -> Self {
        match fit {
            Fit::Contain => Self::Contain,
            Fit::Stretch => Self::Stretch,
        }
    }
}

/// The name of one picture of an SVG as an image source: `gear@24x24`, `logo@120x40#colors`, `bar@8x40#stretch`,
/// `arrow@32x32#turn=135`, `arrow@32x32#turn=45#whole`. Give the source itself to `Element::image`: one in one color then
/// takes the color of the text around it. Its text (`to_string`) is only the name of a picture, which is drawn as it is,
/// white (`W-RENDER-005`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SvgSource {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub fit: Fit,
    pub ink: Ink,
    /// Degrees clockwise, 0 to 359.
    pub turn: u16,
    /// The picture grows to hold the whole turned box instead of cutting what the turn carries out of it.
    pub whole: bool,
}

impl SvgSource {
    /// A mask of the drawing, shown in the text color of its place (or the `foreground` of its node), that fits a box of this size.
    pub fn new(name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            name: name.into(),
            width,
            height,
            fit: Fit::Contain,
            ink: Ink::Mask,
            turn: 0,
            whole: false,
        }
    }

    /// With the colors of the file instead of white.
    #[must_use]
    pub fn colors(mut self) -> Self {
        self.ink = Ink::Colors;
        self
    }

    #[must_use]
    pub fn stretched(mut self) -> Self {
        self.fit = Fit::Stretch;
        self
    }

    /// Turned clockwise about the middle of its box, e.g. one arrow file for every direction.
    #[must_use]
    pub fn turned(mut self, degrees: u16) -> Self {
        self.turn = degrees % 360;
        self
    }

    /// Turned without cutting: the picture is [`Self::picture_size`], larger than the box when the turn is not a
    /// multiple of a quarter, with the drawing of the box's size in its middle. Lay the image node out at that size
    /// around the box's middle.
    #[must_use]
    pub fn whole(mut self) -> Self {
        self.whole = true;
        self
    }

    /// The size of the picture in pixels.
    pub fn picture_size(&self) -> (u32, u32) {
        if self.whole {
            SvgTree::turned_size(self.width, self.height, f32::from(self.turn))
        } else {
            (self.width, self.height)
        }
    }
}

impl fmt::Display for SvgSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}x{}", self.name, self.width, self.height)?;
        if self.ink == Ink::Colors {
            f.write_str("#colors")?;
        }
        if self.fit == Fit::Stretch {
            f.write_str("#stretch")?;
        }
        if self.turn != 0 {
            write!(f, "#turn={}", self.turn)?;
        }
        if self.whole {
            f.write_str("#whole")?;
        }
        Ok(())
    }
}

impl From<SvgSource> for String {
    fn from(source: SvgSource) -> Self {
        source.to_string()
    }
}

impl From<SvgSource> for ImageSource {
    fn from(source: SvgSource) -> Self {
        match source.ink {
            Ink::Mask => Self::mask(source.to_string()),
            Ink::Colors => Self::Picture(source.to_string().into()),
        }
    }
}

/// The text is not `name@WIDTHxHEIGHT` with the flags `#colors`, `#stretch`, `#turn=DEGREES` and `#whole`.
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
                "stretch" => source.stretched(),
                "whole" => source.whole(),
                _ => match flag.strip_prefix("turn=").map(str::parse::<u16>) {
                    Some(Ok(degrees)) if degrees < 360 => source.turned(degrees),
                    _ => return Err(wrong()),
                },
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
    files: SvgFiles,
    other: A,
}

/// The files of an [`SvgAssets`], shared with it: a clone stays with the application, which adds files while it
/// runs (icons of a system theme found when a view first asks for them), on any thread.
#[derive(Clone, Default)]
pub struct SvgFiles(Arc<Shared>);

#[derive(Default)]
struct Shared {
    files: RwLock<HashMap<String, Arc<File>>>,
    drawn: Mutex<HashMap<String, Option<Arc<Rgba8Image>>>>,
}

enum File {
    Parsed(Svg),
    /// Parsed when first drawn or measured; one that does not parse draws nothing (the frame reports it missing).
    Lazy(Cow<'static, [u8]>, OnceLock<Option<Svg>>),
}

impl File {
    fn svg(&self) -> Option<&Svg> {
        match self {
            Self::Parsed(svg) => Some(svg),
            Self::Lazy(data, parsed) => parsed.get_or_init(|| Svg::parse(data).ok()).as_ref(),
        }
    }
}

impl SvgFiles {
    fn insert(&self, name: String, file: File) {
        let replaced = {
            let mut files = self.0.files.write().unwrap_or_else(PoisonError::into_inner);
            files.insert(name, Arc::new(file)).is_some()
        };
        // A new name has no drawn pictures yet: only a replaced file has to be drawn again.
        if replaced {
            self.0.drawn.lock().unwrap_or_else(PoisonError::into_inner).clear();
        }
    }

    pub fn add(&self, name: impl Into<String>, data: &[u8]) -> Result<(), SvgError> {
        self.insert(name.into(), File::Parsed(Svg::parse(data)?));
        Ok(())
    }

    /// Like `add`, but the file is parsed only when it is first drawn or measured: an application with many icons
    /// starts without parsing the ones its first screens do not show. Check the files in a test with `add`.
    pub fn add_lazily(&self, name: impl Into<String>, data: impl Into<Cow<'static, [u8]>>) {
        self.insert(name.into(), File::Lazy(data.into(), OnceLock::new()));
    }

    /// Like `add_lazily`, but a file already under `name` stays and keeps its drawn pictures: several threads that
    /// find the same file at once add it once. Tells whether it was added.
    pub fn add_lazily_if_missing(&self, name: impl Into<String>, data: impl Into<Cow<'static, [u8]>>) -> bool {
        let mut files = self.0.files.write().unwrap_or_else(PoisonError::into_inner);
        match files.entry(name.into()) {
            std::collections::hash_map::Entry::Occupied(_) => false,
            std::collections::hash_map::Entry::Vacant(place) => {
                place.insert(Arc::new(File::Lazy(data.into(), OnceLock::new())));
                true
            }
        }
    }

    pub fn contains(&self, name: &str) -> bool {
        self.0
            .files
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(name)
    }

    fn file(&self, name: &str) -> Option<Arc<File>> {
        self.0
            .files
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(name)
            .cloned()
    }

    /// The size the file gives itself, for a view that sizes a box by the shape of its icon.
    pub fn size(&self, name: &str) -> Option<(f32, f32)> {
        self.file(name)?.svg().map(Svg::size)
    }

    /// Names of the files, sorted.
    pub fn names(&self) -> Vec<String> {
        let files = self.0.files.read().unwrap_or_else(PoisonError::into_inner);
        let mut names: Vec<String> = files.keys().cloned().collect();
        names.sort_unstable();
        names
    }

    fn drawn(&self, source: &str) -> Option<Option<Arc<Rgba8Image>>> {
        if let Some(found) = self.0.drawn.lock().unwrap_or_else(PoisonError::into_inner).get(source) {
            return Some(found.clone());
        }
        let wanted: SvgSource = source.parse().ok()?;
        let file = self.file(&wanted.name)?;
        let render = if wanted.whole {
            Svg::render_turned_whole
        } else {
            Svg::render_turned
        };
        let image = file
            .svg()
            .and_then(|svg| render(svg, wanted.width, wanted.height, wanted.fit, wanted.ink, wanted.turn).ok())
            .map(Arc::new);
        self.0
            .drawn
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(source.to_owned(), image.clone());
        Some(image)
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
            files: SvgFiles::default(),
            other: zelazo_scene::NoAssets,
        }
    }
}

/// Assets over files that already exist elsewhere: several windows or harnesses of one process draw the same files.
impl From<SvgFiles> for SvgAssets {
    fn from(files: SvgFiles) -> Self {
        Self {
            files,
            other: zelazo_scene::NoAssets,
        }
    }
}

impl<A> SvgAssets<A> {
    pub fn add(&self, name: impl Into<String>, data: &[u8]) -> Result<(), SvgError> {
        self.files.add(name, data)
    }

    /// See [`SvgFiles::add_lazily`].
    pub fn add_lazily(&self, name: impl Into<String>, data: impl Into<Cow<'static, [u8]>>) {
        self.files.add_lazily(name, data);
    }

    pub fn with(self, name: impl Into<String>, data: &[u8]) -> Result<Self, SvgError> {
        self.add(name, data)?;
        Ok(self)
    }

    /// Sources that name none of these files are looked up in `other`.
    pub fn or<B: Assets>(self, other: B) -> SvgAssets<B> {
        SvgAssets {
            files: self.files,
            other,
        }
    }

    /// The files, to add more of them while the application runs.
    pub fn files(&self) -> SvgFiles {
        self.files.clone()
    }

    /// The size the file gives itself, for a view that sizes a box by the shape of its icon.
    pub fn size(&self, name: &str) -> Option<(f32, f32)> {
        self.files.size(name)
    }

    /// Names of the files, sorted.
    pub fn names(&self) -> Vec<String> {
        self.files.names()
    }
}

impl<A: Assets> Assets for SvgAssets<A> {
    fn image(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        match self.files.drawn(source) {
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

    fn is_mask(&self, source: &str) -> bool {
        match source.parse::<SvgSource>() {
            Ok(named) if self.files.contains(&named.name) => named.ink == Ink::Mask,
            _ => self.other.is_mask(source),
        }
    }

    /// `gear@24x24` drawn at 1.5 is `gear@36x36`: the file drawn at the size the display shows it at.
    fn scaled_source(&self, source: &str, factor: f32) -> Option<String> {
        let Ok(wanted) = source.parse::<SvgSource>() else {
            return self.other.scaled_source(source, factor);
        };
        if !self.files.contains(&wanted.name) {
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
