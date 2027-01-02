//! Translations with Fluent: a catalog of locales with a fallback, a pseudo-locale that makes every text longer and
//! accented (so a layout that only fits English shows up as overflow diagnostics), and Rust constants for message ids
//! generated at build time, so a misspelled id does not compile. With the feature `locale` also numbers, dates and
//! sorting by the rules of a language.

mod codegen;
#[cfg(feature = "locale")]
mod locale;
mod system;

use std::{
    collections::BTreeSet,
    sync::{Mutex, PoisonError},
};

pub use codegen::{IdError, MessageInfo, message_ids, messages, rust_constants};
use fluent_bundle::{FluentArgs, FluentResource, FluentValue, concurrent::FluentBundle};
#[cfg(feature = "locale")]
pub use locale::{DateLength, Locale};
pub use system::{closest_language, system_languages};
use unic_langid::LanguageIdentifier;
pub use zelazo_ir::pseudo;

/// The locale that shows every text through [`pseudo()`].
pub const PSEUDO: &str = "pseudo";

#[derive(Debug, thiserror::Error)]
pub enum I18nError {
    #[error("{0:?} is not a language tag")]
    BadLocale(String),
    #[error("the translations for {locale} do not parse: {problems}")]
    Syntax { locale: String, problems: String },
    #[error("the translations for {locale} define a message twice: {problems}")]
    Duplicate { locale: String, problems: String },
    #[error("there are no translations for {0}")]
    UnknownLocale(String),
}

/// An argument of a message: text or a number (numbers pick plural forms).
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Text(String),
    Number(f64),
}

impl From<&str> for Arg {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for Arg {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<f64> for Arg {
    fn from(number: f64) -> Self {
        Self::Number(number)
    }
}

impl From<usize> for Arg {
    fn from(number: usize) -> Self {
        Self::Number(number as f64)
    }
}

struct Translation {
    tag: String,
    bundle: FluentBundle<FluentResource>,
}

/// Every locale of an application; texts come from the active one, then from the first one added.
pub struct Catalog {
    locales: Vec<Translation>,
    active: usize,
    pseudo: bool,
    missing: Mutex<BTreeSet<String>>,
}

impl Catalog {
    /// A catalog whose fallback is `tag` with the Fluent `source`.
    pub fn new(tag: &str, source: &str) -> Result<Self, I18nError> {
        let mut catalog = Self {
            locales: Vec::new(),
            active: 0,
            pseudo: false,
            missing: Mutex::new(BTreeSet::new()),
        };
        catalog.add(tag, source)?;
        Ok(catalog)
    }

    pub fn add(&mut self, tag: &str, source: &str) -> Result<(), I18nError> {
        let id: LanguageIdentifier = tag.parse().map_err(|_| I18nError::BadLocale(tag.to_owned()))?;
        let resource = FluentResource::try_new(source.to_owned()).map_err(|(_, errors)| I18nError::Syntax {
            locale: tag.to_owned(),
            problems: format!("{errors:?}"),
        })?;
        let mut bundle = FluentBundle::new_concurrent(vec![id]);
        // Isolation marks are invisible characters that no bundled font draws: they would show as boxes.
        bundle.set_use_isolating(false);
        bundle.add_resource(resource).map_err(|errors| I18nError::Duplicate {
            locale: tag.to_owned(),
            problems: format!("{errors:?}"),
        })?;
        self.locales.push(Translation {
            tag: tag.to_owned(),
            bundle,
        });
        Ok(())
    }

    /// Switches the language; [`PSEUDO`] keeps the fallback's texts and passes them through [`pseudo()`].
    pub fn set_locale(&mut self, tag: &str) -> Result<(), I18nError> {
        if tag == PSEUDO {
            self.active = 0;
            self.pseudo = true;
            return Ok(());
        }
        self.active = self
            .locales
            .iter()
            .position(|locale| locale.tag == tag)
            .ok_or_else(|| I18nError::UnknownLocale(tag.to_owned()))?;
        self.pseudo = false;
        Ok(())
    }

    /// Switches to the language of the catalog closest to those of the user (the first is the preferred one), such as
    /// [`system_languages`]; to the fallback when the catalog has none of them. Returns the one it took.
    pub fn set_closest_locale(&mut self, wanted: &[impl AsRef<str>]) -> &str {
        let tags: Vec<&str> = self.locales.iter().map(|locale| locale.tag.as_str()).collect();
        let closest = closest_language(wanted, &tags);
        self.active = tags.iter().position(|tag| Some(*tag) == closest).unwrap_or(0);
        self.pseudo = false;
        self.locale()
    }

    pub fn locale(&self) -> &str {
        if self.pseudo {
            return PSEUDO;
        }
        self.locales.get(self.active).map_or("", |locale| locale.tag.as_str())
    }

    pub fn locales(&self) -> Vec<String> {
        self.locales
            .iter()
            .map(|locale| locale.tag.clone())
            .chain([PSEUDO.to_owned()])
            .collect()
    }

    pub fn text(&self, id: &str) -> String {
        self.text_with(id, &[])
    }

    /// The message `id` with its arguments; a message no locale has comes out as its id and is remembered as missing.
    pub fn text_with(&self, id: &str, args: &[(&str, Arg)]) -> String {
        let mut fluent_args = FluentArgs::new();
        for (name, value) in args {
            match value {
                Arg::Text(text) => fluent_args.set(*name, FluentValue::from(text.clone())),
                Arg::Number(number) => fluent_args.set(*name, FluentValue::from(*number)),
            }
        }
        let order = [self.active, 0];
        for index in order {
            let Some(locale) = self.locales.get(index) else {
                continue;
            };
            let Some(pattern) = locale.bundle.get_message(id).and_then(|message| message.value()) else {
                continue;
            };
            let mut errors = Vec::new();
            let text = locale
                .bundle
                .format_pattern(pattern, Some(&fluent_args), &mut errors)
                .into_owned();
            return if self.pseudo { pseudo(&text) } else { text };
        }
        self.missing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.to_owned());
        id.to_owned()
    }

    /// Ids asked for that no locale has, since the catalog was made.
    pub fn missing(&self) -> Vec<String> {
        self.missing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }
}
