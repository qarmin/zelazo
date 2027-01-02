use zelazo_behavior::{Date, Time, Weekday};

use super::*;

fn locale(tag: &str) -> Locale {
    Locale::new(tag).unwrap()
}

/// Spaces between thousands do not break a line; written here as plain ones.
fn plain(text: &str) -> String {
    text.replace(['\u{a0}', '\u{202f}'], " ")
        .replace(['\u{200e}', '\u{200f}', '\u{61c}'], "")
}

const DAY: Date = Date {
    year: 2027,
    month: 1,
    day: 2,
};

#[test]
fn numbers_have_the_marks_of_the_language() {
    let number = |tag: &str, value, decimals| plain(&locale(tag).number(value, decimals));
    assert_eq!(number("pl", 1_234_567.891, 2), "1 234 567,89");
    assert_eq!(number("en", 1_234_567.891, 2), "1,234,567.89");
    assert_eq!(number("de-CH", 1_234_567.891, 2), "1'234'567.89");
    assert_eq!(number("hi", 1_234_567.0, 0), "12,34,567");
    assert_eq!(number("en", -0.004, 2), "0.00", "nothing has no sign");
    assert_eq!(number("pl", -2.5, 1), "-2,5");
    assert_eq!(number("en", f64::INFINITY, 0), "\u{221e}");
    assert_eq!(number("en", f64::NAN, 0), "NaN");
    assert!(number("en", f64::MAX, 400).ends_with(".00000000000000000"));
}

#[test]
fn a_number_written_is_read_back() {
    for tag in ["pl", "en", "de", "de-CH", "fr", "hi", "fa", "ar-EG", "sv", "es"] {
        let locale = locale(tag);
        for (value, decimals) in [
            (0.0, 0),
            (-7.25, 2),
            (1234.0, 0),
            (1234.5, 1),
            (-1_234_567.125, 3),
            (999.999, 3),
        ] {
            let written = locale.number(value, decimals);
            assert_eq!(locale.read_number(&written), Some(value), "{tag}: {written}");
        }
    }
}

#[test]
fn a_number_is_read_as_people_type_it() {
    let read = |tag: &str, text: &str| locale(tag).read_number(text);
    assert_eq!(read("pl", " 1234,5 "), Some(1234.5));
    assert_eq!(read("pl", "1 234,5"), Some(1234.5));
    assert_eq!(read("pl", "1.5"), Some(1.5), "the point of the keys for numbers");
    assert_eq!(read("de", "1.5"), Some(1.5));
    assert_eq!(
        read("de", "1.234"),
        Some(1234.0),
        "and here it stands between thousands"
    );
    assert_eq!(read("en", "1,234"), Some(1234.0));
    assert_eq!(read("en", "1,5"), Some(1.5), "no thousands end there");
    assert_eq!(read("en", "\u{2212}3"), Some(-3.0));
    assert_eq!(read("en", "+.5"), Some(0.5));
    for wrong in [
        "",
        "-",
        ".",
        "x",
        "inf",
        "1e5",
        "1,23,4",
        "1.2.3",
        "1,234.5,6",
        "1,2345,",
        "3-4",
    ] {
        assert_eq!(read("en", wrong), None, "{wrong:?}");
    }
    assert_eq!((locale("pl").decimal_mark(), locale("en").decimal_mark()), (',', '.'));
}

#[test]
fn dates_and_times_are_written_for_the_region() {
    let written = |tag: &str| {
        let locale = locale(tag);
        [
            DateLength::Short,
            DateLength::Medium,
            DateLength::Long,
            DateLength::Full,
        ]
        .map(|length| locale.date(DAY, length))
    };
    assert_eq!(
        written("pl"),
        ["02.01.2027", "2 sty 2027", "2 stycznia 2027", "sobota, 2 stycznia 2027"]
    );
    assert_eq!(
        written("en"),
        ["1/2/27", "Jan 2, 2027", "January 2, 2027", "Saturday, January 2, 2027"]
    );
    assert_eq!(locale("en-GB").date(DAY, DateLength::Short), "02/01/2027");
    assert!(
        locale("th").date(DAY, DateLength::Long).contains("2027"),
        "the calendar of the date picker"
    );
    let far = Date { year: 123_456, ..DAY };
    assert_eq!(locale("pl").date(far, DateLength::Long), "123456-01-02");

    let time = Time { hour: 15, minute: 4 };
    assert_eq!(locale("pl").time(time), "15:04");
    assert_eq!(plain(&locale("en").time(time)), "3:04 PM");
    assert_eq!(locale("en-u-hc-h23").time(time), "15:04");
}

#[test]
fn a_calendar_gets_its_names_and_the_first_day_of_its_week() {
    let polish = locale("pl");
    assert_eq!(polish.month_and_year(DAY), "stycze\u{144} 2027");
    assert_eq!((polish.month(5), polish.month(13)), ("maj".to_owned(), String::new()));
    let days = Weekday::ALL.map(|day| polish.weekday(day, DateLength::Short));
    assert_eq!(days, ["pon.", "wt.", "\u{15b}r.", "czw.", "pt.", "sob.", "niedz."]);
    assert_eq!(polish.weekday(Weekday::Saturday, DateLength::Long), "sobota");
    let first = ["pl", "en-US", "en-GB", "ar-EG"].map(|tag| locale(tag).first_weekday());
    assert_eq!(
        first,
        [Weekday::Monday, Weekday::Sunday, Weekday::Monday, Weekday::Saturday]
    );
}

#[test]
fn names_are_sorted_as_their_readers_look_for_them() {
    let sorted = |tag: &str, names: &[&'static str]| {
        let (locale, mut names) = (locale(tag), names.to_vec());
        names.sort_by(|one, other| locale.compare(one, other));
        names
    };
    assert_eq!(
        sorted(
            "pl",
            &[
                "\u{17b}aneta",
                "Zenon",
                "\u{141}ukasz",
                "lena",
                "Adam",
                "\u{106}wik",
                "Cyryl",
                "Marek",
                "\u{105}dzki"
            ]
        ),
        [
            "Adam",
            "\u{105}dzki",
            "Cyryl",
            "\u{106}wik",
            "lena",
            "\u{141}ukasz",
            "Marek",
            "Zenon",
            "\u{17b}aneta"
        ]
    );
    assert_eq!(
        sorted("de", &["Zoo", "\u{c4}pfel", "Apfel"]),
        ["Apfel", "\u{c4}pfel", "Zoo"]
    );
    assert_eq!(
        sorted("sv", &["Zoo", "\u{c4}pple", "Apfel"]),
        ["Apfel", "Zoo", "\u{c4}pple"]
    );
    assert_eq!(sorted("en", &["file 10", "file 9"]), ["file 10", "file 9"]);
    assert_eq!(sorted("en-u-kn", &["file 10", "file 9"]), ["file 9", "file 10"]);
}

#[test]
fn the_region_is_that_of_the_reader_and_the_language_that_of_the_texts() {
    let tag = |language, wanted: &[&str]| Locale::for_reader(language, wanted).unwrap().tag().to_owned();
    assert_eq!(tag("en", &["pl-PL", "en-IE", "en-US"]), "en-IE");
    assert_eq!(tag("pl", &["en-IE"]), "pl");
    assert_eq!(tag("pt-BR", &["pt-PT"]), "pt-BR", "texts for a region keep it");
    assert_eq!(tag("zh-TW", &["zh-CN"]), "zh-TW");
    assert_eq!(
        tag("zh", &["zh-Hant-HK", "zh-SG"]),
        "zh-SG",
        "the script is another language to read"
    );
    assert_eq!(tag(PSEUDO, &["en-IE"]), PSEUDO);
    assert_eq!(locale(PSEUDO).decimal_mark(), '.');
    Locale::new("not a tag").unwrap_err();
}

#[test]
fn it_goes_to_another_thread() {
    fn shared<T: Send + Sync + Clone + 'static>(_: &T) {}
    shared(&locale("pl"));
}
