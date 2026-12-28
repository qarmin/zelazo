use zelazo_i18n::{Arg, Catalog, PSEUDO};

const PL: &str = "
title = Ustawienia
files = { $count ->
    [one] { $count } plik
    [few] { $count } pliki
   *[many] { $count } plików
}
only-polish = Tylko po polsku
";

const EN: &str = "
title = Settings
files = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
";

fn catalog() -> Catalog {
    let mut catalog = Catalog::new("pl", PL).expect("the Polish translations");
    catalog.add("en", EN).expect("the English translations");
    catalog
}

#[test]
fn plurals_follow_each_language_and_the_first_locale_fills_gaps() {
    let mut catalog = catalog();
    let files = |catalog: &Catalog, count: usize| catalog.text_with("files", &[("count", Arg::from(count))]);
    assert_eq!(catalog.text("title"), "Ustawienia");
    assert_eq!(
        [1, 3, 5, 22].map(|n| files(&catalog, n)),
        ["1 plik", "3 pliki", "5 plików", "22 pliki"]
    );
    catalog.set_locale("en").unwrap();
    assert_eq!(catalog.locale(), "en");
    assert_eq!([1, 5].map(|n| files(&catalog, n)), ["1 file", "5 files"]);
    assert_eq!(
        catalog.text("only-polish"),
        "Tylko po polsku",
        "the fallback fills a gap"
    );
    assert!(catalog.set_locale("de").is_err());
}

#[test]
fn a_missing_id_comes_out_as_itself_and_is_remembered() {
    let catalog = catalog();
    assert_eq!(catalog.text("nowhere"), "nowhere");
    assert_eq!(catalog.missing(), ["nowhere"]);
}

#[test]
fn the_pseudo_locale_shows_the_fallback_longer_and_marked() {
    let mut catalog = catalog();
    catalog.set_locale(PSEUDO).unwrap();
    assert_eq!(catalog.text("title"), "[Üštáwíéñíá~~~~]");
    assert!(catalog.locales().contains(&PSEUDO.to_owned()));
    assert!(Catalog::new("pl", "broken = {").is_err());
}

#[test]
fn a_catalog_starts_in_the_language_of_the_user_or_in_its_fallback() {
    let mut catalog = catalog();
    assert_eq!(catalog.set_closest_locale(&["de-DE", "en-US", "pl-PL"]), "en");
    assert_eq!(catalog.text("title"), "Settings");
    assert_eq!(catalog.set_closest_locale(&["ja-JP"]), "pl");
    assert_eq!(catalog.set_closest_locale(&[] as &[&str]), "pl");
}
