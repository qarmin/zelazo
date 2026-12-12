//! harfrust's glyphs of a plain text. A text is put together from pieces that end at a space or a digit, each shaped
//! alone and kept for the next texts: a page of labels repeats most of its words and all of its digits from frame to
//! frame. The joined glyphs are the ones of the whole text shaped at once when no lookup of the font reaches the
//! characters the pieces end at (`alone::shapes_alone`), or else when harfrust marks neither end of a piece
//! `UNSAFE_TO_CONCAT`.

use std::sync::Arc;

use harfrust::{Buffer, BufferFlags, ClusterLevel, ShapeOptions, ShaperFont};
use rustc_hash::FxHashMap;

use super::Face;
use crate::style::StyleKey;

/// Words kept per plan before the older half is dropped.
const WORDS: usize = 2048;

/// What `shape` and `wrap` read of a glyph harfrust placed, in font units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Glyph {
    pub id: u32,
    /// The byte in the text where its cluster starts.
    pub cluster: u32,
    pub x_advance: i32,
    pub x_offset: i32,
    pub y_offset: i32,
}

/// The characters of a face that no lookup reaches.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Alone {
    pub space: bool,
    pub digits: bool,
}

impl Alone {
    /// Pieces end at every space, joined by harfrust's flags when the space is not alone, and at digits that are.
    fn cuts_after(self, byte: u8) -> bool {
        byte == b' ' || (self.digits && byte.is_ascii_digit())
    }
}

/// The pieces of one plan, shaped; `None` for a piece that cannot be joined to its neighbours.
#[derive(Default)]
struct Generations {
    now: FxHashMap<String, Option<Arc<[Glyph]>>>,
    before: FxHashMap<String, Option<Arc<[Glyph]>>>,
    /// The joinable glyphs of each digit on its own, out of the maps: a number is a piece per digit.
    digits: [Option<Arc<[Glyph]>>; 10],
}

/// The words of a face's texts, by the plan a whole text takes: Latin for one with a letter, common otherwise.
#[derive(Default)]
pub(super) struct Words {
    latin: Generations,
    common: Generations,
}

#[cfg(test)]
impl Words {
    pub(super) fn joinable(&self) -> usize {
        let kept = [&self.latin, &self.common]
            .into_iter()
            .flat_map(|plan| plan.now.values().chain(plan.before.values()));
        let digits = [&self.latin, &self.common].into_iter().flat_map(|plan| &plan.digits);
        kept.filter(|shaped| shaped.is_some()).count() + digits.filter(|shaped| shaped.is_some()).count()
    }

    pub(super) fn holds(&self, piece: &str) -> bool {
        [&self.latin, &self.common].iter().any(|plan| {
            plan.now
                .get(piece)
                .or_else(|| plan.before.get(piece))
                .is_some_and(Option::is_some)
        }) || [&self.latin, &self.common].iter().any(|plan| {
            piece
                .parse::<usize>()
                .is_ok_and(|digit| plan.digits.get(digit).is_some_and(Option::is_some))
        })
    }
}

/// harfrust's buffer and the glyphs of the text shaped last: a long text is measured and then broken into lines, and
/// shaping it is most of either.
#[derive(Default)]
pub(super) struct Shaper {
    buffer: Buffer,
    glyphs: Vec<Glyph>,
    holds: Option<StyleKey>,
    text: String,
}

impl Shaper {
    /// The glyphs of `text` in `face`, shaped again unless they are the ones of `style` held already; `None` keeps
    /// nothing, for a face not yet kept under its style.
    pub(super) fn glyphs(&mut self, face: &mut Face, style: Option<&StyleKey>, text: &str) -> Option<&[Glyph]> {
        let held = style.is_some() && self.holds.as_ref() == style && self.text == text;
        if !held {
            self.holds = None;
            self.shape(face, text)?;
            if let Some(style) = style {
                self.holds = Some(style.clone());
                self.text.clear();
                self.text.push_str(text);
            }
        }
        Some(&self.glyphs)
    }

    fn shape(&mut self, face: &mut Face, text: &str) -> Option<()> {
        let latin = text.chars().any(char::is_alphabetic);
        self.glyphs.clear();
        let cuts = |byte: &u8| face.alone.cuts_after(*byte);
        let pieces = text
            .as_bytes()
            .split_last()
            .is_some_and(|(_, head)| head.iter().any(cuts));
        if pieces && self.join_pieces(face, text, latin).is_some() {
            return Some(());
        }
        self.glyphs.clear();
        run_shaper(face, &mut self.buffer, text, latin, false)?;
        self.glyphs.extend(read(&self.buffer));
        Some(())
    }

    fn join_pieces(&mut self, face: &mut Face, text: &str, latin: bool) -> Option<()> {
        let mut start = 0_u32;
        let mut rest = text;
        while !rest.is_empty() {
            let end = (rest.bytes().position(|byte| face.alone.cuts_after(byte))).map_or(rest.len(), |at| at + 1);
            let (piece, tail) = rest.split_at(end);
            rest = tail;
            let glyphs = kept(face, &mut self.buffer, piece, latin)?;
            self.glyphs.extend(glyphs.iter().map(|glyph| Glyph {
                cluster: glyph.cluster + start,
                ..*glyph
            }));
            start += u32::try_from(piece.len()).ok()?;
        }
        Some(())
    }
}

/// The glyphs of `piece` kept from an earlier text, or shaped now and kept.
fn kept(face: &mut Face, buffer: &mut Buffer, piece: &str, latin: bool) -> Option<Arc<[Glyph]>> {
    if let &[digit @ b'0'..=b'9'] = piece.as_bytes() {
        let slot = usize::from(digit - b'0');
        if let Some(Some(glyphs)) = face.words.plan(latin).digits.get(slot) {
            return Some(Arc::clone(glyphs));
        }
        let glyphs = shape_word(face, buffer, piece, latin)?;
        *face.words.plan(latin).digits.get_mut(slot)? = Some(Arc::clone(&glyphs));
        return Some(glyphs);
    }
    if let Some(glyphs) = face.words.plan(latin).now.get(piece) {
        return glyphs.clone();
    }
    let shaped = match face.words.plan(latin).before.remove(piece) {
        Some(glyphs) => glyphs,
        None => shape_word(face, buffer, piece, latin),
    };
    face.words.plan(latin).keep(piece, shaped)
}

impl Words {
    fn plan(&mut self, latin: bool) -> &mut Generations {
        if latin { &mut self.latin } else { &mut self.common }
    }
}

impl Generations {
    fn keep(&mut self, word: &str, shaped: Option<Arc<[Glyph]>>) -> Option<Arc<[Glyph]>> {
        if self.now.len() >= WORDS {
            self.before = std::mem::take(&mut self.now);
        }
        self.now.insert(word.to_owned(), shaped.clone());
        shaped
    }
}

/// The glyphs of `word` on its own, when both its ends can be joined to other text.
fn shape_word(face: &Face, buffer: &mut Buffer, word: &str, latin: bool) -> Option<Arc<[Glyph]>> {
    let flagged = !face.alone.space;
    run_shaper(face, buffer, word, latin, flagged)?;
    let infos = buffer.glyph_infos();
    let (first, last) = (infos.first()?.cluster, infos.last()?.cluster);
    let at_end = |info: &&harfrust::GlyphInfo| info.cluster == first || info.cluster == last;
    let joins = !flagged || !infos.iter().filter(at_end).any(harfrust::GlyphInfo::unsafe_to_concat);
    joins.then(|| read(buffer).collect())
}

fn read(buffer: &Buffer) -> impl Iterator<Item = Glyph> + '_ {
    buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, position)| Glyph {
            id: info.glyph_id,
            cluster: info.cluster,
            x_advance: position.x_advance,
            x_offset: position.x_offset,
            y_offset: position.y_offset,
        })
}

fn run_shaper(face: &Face, buffer: &mut Buffer, text: &str, latin: bool, flagged: bool) -> Option<()> {
    let plan = if latin { &face.latin } else { &face.common };
    buffer.clear();
    buffer.set_cluster_level(ClusterLevel::MonotoneCharacters);
    buffer.set_flags(if flagged {
        BufferFlags::PRODUCE_UNSAFE_TO_CONCAT
    } else {
        BufferFlags::empty()
    });
    for (index, ch) in text.char_indices() {
        buffer.push(u32::from(ch), u32::try_from(index).ok()?);
    }
    buffer.set_direction(plan.direction());
    buffer.set_script(plan.script());
    let options = ShapeOptions::new()
        .plan(Some(plan))
        .features(&[])
        .point_size(Some(face.size));
    harfrust::shape(&ShaperFont::new(&face.font), buffer, options).ok()?;
    // parley would take a character the font lacks from another font.
    buffer.glyph_infos().iter().all(|info| info.glyph_id != 0).then_some(())
}
