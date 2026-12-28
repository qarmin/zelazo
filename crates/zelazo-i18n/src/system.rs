//! The languages of the user, and which of an application's languages is the closest to them.

use unic_langid::LanguageIdentifier;

/// The languages the user reads as language tags, the preferred one first: the display languages of Windows and macOS,
/// the locale of Android, `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` and `LANG` elsewhere. Empty when the system names none.
pub fn system_languages() -> Vec<String> {
    sys_locale::get_locales().collect()
}

/// The one of `available` that serves a user of the languages `wanted` best, or `None` when they read none of them.
/// An earlier wanted language wins over a better match of a later one; for one language its script counts more than its
/// region (`zh-HK` takes `zh-TW` before `zh-CN`). What is not a language tag (`C`) is passed over.
pub fn closest_language<'a>(wanted: &[impl AsRef<str>], available: &[&'a str]) -> Option<&'a str> {
    let available: Vec<(&str, LanguageIdentifier)> =
        available.iter().filter_map(|tag| Some((*tag, likely(tag)?))).collect();
    wanted.iter().filter_map(|tag| likely(tag.as_ref())).find_map(|wanted| {
        let mut best: Option<(&str, (bool, bool))> = None;
        for (tag, id) in available.iter().filter(|(_, id)| id.language == wanted.language) {
            let closeness = (id.script == wanted.script, id.region == wanted.region);
            if best.is_none_or(|(_, so_far)| closeness > so_far) {
                best = Some((tag, closeness));
            }
        }
        best.map(|(tag, _)| tag)
    })
}

/// The tag with the script and region it leaves out: `zh-TW` is written in `Hant`, `pt` is that of Brazil.
fn likely(tag: &str) -> Option<LanguageIdentifier> {
    let mut id: LanguageIdentifier = tag.parse().ok()?;
    id.maximize();
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_region_of_the_system_does_not_hide_the_language() {
        assert_eq!(closest_language(&["pl-PL"], &["en", "pl"]), Some("pl"));
        assert_eq!(closest_language(&["pl"], &["en", "pl-PL"]), Some("pl-PL"));
    }

    #[test]
    fn the_first_language_of_the_user_that_the_application_has_wins() {
        assert_eq!(
            closest_language(&["cs-CZ", "de-AT", "en-US"], &["en", "de"]),
            Some("de")
        );
    }

    #[test]
    fn a_region_picks_among_variants_and_the_script_comes_first() {
        let portuguese = ["pt-PT", "pt-BR"];
        assert_eq!(closest_language(&["pt-BR"], &portuguese), Some("pt-BR"));
        assert_eq!(closest_language(&["pt"], &portuguese), Some("pt-BR"));
        assert_eq!(closest_language(&["pt-AO"], &portuguese), Some("pt-PT"));
        let chinese = ["zh-CN", "zh-TW"];
        assert_eq!(closest_language(&["zh-HK"], &chinese), Some("zh-TW"));
        assert_eq!(closest_language(&["zh-Hans-SG"], &chinese), Some("zh-CN"));
    }

    #[test]
    fn a_language_the_application_lacks_and_a_tag_that_is_none_match_nothing() {
        assert_eq!(closest_language(&["ja-JP"], &["en", "pl"]), None);
        assert_eq!(closest_language(&["C", "", "POSIX"], &["en", "pl"]), None);
        assert_eq!(closest_language(&["C", "pl-PL"], &["en", "pl"]), Some("pl"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_names_its_languages_without_environment_variables() {
        let languages = system_languages();
        assert!(!languages.is_empty());
        assert!(languages.iter().all(|tag| likely(tag).is_some()), "{languages:?}");
    }
}
