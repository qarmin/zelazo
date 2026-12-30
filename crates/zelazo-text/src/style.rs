use zelazo_theme::{FontFamily as ThemeFamily, TextAdvances, TypePart, Typography};

/// The family of a style as a key: only a named family owns a string.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FamilyKey {
    Sans,
    Mono,
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct StyleKey {
    pub(crate) family: FamilyKey,
    pub(crate) size: u32,
    pub(crate) weight: u16,
    pub(crate) line_height: u32,
    pub(crate) letter_spacing: u32,
    pub(crate) italic: bool,
    pub(crate) advances: TextAdvances,
    pub(crate) parts: Box<[PartKey]>,
}

/// A part of a text with a face or a size of its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PartKey {
    range: (u32, u32),
    family: FamilyKey,
    size: u32,
    weight: u16,
    line_height: u32,
    italic: bool,
}

impl PartKey {
    fn of(part: &TypePart) -> Self {
        Self {
            range: (part.start, part.end),
            family: FamilyKey::of(&part.family),
            size: part.size.to_bits(),
            weight: part.weight,
            line_height: part.line_height.to_bits(),
            italic: part.italic,
        }
    }
}

impl FamilyKey {
    fn of(family: &ThemeFamily) -> Self {
        match family {
            ThemeFamily::Sans => Self::Sans,
            ThemeFamily::Mono => Self::Mono,
            ThemeFamily::Named(name) => Self::Named(name.clone()),
        }
    }
}

impl StyleKey {
    pub(crate) fn of(typography: &Typography) -> Self {
        Self {
            family: FamilyKey::of(&typography.family),
            size: typography.size.to_bits(),
            weight: typography.weight,
            line_height: typography.line_height.to_bits(),
            letter_spacing: typography.letter_spacing.to_bits(),
            italic: typography.italic,
            advances: typography.advances,
            parts: typography.parts.iter().map(PartKey::of).collect(),
        }
    }
}
