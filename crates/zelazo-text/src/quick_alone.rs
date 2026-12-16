//! Whether a font shapes the text on either side of a character independently: no lookup of its GSUB or GPOS starts
//! at the character, takes it into a ligature or a context, or skips it. Then a text is the pieces it is made of,
//! each ending at such a character (a space, a digit), shaped alone and joined glyph for glyph. Formats the check
//! does not read count as reaching the character.

use skrifa::{
    MetadataProvider,
    raw::{
        FontRef, ReadError, TableProvider,
        tables::{
            gpos::{
                CursivePos, MarkBasePos, MarkLigPos, MarkMarkPos, PairPos, PositionChainContext,
                PositionSequenceContext, PositionSubtables, SinglePos,
            },
            gsub::{
                AlternateSubst, LigatureSubst, MultipleSubst, ReverseChainSingleSubst, SingleSubst,
                SubstitutionSubtables,
            },
            layout::{ChainedSequenceContext, ClassDef, CoverageTable, LookupFlag, SequenceContext},
        },
        types::{BigEndian, GlyphId, GlyphId16, Tag},
    },
};

/// GDEF glyph classes a lookup may skip over.
const LIGATURE_CLASS: u32 = 2;
const MARK_CLASS: u32 = 3;

pub(super) fn shapes_alone(font: &FontRef, ch: char) -> bool {
    let Some(glyph) = font.charmap().map(ch) else {
        return false;
    };
    let legacy = [b"kern", b"kerx", b"morx", b"mort", b"trak"];
    if legacy.iter().any(|tag| font.table_data(Tag::new(tag)).is_some()) {
        return false;
    }
    let skippable = match font.gdef().ok().and_then(|gdef| gdef.glyph_class_def()) {
        None => false,
        Some(Ok(classes)) => matches!(classes.get(glyph), LIGATURE_CLASS | MARK_CLASS),
        Some(Err(_)) => true,
    };
    !skippable && inert_in_gsub(font, glyph).unwrap_or(false) && inert_in_gpos(font, glyph).unwrap_or(false)
}

fn inert_in_gsub(font: &FontRef, glyph: GlyphId) -> Result<bool, ReadError> {
    let Ok(gsub) = font.gsub() else {
        return Ok(true);
    };
    let lookups = gsub.lookup_list()?.lookups();
    for index in 0..lookups.len() {
        let lookup = lookups.get(index)?;
        if lookup.lookup_flag().contains(LookupFlag::IGNORE_BASE_GLYPHS)
            || !inert_substitution(lookup.subtables()?, glyph)?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn inert_in_gpos(font: &FontRef, glyph: GlyphId) -> Result<bool, ReadError> {
    let Ok(gpos) = font.gpos() else {
        return Ok(true);
    };
    let lookups = gpos.lookup_list()?.lookups();
    for index in 0..lookups.len() {
        let lookup = lookups.get(index)?;
        if lookup.lookup_flag().contains(LookupFlag::IGNORE_BASE_GLYPHS) || !inert_position(lookup.subtables()?, glyph)?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn misses(coverage: Result<CoverageTable, ReadError>, glyph: GlyphId) -> Result<bool, ReadError> {
    Ok(coverage?.get(glyph).is_none())
}

/// Whether `inert` holds for every item, the first error ending the walk.
fn all<T>(
    items: impl IntoIterator<Item = Result<T, ReadError>>,
    inert: impl Fn(T) -> Result<bool, ReadError>,
) -> Result<bool, ReadError> {
    for item in items {
        if !inert(item?)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn inert_substitution(subtables: SubstitutionSubtables, glyph: GlyphId) -> Result<bool, ReadError> {
    match subtables {
        SubstitutionSubtables::Single(tables) => all(tables.iter(), |table| match table {
            SingleSubst::Format1(table) => misses(table.coverage(), glyph),
            SingleSubst::Format2(table) => misses(table.coverage(), glyph),
            _ => Ok(false),
        }),
        SubstitutionSubtables::Multiple(tables) => all(tables.iter(), |table| match table {
            MultipleSubst::Format1(table) => misses(table.coverage(), glyph),
            MultipleSubst::Format2(_) => Ok(false),
        }),
        SubstitutionSubtables::Alternate(tables) => all(tables.iter(), |table| match table {
            AlternateSubst::Format1(table) => misses(table.coverage(), glyph),
            AlternateSubst::Format2(_) => Ok(false),
        }),
        SubstitutionSubtables::Ligature(tables) => all(tables.iter(), |table| match table {
            LigatureSubst::Format1(table) => Ok(misses(table.coverage(), glyph)?
                && all(table.ligature_sets().iter(), |set| {
                    all(set.ligatures().iter(), |ligature| {
                        Ok(lacks(ligature.component_glyph_ids(), glyph))
                    })
                })?),
            LigatureSubst::Format2(_) => Ok(false),
        }),
        SubstitutionSubtables::Contextual(tables) => all(tables.iter(), |table| inert_context(&table, glyph)),
        SubstitutionSubtables::ChainContextual(tables) => all(tables.iter(), |table| inert_chain(&table, glyph)),
        SubstitutionSubtables::Reverse(tables) => all(tables.iter(), |table| match table {
            ReverseChainSingleSubst::Format1(table) => Ok(misses(table.coverage(), glyph)?
                && all(table.backtrack_coverages().iter(), |coverage| {
                    misses(Ok(coverage), glyph)
                })?
                && all(table.lookahead_coverages().iter(), |coverage| {
                    misses(Ok(coverage), glyph)
                })?),
            ReverseChainSingleSubst::Format2(_) => Ok(false),
        }),
        SubstitutionSubtables::EmptyExtension => Ok(true),
    }
}

fn inert_position(subtables: PositionSubtables, glyph: GlyphId) -> Result<bool, ReadError> {
    match subtables {
        PositionSubtables::Single(tables) => all(tables.iter(), |table| match table {
            SinglePos::Format1(table) => misses(table.coverage(), glyph),
            SinglePos::Format2(table) => misses(table.coverage(), glyph),
            _ => Ok(false),
        }),
        PositionSubtables::Pair(tables) => all(tables.iter(), |table| match table {
            PairPos::Format1(table) => misses(table.coverage(), glyph),
            PairPos::Format2(table) => misses(table.coverage(), glyph),
            _ => Ok(false),
        }),
        PositionSubtables::Cursive(tables) => all(tables.iter(), |table| match table {
            CursivePos::Format1(table) => misses(table.coverage(), glyph),
            CursivePos::Format2(_) => Ok(false),
        }),
        PositionSubtables::MarkToBase(tables) => all(tables.iter(), |table| match table {
            MarkBasePos::Format1(table) => {
                Ok(misses(table.mark_coverage(), glyph)? && misses(table.base_coverage(), glyph)?)
            }
            MarkBasePos::Format2(_) => Ok(false),
        }),
        PositionSubtables::MarkToLig(tables) => all(tables.iter(), |table| match table {
            MarkLigPos::Format1(table) => {
                Ok(misses(table.mark_coverage(), glyph)? && misses(table.ligature_coverage(), glyph)?)
            }
            MarkLigPos::Format2(_) => Ok(false),
        }),
        PositionSubtables::MarkToMark(tables) => all(tables.iter(), |table| match table {
            MarkMarkPos::Format1(table) => {
                Ok(misses(table.mark1_coverage(), glyph)? && misses(table.mark2_coverage(), glyph)?)
            }
            MarkMarkPos::Format2(_) => Ok(false),
        }),
        PositionSubtables::Contextual(tables) => all(tables.iter(), |table: PositionSequenceContext| {
            inert_context(&table, glyph)
        }),
        PositionSubtables::ChainContextual(tables) => {
            all(tables.iter(), |table: PositionChainContext| inert_chain(&table, glyph))
        }
        PositionSubtables::EmptyExtension => Ok(true),
    }
}

fn lacks(glyphs: &[BigEndian<GlyphId16>], glyph: GlyphId) -> bool {
    glyphs.iter().all(|each| GlyphId::from(each.get()) != glyph)
}

fn lacks_class(classes: &[BigEndian<u16>], class: u32) -> bool {
    classes.iter().all(|each| u32::from(each.get()) != class)
}

/// The rules of a context, after its first glyph, never take in the glyph.
fn inert_context(context: &SequenceContext, glyph: GlyphId) -> Result<bool, ReadError> {
    match context {
        SequenceContext::Format1(table) => Ok(misses(table.coverage(), glyph)?
            && all(table.seq_rule_sets().iter().flatten(), |set| {
                all(set.seq_rules().iter(), |rule| Ok(lacks(rule.input_sequence(), glyph)))
            })?),
        SequenceContext::Format2(table) => {
            let class = class_of(table.class_def(), glyph)?;
            Ok(misses(table.coverage(), glyph)?
                && all(table.class_seq_rule_sets().iter().flatten(), |set| {
                    all(set.class_seq_rules().iter(), |rule| {
                        Ok(lacks_class(rule.input_sequence(), class))
                    })
                })?)
        }
        SequenceContext::Format3(table) => all(table.coverages().iter(), |coverage| misses(Ok(coverage), glyph)),
        _ => Ok(false),
    }
}

fn inert_chain(context: &ChainedSequenceContext, glyph: GlyphId) -> Result<bool, ReadError> {
    match context {
        ChainedSequenceContext::Format1(table) => Ok(misses(table.coverage(), glyph)?
            && all(table.chained_seq_rule_sets().iter().flatten(), |set| {
                all(set.chained_seq_rules().iter(), |rule| {
                    let sequences = [
                        rule.backtrack_sequence(),
                        rule.input_sequence(),
                        rule.lookahead_sequence(),
                    ];
                    Ok(sequences.iter().all(|sequence| lacks(sequence, glyph)))
                })
            })?),
        ChainedSequenceContext::Format2(table) => {
            let classes = [
                class_of(table.backtrack_class_def(), glyph)?,
                class_of(table.input_class_def(), glyph)?,
                class_of(table.lookahead_class_def(), glyph)?,
            ];
            Ok(misses(table.coverage(), glyph)?
                && all(table.chained_class_seq_rule_sets().iter().flatten(), |set| {
                    all(set.chained_class_seq_rules().iter(), |rule| {
                        let sequences = [
                            rule.backtrack_sequence(),
                            rule.input_sequence(),
                            rule.lookahead_sequence(),
                        ];
                        Ok(sequences
                            .iter()
                            .zip(classes)
                            .all(|(sequence, class)| lacks_class(sequence, class)))
                    })
                })?)
        }
        #[expect(
            clippy::redundant_closure_for_method_calls,
            reason = "skrifa does not re-export ArrayOfOffsets"
        )]
        ChainedSequenceContext::Format3(table) => {
            let coverages = [
                table.backtrack_coverages(),
                table.input_coverages(),
                table.lookahead_coverages(),
            ];
            all(coverages.iter().flat_map(|array| array.iter()), |coverage| {
                misses(Ok(coverage), glyph)
            })
        }
        _ => Ok(false),
    }
}

fn class_of(classes: Result<ClassDef, ReadError>, glyph: GlyphId) -> Result<u32, ReadError> {
    Ok(classes?.get(glyph))
}
