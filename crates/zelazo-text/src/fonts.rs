use std::fmt::Write as _;

use parley::fontique::{Collection, GenericFamily};
use zelazo_theme::FontFamily as ThemeFamily;

pub const NOTO_SANS_REGULAR: &[u8] = include_bytes!("../fonts/NotoSans-Regular.ttf");
pub const NOTO_SANS_SEMIBOLD: &[u8] = include_bytes!("../fonts/NotoSans-SemiBold.ttf");
pub const JETBRAINS_MONO_REGULAR: &[u8] = include_bytes!("../fonts/JetBrainsMono-Regular.ttf");

pub const SANS_FAMILY: &str = "Noto Sans";
pub const MONO_FAMILY: &str = "JetBrains Mono";

pub struct EmbeddedFont {
    pub bytes: &'static [u8],
    pub family: &'static str,
    pub weight: u16,
}

/// The family and weight are stated here because the `SemiBold` file names itself "Noto Sans `SemiBold`", a family of its own.
pub const EMBEDDED: [EmbeddedFont; 3] = [
    EmbeddedFont {
        bytes: NOTO_SANS_REGULAR,
        family: SANS_FAMILY,
        weight: 400,
    },
    EmbeddedFont {
        bytes: NOTO_SANS_SEMIBOLD,
        family: SANS_FAMILY,
        weight: 600,
    },
    EmbeddedFont {
        bytes: JETBRAINS_MONO_REGULAR,
        family: MONO_FAMILY,
        weight: 400,
    },
];

/// The theme's family, then the added ones, then the embedded sans. Named, never `sans-serif`: with system fonts the
/// generic keyword expands to every sans font of the machine, and each text then copies that whole list.
pub(crate) fn family_css(family: &ThemeFamily, added: &[String]) -> String {
    let first = match family {
        ThemeFamily::Sans => SANS_FAMILY.to_owned(),
        ThemeFamily::Mono => MONO_FAMILY.to_owned(),
        ThemeFamily::Named(name) => name.replace('\'', ""),
    };
    let mut css = format!("'{first}'");
    for name in added {
        let _ = write!(css, ", '{}'", name.replace('\'', ""));
    }
    if first != SANS_FAMILY && !matches!(family, ThemeFamily::Mono) {
        let _ = write!(css, ", '{SANS_FAMILY}'");
    }
    css
}

pub(crate) fn map_generic_families(collection: &mut Collection) {
    let sans = collection.family_id(SANS_FAMILY);
    let mono = collection.family_id(MONO_FAMILY);
    for generic in [
        GenericFamily::SansSerif,
        GenericFamily::SystemUi,
        GenericFamily::UiSansSerif,
    ] {
        collection.set_generic_families(generic, sans.into_iter());
    }
    collection.set_generic_families(GenericFamily::Monospace, mono.into_iter());
    collection.set_generic_families(GenericFamily::UiMonospace, mono.into_iter());
}
