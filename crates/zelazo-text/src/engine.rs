use std::{
    borrow::Cow,
    sync::{Arc, LazyLock},
};

use parley::{
    Alignment, AlignmentOptions, BaseDirection, FontContext, FontFamily, FontStyle, FontWeight, Layout, LayoutContext,
    LineHeight, OverflowWrap, StyleProperty,
    fontique::{Blob, Collection, CollectionOptions, FontInfoOverride, SourceCache},
};
use zelazo_ir::{TextAlign, TextOverflow, TextPlacement, WritingDirection};
use zelazo_theme::Typography;

use crate::{
    base::Base,
    cache::TextCache,
    carets::{CaretPlace, painted, share},
    fonts::{EMBEDDED, family_css, map_generic_families},
    ink::GlyphBoxes,
    pixel::{Spacing, break_lines, collect_pixel, content_widths},
    quick::Quick,
    shaped::{ContentWidths, ShapedText, collect},
    style::StyleKey,
};

/// Room that keeps a line exactly as wide as the limit out of the shared case, where the break is the breaker's call.
const FITS_SLACK: f32 = 0.01;

/// With whole-pixel advances a text measures to 1/64 px and layout snaps the edges of its box to whole pixels, so the
/// box it is painted in can be up to a pixel narrower than the width it asked for; that much more room keeps its lines.
const SNAPPED_ROOM: f32 = 1.0 - 1.0 / 64.0;

pub(crate) fn snapped_room(typography: &Typography) -> f32 {
    typography.advances.step().map_or(0.0, |step| step * SNAPPED_ROOM)
}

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
    widths: TextCache<(StyleKey, Base), ContentWidths>,
    pub(crate) carets: TextCache<(StyleKey, WritingDirection), Arc<[f32]>>,
    /// Where the carets of a wrapped text stand: by the style, the width, the alignment, the direction and the base.
    pub(crate) places: TextCache<(StyleKey, u32, TextAlign, WritingDirection, Base), Arc<[CaretPlace]>>,
    /// Texts moved to their place in a box: by the style, the box and the placement.
    placed: TextCache<(StyleKey, [u32; 3], u16), Arc<ShapedText>>,
    /// What is left of a text that ends in an ellipsis at a width, on a base.
    elided: TextCache<(StyleKey, u32, u16, Base), Arc<str>>,
    /// Texts set on another base than their own, by style, width and base.
    based: TextCache<(StyleKey, Option<u32>, Base), Arc<ShapedText>>,
    /// Texts at a width that breaks their words too.
    breaking: TextCache<(StyleKey, u32, Base), Arc<ShapedText>>,
    /// The last text built: its widths, its lines without a limit and its lines at a width come from one shaping.
    last: Option<Built>,
    quick: Quick,
    pub(crate) glyph_boxes: GlyphBoxes,
}

pub(crate) struct Built {
    style: StyleKey,
    base: Base,
    words: Words,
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
            based: TextCache::new(CACHE_LIMIT),
            breaking: TextCache::new(CACHE_LIMIT),
            last: None,
            quick: Quick::default(),
            glyph_boxes: GlyphBoxes::default(),
        }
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
        self.based.end_frame();
        self.breaking.end_frame();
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
        if let Some(joined) = self.shape_paragraphs(text, typography, max_width, Base::Own) {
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
        let room = wrap + snapped_room(typography);
        let cut = self.cut(
            text,
            typography,
            room,
            placement.overflow,
            placement.direction.unwrap_or_default(),
        );
        // Only one that is aligned is looked for above: most lines are whole and are kept as they were shaped.
        if !aligned
            && cut.is_some()
            && let Some(found) = self.placed.get(&key, text)
        {
            return found;
        }
        let one_line = !placement.overflow.wraps();
        let shown = match &cut {
            Some(shown) => shown,
            None if one_line => first_line(text),
            None => text,
        };
        let room = (!one_line).then_some(room);
        let mut shaped = if let (TextOverflow::BreakWords, Some(room)) = (placement.overflow, room) {
            let direction = placement.direction.unwrap_or_default();
            self.shape_breaking(shown, &painted(typography, direction), room, Base::in_area(direction))
        } else if rtl {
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

    /// The size of the box a text node painted in an area of `direction` asks for: one line unless the text wraps.
    pub fn measure(
        &mut self,
        text: &str,
        typography: &Typography,
        width_limit: Option<f32>,
        overflow: TextOverflow,
        direction: WritingDirection,
    ) -> (f32, f32) {
        let base = Base::in_area(direction);
        let painted = &*painted(typography, direction);
        let shaped = match overflow {
            TextOverflow::Wrap => self.shape_on(text, painted, width_limit, base),
            TextOverflow::BreakWords => match width_limit {
                Some(width) => self.shape_breaking(text, painted, width, base),
                None => self.shape_on(text, painted, None, base),
            },
            TextOverflow::EllipsisAfter(lines) => {
                let shown = self.elide_lines(text, typography, width_limit, lines, direction);
                self.shape_on(&shown, painted, width_limit, base)
            }
            TextOverflow::Clip | TextOverflow::Ellipsis | TextOverflow::EllipsisMiddle | TextOverflow::Visible => {
                self.shape_on(first_line(text), painted, None, base)
            }
        };
        let width = match width_limit {
            Some(limit) if !overflow.wraps() => shaped.width.min(limit),
            _ => shaped.width,
        };
        (width, shaped.height)
    }

    /// The narrowest width that breaks at every opportunity and the widest that never breaks, in an area of `direction`.
    pub fn content_widths(
        &mut self,
        text: &str,
        typography: &Typography,
        direction: WritingDirection,
    ) -> ContentWidths {
        self.content_widths_on(text, &painted(typography, direction), Base::in_area(direction))
    }

    /// The content widths of `text` set on `base`.
    fn content_widths_on(&mut self, text: &str, typography: &Typography, base: Base) -> ContentWidths {
        let base = base.needed_by(text);
        let key = (StyleKey::of(typography), base);
        if let Some(found) = self.widths.get(&key, text) {
            return found;
        }
        if let Some(widths) = self.widths_of_paragraphs(text, typography, base) {
            self.widths.insert(key, text, widths);
            return widths;
        }
        let style = key.0;
        if base != Base::Own {
            return self.built_on(text, &style, typography, base).widths;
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
        self.built_on(text, style, typography, Base::Own)
    }

    /// `built` for a text set on `base`.
    pub(crate) fn built_on(&mut self, text: &str, style: &StyleKey, typography: &Typography, base: Base) -> &mut Built {
        self.built_with(text, style, typography, (base, Words::Whole))
    }

    pub(crate) fn built_with(
        &mut self,
        text: &str,
        style: &StyleKey,
        typography: &Typography,
        (base, words): (Base, Words),
    ) -> &mut Built {
        let base = base.needed_by(text);
        let built = match self.last.take() {
            Some(last) if last.style == *style && last.base == base && last.words == words && *last.text == *text => {
                last
            }
            _ => {
                let mut layout = self.build_directed(text, typography, base.into(), words);
                let widths = match Spacing::of(typography) {
                    None => {
                        let measured = layout.calculate_content_widths();
                        ContentWidths {
                            min: measured.min,
                            max: measured.max,
                        }
                    }
                    Some(spacing) => content_widths(&mut layout, text, spacing),
                };
                self.widths.insert((style.clone(), base), text, widths);
                Built {
                    style: style.clone(),
                    base,
                    words,
                    text: text.into(),
                    layout,
                    widths,
                }
            }
        };
        self.last.insert(built)
    }

    pub(crate) fn build(&mut self, text: &str, typography: &Typography) -> Layout<()> {
        self.build_directed(text, typography, BaseDirection::Auto, Words::Whole)
    }

    pub(crate) fn build_directed(
        &mut self,
        text: &str,
        typography: &Typography,
        base: BaseDirection,
        words: Words,
    ) -> Layout<()> {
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
        // `pixel::break_lines` breaks the words of the other texts itself, out of pieces parley must not break.
        if words == Words::Broken && Spacing::of(typography).is_none() {
            builder.push_default(StyleProperty::OverflowWrap(OverflowWrap::BreakWord));
        }
        if typography.italic {
            builder.push_default(StyleProperty::FontStyle(FontStyle::Italic));
        }
        builder.build(text)
    }
}

#[path = "engine_fonts.rs"]
mod added_fonts;
#[path = "engine_elide.rs"]
mod elide;
#[path = "hidden.rs"]
mod hidden;
#[path = "engine_paragraphs.rs"]
mod paragraphs;
pub(crate) use paragraphs::{paragraphs, splits};
#[path = "engine_quick.rs"]
mod quick_path;
#[path = "engine_rtl.rs"]
mod rtl;
#[path = "engine_words.rs"]
mod words;
pub(crate) use words::Words;

const ELLIPSIS: &str = "\u{2026}";

/// `layout` broken into lines at `max_width` and collected with the advances `typography` sets them at.
pub(crate) fn lines(
    layout: &mut Layout<()>,
    text: &str,
    typography: &Typography,
    max_width: Option<f32>,
) -> ShapedText {
    lines_with(layout, text, typography, max_width, Words::Whole)
}

/// `lines` of a `layout` built for `words`.
fn lines_with(
    layout: &mut Layout<()>,
    text: &str,
    typography: &Typography,
    max_width: Option<f32>,
    words: Words,
) -> ShapedText {
    layout.set_alignment(Alignment::Left, AlignmentOptions::default());
    match Spacing::of(typography) {
        None => layout.break_all_lines(max_width),
        Some(spacing) => break_lines(layout, text, spacing, max_width, words),
    }
    collected(layout, text, typography, max_width)
}

pub(crate) fn collected(
    layout: &Layout<()>,
    text: &str,
    typography: &Typography,
    max_width: Option<f32>,
) -> ShapedText {
    match Spacing::of(typography) {
        None => collect(layout),
        Some(spacing) => collect_pixel(layout, text, spacing, max_width),
    }
}

fn first_line(text: &str) -> &str {
    text.split(['\n', '\r']).next().unwrap_or(text)
}
