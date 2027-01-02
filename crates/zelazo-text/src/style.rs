use std::hash::{Hash, Hasher};

use zelazo_theme::{FontFamily as ThemeFamily, FontFeature, TextAdvances, TypePart, Typography};

/// The family of a style as a key: only a named family owns a string.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FamilyKey {
    Sans,
    Mono,
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StyleKey {
    pub(crate) family: FamilyKey,
    pub(crate) size: u32,
    pub(crate) weight: u16,
    pub(crate) line_height: u32,
    pub(crate) letter_spacing: u32,
    pub(crate) italic: bool,
    pub(crate) advances: TextAdvances,
    pub(crate) features: Vec<FontFeature>,
    pub(crate) parts: Option<Box<[PartKey]>>,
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
    features: Vec<FontFeature>,
}

impl PartKey {
    /// Nothing is done for a text without parts, which nearly all are.
    #[inline]
    fn all_of(parts: &[TypePart]) -> Option<Box<[Self]>> {
        (!parts.is_empty()).then(|| parts.iter().map(Self::of).collect())
    }

    fn of(part: &TypePart) -> Self {
        Self {
            range: (part.start, part.end),
            family: FamilyKey::of(&part.family),
            size: part.size.to_bits(),
            weight: part.weight,
            line_height: part.line_height.to_bits(),
            italic: part.italic,
            features: part.features.clone(),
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

/// Every text of a frame is looked up by its style several times, so the numbers go into the hash as few words, and
/// features and parts, which few texts have, only when there are some.
impl Hash for StyleKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let pair = |high: u32, low: u32| (u64::from(high) << 32) | u64::from(low);
        state.write_u64(pair(self.size, self.line_height));
        state.write_u64(pair(
            self.letter_spacing,
            (u32::from(self.weight) << 1) | u32::from(self.italic),
        ));
        self.family.hash(state);
        self.advances.hash(state);
        if !self.features.is_empty() {
            self.features.hash(state);
        }
        if let Some(parts) = &self.parts {
            parts.hash(state);
        }
    }
}

impl StyleKey {
    #[inline]
    pub(crate) fn of(typography: &Typography) -> Self {
        Self {
            family: FamilyKey::of(&typography.family),
            size: typography.size.to_bits(),
            weight: typography.weight,
            line_height: typography.line_height.to_bits(),
            letter_spacing: typography.letter_spacing.to_bits(),
            italic: typography.italic,
            advances: typography.advances,
            features: typography.features.clone(),
            parts: PartKey::all_of(&typography.parts),
        }
    }
}
