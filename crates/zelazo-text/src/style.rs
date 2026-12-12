use zelazo_theme::{FontFamily as ThemeFamily, TextAdvances, Typography};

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
}

impl StyleKey {
    pub(crate) fn of(typography: &Typography) -> Self {
        Self {
            family: match &typography.family {
                ThemeFamily::Sans => FamilyKey::Sans,
                ThemeFamily::Mono => FamilyKey::Mono,
                ThemeFamily::Named(name) => FamilyKey::Named(name.clone()),
            },
            size: typography.size.to_bits(),
            weight: typography.weight,
            line_height: typography.line_height.to_bits(),
            letter_spacing: typography.letter_spacing.to_bits(),
            italic: typography.italic,
            advances: typography.advances,
        }
    }
}
