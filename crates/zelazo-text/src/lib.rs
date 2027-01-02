mod base;
mod cache;
mod carets;
mod changed_rows;
mod colored;
mod decoration;
mod engine;
mod fonts;
mod han;
#[cfg(feature = "system-fonts")]
mod han_system;
mod ink;
mod measure;
mod outline;
mod pixel;
mod quick;
mod shaped;
mod style;

pub use base::base_direction;
pub use carets::{CaretPlace, SelectedSpan};
pub use colored::{GlyphPicture, LARGEST_PICTURE, PlacedBitmap, picture_box, picture_of};
pub use decoration::{DecorationBar, DecorationLine, PartBox, decoration_bars, part_bars};
pub use engine::{FontError, TextEngine};
pub use fonts::{
    EMBEDDED, EmbeddedFont, JETBRAINS_MONO_REGULAR, MONO_FAMILY, NOTO_SANS_REGULAR, NOTO_SANS_SEMIBOLD, SANS_FAMILY,
};
pub use han::HanVariant;
pub use measure::{SharedText, TextMeasure};
pub use outline::{GLYPH_STEPS, GlyphPath, OutlineError, PathCommand, glyph_origin, glyph_path};
pub use shaped::{ContentWidths, FontFace, GlyphInk, GlyphRun, PositionedGlyph, ShapedLine, ShapedText};
