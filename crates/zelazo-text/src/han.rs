//! The shapes of Han characters by language: one code point is drawn differently in Chinese, Japanese and Korean, and
//! the fonts of these languages are separate families (`Noto Sans CJK SC`, `JP`) or hold every shape and choose by
//! the language of the text (`locl`).

use parley::fontique::Language;

/// Whose shapes the Han characters of a text take (see `TextEngine::set_language`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HanVariant {
    Simplified,
    Traditional,
    HongKong,
    Japanese,
    Korean,
}

impl HanVariant {
    /// By a BCP 47 tag (`zh-TW`, `zh-Hans`, `ja`; `_` separates too); `None` for a language not written with Han characters.
    pub fn of_language(tag: &str) -> Option<Self> {
        let mut subtags = tag.split(['-', '_']).map(str::to_ascii_lowercase);
        match subtags.next()?.as_str() {
            "ja" => Some(Self::Japanese),
            "ko" => Some(Self::Korean),
            "yue" => Some(Self::of_chinese(subtags).unwrap_or(Self::HongKong)),
            "zh" => Some(Self::of_chinese(subtags).unwrap_or(Self::Simplified)),
            _ => None,
        }
    }

    /// The script says more than the region: `zh-Hans-HK` is simplified.
    fn of_chinese(subtags: impl Iterator<Item = String>) -> Option<Self> {
        let mut found = None;
        for subtag in subtags {
            match subtag.as_str() {
                "hans" => return Some(Self::Simplified),
                "hant" => found = Some(Self::Traditional),
                "hk" | "mo" => return Some(Self::HongKong),
                "tw" => return Some(Self::Traditional),
                "cn" | "sg" | "my" if found.is_none() => return Some(Self::Simplified),
                _ => {}
            }
        }
        found
    }

    /// By the word that tells the families of one design apart: `Noto Sans CJK JP`, `Source Han Serif TC`, `PingFang HK`.
    fn of_family(name: &str) -> Option<Self> {
        name.split(' ').skip(1).find_map(|word| match word {
            "SC" | "CN" => Some(Self::Simplified),
            "TC" | "TW" => Some(Self::Traditional),
            "HK" | "HC" => Some(Self::HongKong),
            "JP" => Some(Self::Japanese),
            "KR" | "K" => Some(Self::Korean),
            _ => None,
        })
    }

    /// How far the shapes of `other` are from these: 0 for the same, then the other traditional ones.
    fn distance(self, other: Self) -> u8 {
        match (self, other) {
            _ if self == other => 0,
            (Self::Traditional, Self::HongKong) | (Self::HongKong, Self::Traditional) => 1,
            _ => 2,
        }
    }

    pub(crate) fn language(self) -> Option<Language> {
        let tag = match self {
            Self::Simplified => "zh-CN",
            Self::Traditional => "zh-TW",
            Self::HongKong => "zh-HK",
            Self::Japanese => "ja",
            Self::Korean => "ko",
        };
        Language::parse(tag).ok()
    }

    /// `families` with the regional ones in the order of this variant, in the places regional ones had; the others stay
    /// where they were.
    pub(crate) fn order(self, families: &mut [String]) {
        let (places, mut regional): (Vec<usize>, Vec<(u8, String)>) = families
            .iter()
            .enumerate()
            .filter_map(|(at, name)| Some((at, (self.distance(Self::of_family(name)?), name.clone()))))
            .unzip();
        regional.sort_by_key(|(distance, _)| *distance);
        for (place, (_, name)) in places.into_iter().zip(regional) {
            if let Some(family) = families.get_mut(place) {
                *family = name;
            }
        }
    }
}

/// Whether `text` has a character that looks different from language to language: an ideograph or the punctuation beside it.
pub(crate) fn has_han(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(ch,
            '\u{2e80}'..='\u{303f}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}'
            | '\u{20000}'..='\u{3ffff}')
    })
}

#[cfg(test)]
mod tests {
    use parley::fontique::{FallbackKey, Script};

    use super::*;

    #[test]
    fn a_language_tag_says_whose_shapes() {
        let of = HanVariant::of_language;
        for (tag, variant) in [
            ("zh", HanVariant::Simplified),
            ("zh-CN", HanVariant::Simplified),
            ("zh-Hans-HK", HanVariant::Simplified),
            ("zh_TW", HanVariant::Traditional),
            ("zh-Hant", HanVariant::Traditional),
            ("zh-Hant-HK", HanVariant::HongKong),
            ("yue", HanVariant::HongKong),
            ("ja-JP", HanVariant::Japanese),
            ("KO", HanVariant::Korean),
        ] {
            assert_eq!(of(tag), Some(variant), "{tag}");
        }
        assert_eq!((of("pl"), of(""), of("jam")), (None, None, None));
    }

    #[test]
    fn families_of_other_regions_give_way_and_the_rest_stays() {
        let names = [
            "Icons",
            "Noto Sans CJK JP",
            "Noto Sans CJK KR",
            "Inter",
            "Noto Sans CJK HK",
            "Noto Sans CJK TC",
        ];
        let mut ordered = names.map(str::to_owned);
        HanVariant::Traditional.order(&mut ordered);
        let expected = [
            "Icons",
            "Noto Sans CJK TC",
            "Noto Sans CJK HK",
            "Inter",
            "Noto Sans CJK JP",
            "Noto Sans CJK KR",
        ];
        assert_eq!(ordered, expected);
    }

    #[test]
    fn every_variant_has_a_language_fontique_tells_apart() {
        let all = [
            HanVariant::Simplified,
            HanVariant::Traditional,
            HanVariant::HongKong,
            HanVariant::Japanese,
            HanVariant::Korean,
        ];
        for variant in all {
            let language = variant.language();
            assert!(language.is_some());
            let han = Script::from_bytes(*b"Hani");
            assert_eq!(
                FallbackKey::new(han, language.as_ref()).locale(),
                language,
                "{variant:?}"
            );
        }
    }
}
