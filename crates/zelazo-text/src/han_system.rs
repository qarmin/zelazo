//! The system's font for the Han characters of a language.

use fontique::{Collection, FallbackKey, Script};

use crate::han::HanVariant;

const HAN: Script = Script::from_bytes(*b"Hani");
const HIRAGANA: Script = Script::from_bytes(*b"Hira");
const KATAKANA: Script = Script::from_bytes(*b"Kana");
const HANGUL: Script = Script::from_bytes(*b"Hang");
/// Scripts that stand beside Han characters. fontique asks the system for the fallback of a script with a language it
/// does not know for it each time, unless it has an answer without a language, so they are asked for once.
const NEIGHBOURS: [Script; 7] = [
    Script::from_bytes(*b"Latn"),
    Script::COMMON,
    Script::INHERITED,
    Script::from_bytes(*b"Bopo"),
    HIRAGANA,
    KATAKANA,
    HANGUL,
];

impl HanVariant {
    /// Makes the system's font of this variant the one for Han characters in every text, also for the CJK punctuation,
    /// which fontique takes from the font of Han characters without a language. `fonts` must not have shaped anything yet:
    /// what fontique found for no language once cannot be forgotten.
    pub(crate) fn prefer_in(self, fonts: &mut Collection) {
        let key = FallbackKey::new(HAN, self.language().as_ref());
        let families: Vec<_> = fonts.fallback_families(key).collect();
        for script in NEIGHBOURS {
            fonts.fallback_families(script).for_each(drop);
        }
        if families.is_empty() {
            return;
        }
        let own: &[Script] = match self {
            Self::Japanese => &[HAN, HIRAGANA, KATAKANA],
            Self::Korean => &[HAN, HANGUL],
            Self::Simplified | Self::Traditional | Self::HongKong => &[HAN],
        };
        for script in own {
            fonts.set_fallbacks(*script, families.iter().copied());
        }
    }
}
