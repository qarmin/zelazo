//! The example's texts in Polish (the fallback), English and the pseudo-locale.

use std::sync::{
    LazyLock,
    atomic::{AtomicUsize, Ordering},
};

use zelazo_i18n::{Arg, Catalog, DateLength, Locale, PSEUDO, closest_language, system_languages};
use zelazo_widgets::Date;

/// Constants for every message id, generated from `locales/pl.ftl` by `build.rs`.
pub mod ids {
    include!(concat!(env!("OUT_DIR"), "/ids.rs"));
}

pub const LOCALES: [&str; 3] = ["pl", "en", PSEUDO];

/// The locale a new `Settings` starts in: `--locale` sets it once at start, before any application exists.
static DEFAULT: AtomicUsize = AtomicUsize::new(NOT_CHOSEN);
const NOT_CHOSEN: usize = usize::MAX;

/// Returns false for a locale the example has no translations for.
pub fn set_default_locale(tag: &str) -> bool {
    let found = LOCALES.iter().position(|locale| *locale == tag);
    if let Some(index) = found {
        DEFAULT.store(index, Ordering::Relaxed);
    }
    found.is_some()
}

/// Starts in the language of the system, unless `--locale` chose one. Only the window asks for it: pictures and tests
/// must not depend on the machine.
pub fn follow_system() {
    if DEFAULT.load(Ordering::Relaxed) == NOT_CHOSEN
        && let Some(tag) = closest_language(&system_languages(), &["pl", "en"])
    {
        set_default_locale(tag);
    }
}

pub fn default_locale() -> &'static str {
    LOCALES.get(DEFAULT.load(Ordering::Relaxed)).copied().unwrap_or("pl")
}

const POLISH: &str = include_str!("../locales/pl.ftl");
const ENGLISH: &str = include_str!("../locales/en.ftl");

fn catalog(locale: &str) -> Option<Catalog> {
    let mut catalog = Catalog::new("pl", POLISH).ok()?;
    catalog.add("en", ENGLISH).ok()?;
    catalog.set_locale(locale).ok()?;
    Some(catalog)
}

/// One catalog per locale, made once; a test checks that all of them build.
static CATALOGS: LazyLock<Vec<(&'static str, Option<Catalog>)>> =
    LazyLock::new(|| LOCALES.iter().map(|locale| (*locale, catalog(locale))).collect());

fn with<R>(locale: &str, work: impl FnOnce(&Catalog) -> R) -> Option<R> {
    CATALOGS
        .iter()
        .find(|(tag, _)| *tag == locale)
        .or_else(|| CATALOGS.first())
        .and_then(|(_, catalog)| catalog.as_ref())
        .map(work)
}

/// The text of `id` in `locale` (an unknown locale falls back to Polish).
pub fn text(locale: &str, id: &str) -> String {
    with(locale, |catalog| catalog.text(id)).unwrap_or_else(|| id.to_owned())
}

pub fn text_with(locale: &str, id: &str, args: &[(&str, Arg)]) -> String {
    with(locale, |catalog| catalog.text_with(id, args)).unwrap_or_else(|| id.to_owned())
}

/// Their rules for numbers and dates. An application that is not a source of pictures takes `Locale::for_reader`, which
/// knows the region of the user.
static RULES: LazyLock<Vec<(&'static str, Option<Locale>)>> = LazyLock::new(|| {
    LOCALES
        .iter()
        .map(|locale| (*locale, Locale::new(locale).ok()))
        .collect()
});

pub fn date(locale: &str, day: Date) -> String {
    let rules = RULES.iter().find(|(tag, _)| *tag == locale);
    rules
        .and_then(|(_, rules)| rules.as_ref())
        .map_or_else(|| day.to_string(), |rules| rules.date(day, DateLength::Long))
}

/// Whether every locale built and no text was asked for that the translations lack.
pub fn complete() -> Result<(), String> {
    for (tag, catalog) in CATALOGS.iter() {
        let Some(catalog) = catalog else {
            return Err(format!("the {tag} catalog did not build"));
        };
        if !catalog.missing().is_empty() {
            return Err(format!("{tag} lacks {:?}", catalog.missing()));
        }
    }
    Ok(())
}
