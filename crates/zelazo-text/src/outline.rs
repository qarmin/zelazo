use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use rustc_hash::FxHashMap;
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, NormalizedCoord, Size},
    outline::{DrawSettings, HintingInstance, OutlinePen, SmoothMode, Target},
};
use zelazo_theme::{TextHinting, TextPosition};

use crate::{colored::has_pictures, shaped::FontFace};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCommand {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CurveTo(f32, f32, f32, f32, f32, f32),
    Close,
}

/// A glyph outline in pixels with y pointing down; the origin is the glyph's origin on the baseline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlyphPath {
    pub commands: Vec<PathCommand>,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum OutlineError {
    #[error("font file {face} index {index} cannot be read: {reason}")]
    BadFont { face: u64, index: u32, reason: String },
    #[error("font file {face} has no outline of glyph {glyph}")]
    NoGlyph { face: u64, glyph: u32 },
    #[error("drawing glyph {glyph} of font file {face} failed: {reason}")]
    Draw { face: u64, glyph: u32, reason: String },
}

/// Turns font units (y up) into pixels with y down, leaning each point right by its height times `slant`.
struct Collector {
    commands: Vec<PathCommand>,
    slant: f32,
}

impl Collector {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (x + y * self.slant, -y)
    }
}

impl OutlinePen for Collector {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.commands.push(PathCommand::MoveTo(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.commands.push(PathCommand::LineTo(x, y));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let ((cx0, cy0), (x, y)) = (self.at(cx0, cy0), self.at(x, y));
        self.commands.push(PathCommand::QuadTo(cx0, cy0, x, y));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let ((cx0, cy0), (cx1, cy1), (x, y)) = (self.at(cx0, cy0), self.at(cx1, cy1), self.at(x, y));
        self.commands.push(PathCommand::CurveTo(cx0, cy0, cx1, cy1, x, y));
    }

    fn close(&mut self) {
        self.commands.push(PathCommand::Close);
    }
}

/// Positions between pixels a glyph is drawn at, across and down. Both renderers put a glyph's origin on this grid,
/// so they fill its outline at the same fraction of a pixel and get the same coverage. Quarters across keep the
/// spacing of glyphs even; baselines on whole pixels keep the rows a hinted outline snaps to whole. egui places glyphs
/// the same way.
pub const GLYPH_STEPS: (u32, u32) = (4, 1);

/// Where a glyph whose origin falls at `(x, y)` is drawn: the nearest point of the `GLYPH_STEPS` grid, or with
/// `TextPosition::Whole` the nearest whole pixel.
pub fn glyph_origin(x: f32, y: f32, position: TextPosition) -> (f32, f32) {
    let snap = |value: f32, steps: u32| (value * steps as f32).round() / steps as f32;
    (snap(x, position.steps().min(GLYPH_STEPS.0)), snap(y, GLYPH_STEPS.1))
}

/// The outline of one glyph at `size` pixels per em, fitted to the pixel grid when `hinting` asks for it and slanted
/// after that by the face's slant.
pub fn glyph_path(face: &FontFace, glyph: u32, size: f32, hinting: TextHinting) -> Result<GlyphPath, OutlineError> {
    let font = FontRef::from_index(face.bytes(), face.index).map_err(|error| OutlineError::BadFont {
        face: face.id,
        index: face.index,
        reason: error.to_string(),
    })?;
    let outlines = font.outline_glyphs();
    if outlines.format().is_none() && has_pictures(&font) {
        // What a font of pictures only has no picture of is blank, such as its space.
        return Ok(GlyphPath::default());
    }
    let outline = outlines
        .get(GlyphId::new(glyph))
        .ok_or(OutlineError::NoGlyph { face: face.id, glyph })?;
    let draw_error = |error: skrifa::outline::DrawError| OutlineError::Draw {
        face: face.id,
        glyph,
        reason: error.to_string(),
    };
    let mut collector = Collector {
        commands: Vec::new(),
        slant: face.slant(),
    };
    let coords: Vec<NormalizedCoord> = face
        .coords()
        .iter()
        .map(|coord| NormalizedCoord::from_bits(*coord))
        .collect();
    let location = LocationRef::new(&coords);
    match hinting {
        TextHinting::Off => outline.draw(DrawSettings::unhinted(Size::new(size), location), &mut collector),
        TextHinting::Smooth => {
            let hinter = hinter(&font, face, size, location).map_err(draw_error)?;
            outline.draw(DrawSettings::hinted(&hinter, false), &mut collector)
        }
    }
    .map_err(draw_error)?;
    Ok(GlyphPath {
        commands: collector.commands,
    })
}

/// Anti-aliased hinting that keeps the advances, so a hinted glyph stands where layout put the unhinted one.
const SMOOTH: Target = Target::Smooth {
    mode: SmoothMode::Normal,
    symmetric_rendering: true,
    preserve_linear_metrics: true,
};

/// Hinting instances by face and size, shared by every renderer: making one analyses the whole font.
static HINTERS: LazyLock<Mutex<FxHashMap<(u64, u32, u32), Arc<HintingInstance>>>> = LazyLock::new(Mutex::default);
const KEPT_HINTERS: usize = 256;

fn hinter(
    font: &FontRef<'_>,
    face: &FontFace,
    size: f32,
    location: LocationRef<'_>,
) -> Result<Arc<HintingInstance>, skrifa::outline::DrawError> {
    let key = (face.id, face.index, size.to_bits());
    let mut kept = HINTERS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = kept.get(&key) {
        return Ok(Arc::clone(found));
    }
    let made = Arc::new(HintingInstance::new(
        &font.outline_glyphs(),
        Size::new(size),
        location,
        SMOOTH,
    )?);
    if kept.len() >= KEPT_HINTERS {
        kept.clear();
    }
    kept.insert(key, Arc::clone(&made));
    Ok(made)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct OutlineKey {
    face: u64,
    index: u32,
    glyph: u32,
    size_bits: u32,
    hinting: TextHinting,
}

/// Outlines are the expensive part of drawing text, so they are kept per face, glyph and size.
#[derive(Debug, Default)]
pub struct OutlineCache {
    paths: FxHashMap<OutlineKey, Arc<GlyphPath>>,
}

impl OutlineCache {
    pub fn get(
        &mut self,
        face: &FontFace,
        glyph: u32,
        size: f32,
        hinting: TextHinting,
    ) -> Result<Arc<GlyphPath>, OutlineError> {
        let key = OutlineKey {
            face: face.id,
            index: face.index,
            glyph,
            size_bits: size.to_bits(),
            hinting,
        };
        if let Some(path) = self.paths.get(&key) {
            return Ok(Arc::clone(path));
        }
        let path = Arc::new(glyph_path(face, glyph, size, hinting)?);
        self.paths.insert(key, Arc::clone(&path));
        Ok(path)
    }

    pub fn len(&self) -> usize {
        self.paths.len()
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }
}
