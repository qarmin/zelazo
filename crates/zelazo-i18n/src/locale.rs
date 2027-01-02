//! Numbers, dates and the order of names as the readers of a language expect them, from the data of ICU4X.

mod dates;
mod numbers;

use std::{
    cmp::Ordering,
    fmt,
    sync::{Arc, OnceLock},
};

pub use dates::DateLength;
use icu_collator::{Collator, CollatorBorrowed};
use unic_langid::LanguageIdentifier;

use crate::{I18nError, PSEUDO};

/// What the pseudo-locale writes numbers and dates like.
const PSEUDO_LIKE: &str = "en";

/// How a language, and the region of its reader, writes numbers and dates and sorts names. Cheap to clone; each part is
/// made when it is first asked for, so it belongs into the state of the application and not into the view.
///
/// The region counts (`en` writes January 2 as `1/2/27`, `en-GB` as `02/01/2027`), so for a reader it is made with
/// [`Locale::for_reader`]. Extensions of the tag are heard: `pl-u-kn` sorts `file 9` before `file 10`, `en-u-hc-h23` has no
/// AM and PM.
#[derive(Clone)]
pub struct Locale(Arc<Parts>);

struct Parts {
    tag: String,
    id: icu_locale_core::Locale,
    numbers: OnceLock<Option<numbers::Numbers>>,
    dates: dates::Dates,
    order: OnceLock<Option<CollatorBorrowed<'static>>>,
}

impl fmt::Debug for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Locale").field(&self.0.tag).finish()
    }
}

impl PartialEq for Locale {
    fn eq(&self, other: &Self) -> bool {
        self.0.tag == other.0.tag
    }
}

impl Eq for Locale {}

impl Locale {
    /// The rules of the language tag `tag`; those of its closest relative when it has none of its own. [`PSEUDO`] follows
    /// English.
    pub fn new(tag: &str) -> Result<Self, I18nError> {
        let known = if tag == PSEUDO { PSEUDO_LIKE } else { tag };
        let id = known.parse().map_err(|_| I18nError::BadLocale(tag.to_owned()))?;
        Ok(Self(Arc::new(Parts {
            tag: tag.to_owned(),
            id,
            numbers: OnceLock::new(),
            dates: dates::Dates::default(),
            order: OnceLock::new(),
        })))
    }

    /// The rules for texts in `language` (such as [`crate::Catalog::locale`]) and a reader of the languages `wanted`
    /// ([`crate::system_languages`]): with the region of the first one that is the same language, so an English application
    /// writes dates as they do in Ireland for a reader there, and with that of `language` itself when none is.
    pub fn for_reader(language: &str, wanted: &[impl AsRef<str>]) -> Result<Self, I18nError> {
        let parse = |tag: &str| tag.parse::<LanguageIdentifier>().ok();
        let own = parse(language);
        let same = wanted.iter().map(AsRef::as_ref).find(|tag| {
            let (Some(own), Some(tag)) = (&own, parse(tag)) else {
                return false;
            };
            let other_region = own.region.is_some() && own.region != tag.region;
            language != PSEUDO && own.language == tag.language && !other_region && Self::same_script(own, &tag)
        });
        Self::new(same.unwrap_or(language))
    }

    fn same_script(one: &LanguageIdentifier, other: &LanguageIdentifier) -> bool {
        let script = |id: &LanguageIdentifier| {
            let mut id = id.clone();
            id.maximize();
            id.script
        };
        script(one) == script(other)
    }

    pub fn tag(&self) -> &str {
        &self.0.tag
    }

    /// Which of two names stands first in a sorted list: `Ć` after `C` in Polish and beside it in English, `ä` beside `a`
    /// in German and after `z` in Swedish. Names that differ in nothing a reader sorts by are equal, and a stable sort
    /// leaves them as they were.
    pub fn compare(&self, one: &str, other: &str) -> Ordering {
        let made = || Collator::try_new((&self.0.id).into(), Default::default()).ok();
        match self.0.order.get_or_init(made) {
            Some(order) => order.compare(one, other),
            None => one.cmp(other),
        }
    }
}

#[cfg(test)]
mod tests;
