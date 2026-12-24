use std::{
    borrow::Cow,
    sync::{Arc, LazyLock},
};

use parley::{
    Alignment, AlignmentOptions, BaseDirection, FontContext, FontFamily, FontStyle, FontWeight, Layout, LayoutContext,
    LineHeight, StyleProperty,
    fontique::{Blob, Collection, CollectionOptions, FontInfoOverride, SourceCache},
};
use zelazo_ir::{TextAlign, TextOverflow, TextPlacement, WritingDirection};
use zelazo_theme::{TextAdvances, Typography};

use crate::{
    cache::TextCache,
    carets::{CaretPlace, share},
    fonts::{EMBEDDED, family_css, map_generic_families},
    ink::GlyphBoxes,
    pixel::{break_lines, collect_pixel, content_widths},
    quick::Quick,
    shaped::{ContentWidths, ShapedText, collect},
    style::StyleKey,
};

/// Room that keeps a line exactly as wide as the limit out of the shared case, where the break is the breaker's call.
const FITS_SLACK: f32 = 0.01;

/// With whole-pixel advances a text measures to 1/64 px and layout snaps the edges of its box to whole pixels, so the
/// box it is painted in can be up to a pixel narrower than the width it asked for; that much more room keeps its lines.
pub(crate) const SNAPPED_ROOM: f32 = 1.0 - 1.0 / 64.0;

/// The longest text, in bytes, whose lines are collected as soon as its widths are asked for.
pub(crate) const SHAPED_AT_ONCE: usize = 256;

// A page of a thousand widgets needs a few entries per text every frame; a smaller limit wipes the cache each frame.
const CACHE_LIMIT: usize = 1 << 16;

/// Shared by every engine, so a font file has one identity per process and its bytes are never copied.
static BLOBS: LazyLock<Vec<Blob<u8>>> =
    LazyLock::new(|| EMBEDDED.iter().map(|font| Blob::new(Arc::new(font.bytes))).collect());

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum FontError {
    #[error("the data holds no font this engine can read")]
    NoFont,
}

/// Shapes text with the embedded fonts, the fonts an application added and, only when built with
/// `with_system_fonts`, the system's fonts as a fallback for characters the others lack. Tests and screenshots use
/// `new`, so their results are the same on every machine.
pub struct TextEngine {
    fonts: FontContext,
    /// Families added with `add_font`, tried after the theme's family and before the generic one.
    added: Vec<String>,
    /// The data of the added fonts, so an engine with system fonts can be made with the same ones.
    added_data: Vec<Blob<u8>>,
    system: bool,
    layouts: LayoutContext<()>,
    pub(crate) shaped: TextCache<(StyleKey, Option<u32>), Arc<ShapedText>>,
    widths: TextCache<StyleKey, ContentWidths>,
    pub(crate) carets: TextCache<(StyleKey, WritingDirection), Arc<[f32]>>,
    /// Where the carets of a wrapped text stand: by the style, the width, the alignment and the direction.
    pub(crate) places: TextCache<(StyleKey, u32, TextAlign, WritingDirection), Arc<[CaretPlace]>>,
    /// Texts moved to their place in a box: by the style, the box and the placement.
    placed: TextCache<(StyleKey, [u32; 3], u16), Arc<ShapedText>>,
    /// What is left of a text that ends in an ellipsis at a width.
    elided: TextCache<(StyleKey, u32, u16), Arc<str>>,
    /// Texts set right to left, by style and width.
    rtl: TextCache<(StyleKey, Option<u32>), Arc<ShapedText>>,
    /// The last text built: its widths, its lines without a limit and its lines at a width come from one shaping.
    last: Option<Built>,
    quick: Quick,
    pub(crate) glyph_boxes: GlyphBoxes,
}

pub(crate) struct Built {
    style: StyleKey,
    direction: WritingDirection,
    text: Box<str>,
    pub(crate) layout: Layout<()>,
    widths: ContentWidths,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    pub fn new() -> Self {
        Self::with_collection(
            Collection::new(CollectionOptions {
                shared: false,
                system_fonts: false,
            }),
            false,
        )
    }

    /// The system's fonts as a fallback for characters the bundled ones lack (CJK, symbols): what a window shows.
    /// The bundled fonts still win for every character they have, even over a system font of the same name.
    #[cfg(feature = "system-fonts")]
    pub fn with_system_fonts() -> Self {
        // The direct dependency on fontique is what loads fontconfig at run time instead of linking it.
        let collection = fontique::Collection::new(fontique::CollectionOptions {
            shared: false,
            system_fonts: true,
        });
        Self::with_collection(collection, true)
    }

    /// The same added fonts over the system's fonts.
    #[cfg(feature = "system-fonts")]
    pub fn with_system_fonts_like(&self) -> Self {
        let mut engine = Self::with_system_fonts();
        for blob in &self.added_data {
            let names = engine.fonts.collection.register_fonts(blob.clone(), None);
            for (family, _) in names {
                if let Some(name) = engine.fonts.collection.family_name(family) {
                    let name = name.to_owned();
                    if !engine.added.contains(&name) {
                        engine.added.push(name);
                    }
                }
            }
            engine.added_data.push(blob.clone());
        }
        engine
    }

    /// The bytes of every font added with `add_font`.
    pub fn added_fonts(&self) -> Vec<Vec<u8>> {
        self.added_data.iter().map(|blob| blob.data().to_vec()).collect()
    }

    /// Grows with every font added and with the system's fonts loaded: what was shaped before may shape to other
    /// glyphs after.
    pub fn fonts_revision(&self) -> usize {
        self.added_data.len() + usize::from(self.system)
    }

    /// Puts the system's fonts behind the bundled and added ones, as `with_system_fonts_like` makes them: for a window
    /// that loads them only once a text lacks a character, which saves a device whose texts never do the scan of
    /// every font installed. False when the engine has them already or is built without them.
    #[cfg_attr(
        not(feature = "system-fonts"),
        expect(
            clippy::unused_self,
            clippy::needless_pass_by_ref_mut,
            reason = "an engine built without the system's fonts never loads them"
        )
    )]
    pub fn load_system_fonts(&mut self) -> bool {
        #[cfg(feature = "system-fonts")]
        if !self.system {
            *self = self.with_system_fonts_like();
            return true;
        }
        false
    }

    pub fn uses_system_fonts(&self) -> bool {
        self.system
    }

    fn with_collection(collection: Collection, system: bool) -> Self {
        let mut fonts = FontContext {
            collection,
            source_cache: SourceCache::default(),
        };
        for (font, blob) in EMBEDDED.iter().zip(BLOBS.iter()) {
            let overrides = FontInfoOverride {
                family_name: Some(font.family),
                weight: Some(FontWeight::new(f32::from(font.weight))),
                ..FontInfoOverride::default()
            };
            fonts.collection.register_fonts(blob.clone(), Some(overrides));
        }
        map_generic_families(&mut fonts.collection);
        Self {
            fonts,
            added: Vec::new(),
            added_data: Vec::new(),
            system,
            layouts: LayoutContext::new(),
            shaped: TextCache::new(CACHE_LIMIT),
            widths: TextCache::new(CACHE_LIMIT),
            carets: TextCache::new(CACHE_LIMIT),
            places: TextCache::new(CACHE_LIMIT),
            placed: TextCache::new(CACHE_LIMIT),
            elided: TextCache::new(CACHE_LIMIT),
            rtl: TextCache::new(CACHE_LIMIT),
            last: None,
            quick: Quick::default(),
            glyph_boxes: GlyphBoxes::default(),
        }
    }

    /// Adds the fonts in `data` (a TTF, OTF or collection); their families are tried for characters the theme's family
    /// lacks, before anything else. Returns the family names added. Shaped text cached so far is dropped.
    pub fn add_font(&mut self, data: Vec<u8>) -> Result<Vec<String>, FontError> {
        let blob = Blob::new(Arc::new(data));
        let registered = self.fonts.collection.register_fonts(blob.clone(), None);
        let mut names = Vec::new();
        for (family, _) in registered {
            if let Some(name) = self.fonts.collection.family_name(family) {
                let name = name.to_owned();
                if !self.added.contains(&name) && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        if names.is_empty() {
            return Err(FontError::NoFont);
        }
        self.added.extend(names.iter().cloned());
        self.added_data.push(blob);
        self.shaped.clear();
        self.widths.clear();
        self.carets.clear();
        self.places.clear();
        self.placed.clear();
        self.elided.clear();
        self.rtl.clear();
        self.last = None;
        Ok(names)
    }

    pub fn family_names(&mut self) -> Vec<String> {
        self.fonts.collection.family_names().map(str::to_owned).collect()
    }

    /// Tells the caches a frame is over: what it shaped stays for the next one, and what no frame asked for since
    /// enough new texts came is let go (see `TextCache`).
    pub fn end_frame(&mut self) {
        self.shaped.end_frame();
        self.widths.end_frame();
        self.carets.end_frame();
        self.places.end_frame();
        self.placed.end_frame();
        self.elided.end_frame();
        self.rtl.end_frame();
    }

    /// How many shaped texts the cache holds.
    pub fn cached_shapes(&self) -> usize {
        self.shaped.len()
    }

    /// Shapes and wraps `text` at `max_width` (`None` means one line per paragraph).
    pub fn shape(&mut self, text: &str, typography: &Typography, max_width: Option<f32>) -> Arc<ShapedText> {
        let key = (StyleKey::of(typography), max_width.map(f32::to_bits));
        if let Some(found) = self.shaped.get(&key, text) {
            return found;
        }
        if let Some(joined) = self.shape_paragraphs(text, typography, max_width) {
            self.shaped.insert(key, text, Arc::clone(&joined));
            return joined;
        }
        let Some(width) = max_width else {
            return self.whole(text, &key.0, typography);
        };
        // A text that fits in the width breaks nowhere, so it is the very text shaped without a limit: share it.
        let fits = |widest: f32| widest + FITS_SLACK < width;
        let whole = match self.shaped.get(&(key.0.clone(), None), text) {
            Some(found) => fits(found.width).then_some(found),
            None => match self.quick(text, &key.0, typography) {
                Some((found, _)) => fits(found.width).then_some(found),
                None if fits(self.built(text, &key.0, typography).widths.max) => {
                    Some(self.whole(text, &key.0, typography))
                }
                None => None,
            },
        };
        if let Some(whole) = whole {
            self.shaped.insert_shared(key, text, Arc::clone(&whole));
            return whole;
        }
        if let Some(wrapped) = self.quick_wrapped(text, &key.0, width) {
            self.shaped.insert(key, text, Arc::clone(&wrapped));
            return wrapped;
        }
        let layout = &mut self.built(text, &key.0, typography).layout;
        let shaped = Arc::new(lines(layout, text, typography, max_width));
        self.shaped.insert(key, text, Arc::clone(&shaped));
        shaped
    }

    /// `text` as a text node paints it in a box `width` by `height`: wrapped at `wrap` (the width when `None`), or on
    /// one line that is cut by whoever paints it or ends in an ellipsis, each line aligned across the box and all of
    /// them down it. The default placement is `shape(text, typography, Some(width))` itself.
    pub fn shape_placed(
        &mut self,
        text: &str,
        typography: &Typography,
        (width, height, wrap): (f32, f32, Option<f32>),
        placement: TextPlacement,
    ) -> Arc<ShapedText> {
        let rtl = placement.direction == Some(WritingDirection::Rtl);
        let aligned = rtl || placement.align != TextAlign::Start || placement.vertical != TextAlign::Start;
        let wrap = wrap.unwrap_or(width);
        let key = (
            StyleKey::of(typography),
            [width, height, wrap].map(f32::to_bits),
            placement.bits(),
        );
        if aligned && let Some(found) = self.placed.get(&key, text) {
            return found;
        }
        let room = match typography.advances {
            TextAdvances::Fractional => wrap,
            TextAdvances::Pixel => wrap + SNAPPED_ROOM,
        };
        let cut = self.cut(text, typography, room, placement.overflow);
        // Only one that is aligned is looked for above: most lines are whole and are kept as they were shaped.
        if !aligned
            && cut.is_some()
            && let Some(found) = self.placed.get(&key, text)
        {
            return found;
        }
        let one_line = !matches!(placement.overflow, TextOverflow::Wrap | TextOverflow::EllipsisAfter(_));
        let shown = match &cut {
            Some(shown) => shown,
            None if one_line => first_line(text),
            None => text,
        };
        let room = (!one_line).then_some(room);
        let mut shaped = if rtl {
            self.shape_rtl(shown, typography, room)
        } else {
            self.shape(shown, typography, room)
        };
        if let Some(shown) = &cut {
            shaped = Arc::new(shaped.cut_from(text, shown));
        }
        if !aligned {
            if cut.is_some() {
                self.placed.insert(key, text, Arc::clone(&shaped));
            }
            return shaped;
        }
        // Right to left, a line starts at the right edge.
        let across_share = |align: TextAlign| if rtl { 1.0 - share(align) } else { share(align) };
        // Whole pixels, so glyphs stand on the pixel grid they were hinted and measured for.
        let down = ((height - shaped.height) * share(placement.vertical)).round();
        let across: Vec<f32> = shaped
            .lines
            .iter()
            .map(|line| ((width - line.width) * across_share(placement.align)).round())
            .collect();
        let mut moved = ShapedText::clone(&shaped);
        for (line, right) in moved.lines.iter_mut().zip(&across) {
            line.x += right;
            line.baseline += down;
        }
        for run in &mut moved.runs {
            let right = across.get(run.line).copied().unwrap_or(0.0);
            for glyph in &mut run.glyphs {
                glyph.x += right;
                glyph.y += down;
            }
        }
        let moved = Arc::new(moved);
        self.placed.insert(key, text, Arc::clone(&moved));
        moved
    }

    /// The size of the box a text node asks for: one line unless the text wraps.
    pub fn measure(
        &mut self,
        text: &str,
        typography: &Typography,
        width_limit: Option<f32>,
        overflow: TextOverflow,
    ) -> (f32, f32) {
        let shaped = match overflow {
            TextOverflow::Wrap => self.shape(text, typography, width_limit),
            TextOverflow::EllipsisAfter(lines) => {
                let shown = self.elide_lines(text, typography, width_limit, lines);
                self.shape(&shown, typography, width_limit)
            }
            TextOverflow::Clip | TextOverflow::Ellipsis | TextOverflow::EllipsisMiddle | TextOverflow::Visible => {
                self.shape(first_line(text), typography, None)
            }
        };
        let width = match (overflow, width_limit) {
            (TextOverflow::Wrap | TextOverflow::EllipsisAfter(_), _) | (_, None) => shaped.width,
            (_, Some(limit)) => shaped.width.min(limit),
        };
        (width, shaped.height)
    }

    /// The narrowest width that breaks at every opportunity and the widest that never breaks.
    pub fn content_widths(&mut self, text: &str, typography: &Typography) -> ContentWidths {
        let style = StyleKey::of(typography);
        if let Some(found) = self.widths.get(&style, text) {
            return found;
        }
        if let Some(widths) = self.widths_of_paragraphs(text, typography) {
            self.widths.insert(style, text, widths);
            return widths;
        }
        if let Some((_, widths)) = self.quick(text, &style, typography) {
            return widths;
        }
        let widths = self.built(text, &style, typography).widths;
        // Layout asks for the widths of every text of a box before it asks for the lines of any: a short text is
        // shaped whole while it is the one built, or each would be built again for its lines.
        if text.len() <= SHAPED_AT_ONCE && self.shaped.get(&(style.clone(), None), text).is_none() {
            self.whole(text, &style, typography);
        }
        widths
    }

    /// The layout of `text`, built now unless it is the one built last; building notes the content widths.
    pub(crate) fn built(&mut self, text: &str, style: &StyleKey, typography: &Typography) -> &mut Built {
        self.built_in(text, style, typography, WritingDirection::Ltr)
    }

    /// `built` for a text painted in an area of `direction`: from the right it is based right to left, else on its
    /// first letter.
    pub(crate) fn built_in(
        &mut self,
        text: &str,
        style: &StyleKey,
        typography: &Typography,
        direction: WritingDirection,
    ) -> &mut Built {
        let built = match self.last.take() {
            Some(last) if last.style == *style && last.direction == direction && *last.text == *text => last,
            _ => {
                let base = match direction {
                    WritingDirection::Ltr => BaseDirection::Auto,
                    WritingDirection::Rtl => BaseDirection::Rtl,
                };
                let mut layout = self.build_directed(text, typography, base);
                let widths = match typography.advances {
                    TextAdvances::Fractional => {
                        let measured = layout.calculate_content_widths();
                        ContentWidths {
                            min: measured.min,
                            max: measured.max,
                        }
                    }
                    TextAdvances::Pixel => content_widths(&mut layout, text, typography.letter_spacing),
                };
                self.widths.insert(style.clone(), text, widths);
                Built {
                    style: style.clone(),
                    direction,
                    text: text.into(),
                    layout,
                    widths,
                }
            }
        };
        self.last.insert(built)
    }

    pub(crate) fn build(&mut self, text: &str, typography: &Typography) -> Layout<()> {
        self.build_directed(text, typography, BaseDirection::Auto)
    }

    pub(crate) fn build_directed(&mut self, text: &str, typography: &Typography, base: BaseDirection) -> Layout<()> {
        // No font has a glyph for a tab: it is set as a space, which keeps every byte offset where it was.
        let spaced = text.contains('\t').then(|| text.replace('\t', " "));
        let text = spaced.as_deref().unwrap_or(text);
        let mut builder = self.layouts.ranged_builder(&mut self.fonts, text, 1.0, true);
        builder.set_base_direction(base);
        builder.push_default(StyleProperty::FontFamily(FontFamily::Source(Cow::Owned(family_css(
            &typography.family,
            &self.added,
        )))));
        builder.push_default(StyleProperty::FontSize(typography.size));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(f32::from(typography.weight))));
        builder.push_default(StyleProperty::LineHeight(LineHeight::Absolute(typography.line_height)));
        builder.push_default(StyleProperty::LetterSpacing(typography.letter_spacing));
        if typography.italic {
            builder.push_default(StyleProperty::FontStyle(FontStyle::Italic));
        }
        builder.build(text)
    }
}

#[path = "engine_elide.rs"]
mod elide;
#[path = "hidden.rs"]
mod hidden;
#[path = "engine_paragraphs.rs"]
mod paragraphs;
#[path = "engine_quick.rs"]
mod quick_path;
#[path = "engine_rtl.rs"]
mod rtl;

const ELLIPSIS: &str = "\u{2026}";

/// `layout` broken into lines at `max_width` and collected with the advances `typography` sets them at.
pub(crate) fn lines(
    layout: &mut Layout<()>,
    text: &str,
    typography: &Typography,
    max_width: Option<f32>,
) -> ShapedText {
    layout.set_alignment(Alignment::Left, AlignmentOptions::default());
    match typography.advances {
        TextAdvances::Fractional => layout.break_all_lines(max_width),
        TextAdvances::Pixel => break_lines(layout, text, typography.letter_spacing, max_width),
    }
    collected(layout, text, typography, max_width)
}

pub(crate) fn collected(
    layout: &Layout<()>,
    text: &str,
    typography: &Typography,
    max_width: Option<f32>,
) -> ShapedText {
    match typography.advances {
        TextAdvances::Fractional => collect(layout),
        TextAdvances::Pixel => collect_pixel(layout, text, typography.letter_spacing, max_width),
    }
}

fn first_line(text: &str) -> &str {
    text.split(['\n', '\r']).next().unwrap_or(text)
}
