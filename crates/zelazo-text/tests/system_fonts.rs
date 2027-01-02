//! The system's fonts as fontconfig tells of them. Each test runs in a process of its own with a fontconfig that knows
//! only the fonts beside the tests, so the machine's do not matter.
#![cfg(all(feature = "system-fonts", target_os = "linux"))]

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use zelazo_text::{GlyphPath, TextEngine, glyph_path};
use zelazo_theme::{TextHinting, Theme};

const IN_CHILD: &str = "ZELAZO_TEST_SYSTEM_HAN";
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
        .map(|(run, glyph)| glyph_path(&run.face, glyph.id, run.font_size, TextHinting::Off).unwrap_or_default())
        .collect()
}

/// Runs the test `name` once more as a process that sees only the fonts in `fonts`; false in that process, which goes on
/// with the test itself.
fn runs_in_a_child(name: &str, fonts: &Path) -> bool {
    if std::env::var_os(IN_CHILD).is_some() {
        return false;
    }
    let dir = scratch(name);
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
        .args(["--exact", name, "--nocapture"])
        .env(IN_CHILD, "1")
        .env("FONTCONFIG_FILE", &config)
        .output()
        .expect("the child runs");
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    true
}

/// An empty directory of its own for a test: else the cache of an older configuration answers.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir).expect("a directory");
    dir
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fonts")
}

#[test]
fn the_system_is_asked_for_the_font_of_the_language() {
    if runs_in_a_child("the_system_is_asked_for_the_font_of_the_language", &fixtures()) {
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

#[test]
fn a_system_font_that_is_broken_or_gone_is_passed_over() {
    const NAME: &str = "a_system_font_that_is_broken_or_gone_is_passed_over";
    let fonts = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fonts_that_go");
    let han = fonts.join("han.ttc");
    if std::env::var_os(IN_CHILD).is_none() {
        scratch("fonts_that_go");
        let cut = std::fs::read(fixtures().join("NotoSansCJK-Partial.ttc")).expect("the font");
        let whole = std::fs::read(fixtures().join("NotoSansDevanagari-Partial.ttf")).expect("the font");
        std::fs::write(fonts.join("half.ttf"), &whole[..whole.len() / 2]).expect("a broken font");
        std::fs::write(fonts.join("nonsense.ttf"), b"no font at all").expect("a broken font");
        std::fs::write(&han, cut).expect("a font");
    }
    if runs_in_a_child(NAME, &fonts) {
        return;
    }
    let straight = "\u{76f4}";
    let glyphs = |engine: &mut TextEngine, text: &str| {
        let body = Theme::dark().typography(&"type.body".into()).expect("the body style");
        let shaped = engine.shape(text, &body, None);
        shaped
            .runs
            .iter()
            .flat_map(|run| &run.glyphs)
            .map(|glyph| glyph.id)
            .collect::<Vec<_>>()
    };
    let mut engine = TextEngine::with_system_fonts();
    let mut late = TextEngine::with_system_fonts();
    if !engine.family_names().iter().any(|name| name == FAMILY) {
        return; // no fontconfig library on this machine
    }
    assert_ne!(
        glyphs(&mut engine, straight),
        [0],
        "the whole font is used beside the broken ones"
    );
    // The first half of a font may still list its characters, without the outlines; nothing fails on them.
    drawn(&mut engine, "\u{915}\u{94d}\u{937}");
    // Uninstalled after the system listed it and before a text needed it.
    std::fs::remove_file(&han).expect("the font is there");
    assert_eq!(glyphs(&mut late, straight), [0], "a box and no failure");
}
