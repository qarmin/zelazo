//! The font the system names for the Han characters of a language. Run in a process of its own with a fontconfig that
//! knows only the cut Noto fonts, so the machine's fonts do not matter.
#![cfg(all(feature = "system-fonts", target_os = "linux"))]

use std::{path::Path, process::Command};

use zelazo_text::{GlyphPath, TextEngine, glyph_path};
use zelazo_theme::{TextHinting, Theme};

const IN_CHILD: &str = "ZELAZO_TEST_SYSTEM_HAN";
const NAME: &str = "the_system_is_asked_for_the_font_of_the_language";
const FAMILY: &str = "Noto Sans CJK TC";
const REGIONS: [(&str, &str); 5] = [
    ("JP", "ja"),
    ("KR", "ko"),
    ("SC", "zh-cn"),
    ("TC", "zh-tw"),
    ("HK", "zh-hk"),
];

fn drawn(engine: &mut TextEngine, text: &str) -> Vec<GlyphPath> {
    let body = Theme::dark().typography(&"type.body".into()).expect("the body style");
    let shaped = engine.shape(text, &body, None);
    let glyphs = shaped
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(move |glyph| (run, glyph)));
    glyphs
        .map(|(run, glyph)| glyph_path(&run.face, glyph.id, run.font_size, TextHinting::Off).expect("an outline"))
        .collect()
}

#[test]
fn the_system_is_asked_for_the_font_of_the_language() {
    if std::env::var_os(IN_CHILD).is_none() {
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fonts");
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("system_han");
        // Else the cache of an older configuration answers.
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).expect("a directory");
        let config = dir.join("fonts.conf");
        // A font tells fontconfig its languages by the characters it covers, and two characters cover none.
        let told = |(region, language): (&str, &str)| {
            format!(
                "<match target=\"scan\"><test name=\"family\"><string>Noto Sans CJK {region}</string></test>\
                 <edit name=\"lang\" mode=\"assign\"><langset><string>{language}</string></langset></edit></match>"
            )
        };
        let languages: String = REGIONS.into_iter().map(told).collect();
        let text = format!(
            "<?xml version=\"1.0\"?><fontconfig><dir>{}</dir><cachedir>{}</cachedir>{languages}</fontconfig>",
            fonts.display(),
            dir.join("cache").display()
        );
        std::fs::write(&config, text).expect("the configuration");
        let output = Command::new(std::env::current_exe().expect("this test"))
            .args(["--exact", NAME, "--nocapture"])
            .env(IN_CHILD, "1")
            .env("FONTCONFIG_FILE", &config)
            .output()
            .expect("the child runs");
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{said}");
        return;
    }
    let mut engine = TextEngine::with_system_fonts();
    if !engine.family_names().iter().any(|name| name == FAMILY) {
        return; // no fontconfig library on this machine
    }
    let mut shapes = |language: &str| {
        engine.set_language(Some(language));
        // The full stop alone is of no script, and fontique takes it from the font of Han characters.
        ["\u{76f4}", "\u{3002}", "\u{76f4}\u{3002}"].map(|text| drawn(&mut engine, text))
    };
    let japanese = shapes("ja");
    let traditional = shapes("zh-TW");
    let simplified = shapes("zh-CN");
    let hong_kong = shapes("zh-HK");
    assert_eq!(traditional[0], simplified[0]);
    assert_ne!(traditional[0], japanese[0]);
    assert_ne!(traditional[0], hong_kong[0]);
    assert_eq!(traditional[1], hong_kong[1]);
    assert_eq!(simplified[1], japanese[1]);
    assert_ne!(traditional[1], simplified[1]);
    for [straight, stop, both] in [&japanese, &traditional, &simplified, &hong_kong] {
        assert_eq!(*both, [straight.as_slice(), stop].concat());
    }
    assert_eq!(shapes("ja"), japanese, "and back");

    // A window knows the language before it has a reason to load the system's fonts.
    let mut late = TextEngine::new();
    late.set_language(Some("zh-TW"));
    assert!(late.load_system_fonts());
    assert_eq!(drawn(&mut late, "\u{76f4}"), traditional[0]);
    assert_eq!(drawn(&mut late, "\u{3002}"), traditional[1]);
}
