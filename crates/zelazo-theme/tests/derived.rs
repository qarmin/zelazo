use zelazo_ir::Code;
use zelazo_theme::{Color, Theme, load};

fn theme(extends: &str, extra: &str) -> Theme {
    load(&format!("format = 1\nname = \"t\"\nextends = \"{extends}\"\n{extra}"))
        .unwrap_or_else(|problems| panic!("{problems:?}"))
        .theme
}

fn codes(extra: &str) -> Vec<Code> {
    load(&format!("format = 1\nname = \"t\"\nextends = \"dark\"\n{extra}"))
        .expect_err("rejected")
        .iter()
        .map(|problem| problem.code)
        .collect()
}

fn luminance(color: Color) -> f64 {
    color.relative_luminance()
}

#[test]
fn colors_derive_from_others_by_lightness_and_mixing() {
    let derived = theme(
        "dark",
        "[color]\nlift = \"lighter(@color.accent, 10)\"\nsink = \"darker(#4f8cff, 10)\"\nhalf = \"mix(#000000, #ffffff, 50)\"\nnested = \"lighter(darker(@color.accent, 10), 10)\"\n",
    );
    let accent = derived.color["accent"];
    assert!(luminance(derived.color["lift"]) > luminance(accent));
    assert!(luminance(derived.color["sink"]) < luminance(accent));
    let half = derived.color["half"];
    assert!(
        half.r == half.g && half.g == half.b && (90..=100).contains(&half.r),
        "{half}"
    );
    let nested = derived.color["nested"];
    assert!(
        [(nested.r, accent.r), (nested.g, accent.g), (nested.b, accent.b)]
            .iter()
            .all(|(a, b)| a.abs_diff(*b) <= 2),
        "down and up again: {nested} {accent}"
    );
}

#[test]
fn a_seed_in_shades_gives_hover_pressed_weak_and_strong_colors_that_follow_it() {
    let pink = theme(
        "dark",
        "shades = [\"accent\"]\n[color]\naccent = \"#e0457b\"\non_accent = \"#000000\"\n",
    );
    let accent = pink.color["accent"];
    for (name, lighter) in [
        ("accent-hover", true),
        ("accent-pressed", false),
        ("accent_strong", true),
    ] {
        let shade = pink.color[name];
        assert!(shade.r > shade.b, "{name} keeps the hue: {shade}");
        assert_eq!(
            luminance(shade) > luminance(accent),
            lighter,
            "{name}: {shade} against {accent}"
        );
    }
    let weak = pink.color["accent_weak"];
    let background = pink.color["background"];
    assert!(luminance(weak) < luminance(accent) && luminance(weak) > luminance(background));

    let light = theme("light", "shades = [\"surface\", \"accent\"]\n");
    assert!(
        luminance(light.color["surface-hover"]) < luminance(light.color["surface"]),
        "a near white color darkens under the pointer"
    );
    assert!(
        luminance(light.color["accent_strong"]) < luminance(light.color["accent"]),
        "stronger is darker in a light scheme"
    );
    let dark = Theme::dark();
    let derived = theme("dark", "shades = [\"accent\"]\n");
    let distance = |a: Color, b: Color| a.r.abs_diff(b.r).max(a.g.abs_diff(b.g)).max(a.b.abs_diff(b.b));
    assert!(
        distance(derived.color["accent-hover"], dark.color["accent-hover"]) <= 24,
        "near the hand-made one: {} {}",
        derived.color["accent-hover"],
        dark.color["accent-hover"]
    );
}

#[test]
fn bad_derivations_are_reported() {
    assert_eq!(codes("[color]\nx = \"lighter(@color.accent)\"\n"), [Code::InvalidColor]);
    assert_eq!(
        codes("[color]\nx = \"lighter(@color.accent, 200)\"\n"),
        [Code::InvalidColor]
    );
    assert_eq!(codes("[color]\nx = \"rgb(1, 2, 3)\"\n"), [Code::InvalidColor]);
    assert_eq!(
        codes("[color]\nx = \"mix(@color.nope, #000000, 10)\"\n"),
        [Code::UnknownAlias]
    );
    assert_eq!(
        codes("[color]\na = \"lighter(@color.b, 5)\"\nb = \"darker(@color.a, 5)\"\n"),
        [Code::AliasCycle]
    );
    let problem = load("format = 1\nname = \"t\"\nextends = \"dark\"\n[color]\nx = \"rgb(1, 2, 3)\"\n").unwrap_err();
    assert!(
        problem.iter().any(|p| p.message.contains("not a color function")),
        "{problem:?}"
    );
}

#[test]
fn with_accent_derives_the_colors_that_follow_the_accent() {
    for base in [Theme::dark(), Theme::light(), Theme::neon(), Theme::high_contrast()] {
        for seed in ["#e5484d", "#30a46c", "#ffd60a", "#101040", "#ffffff", "#2b6be6"] {
            let accent = Color::parse(seed).unwrap();
            let themed = base.clone().with_accent(accent);
            assert_eq!(themed.color["accent"], accent);
            assert!(
                accent.contrast(themed.color["on_accent"]) >= 4.5,
                "{seed} on {}: {}",
                base.name,
                themed.color["on_accent"]
            );
            assert_ne!(themed.color["accent-hover"], accent, "{seed}");
            assert_ne!(themed.color["accent-pressed"], accent, "{seed}");
            assert_ne!(themed.color["accent-pressed"], themed.color["accent-hover"], "{seed}");
            assert!(
                themed.color["accent-hover"].contrast(themed.color["on_accent"]) >= 4.5,
                "{seed} on {} under the pointer",
                base.name
            );
            assert!(
                themed.color["text_selected"].contrast(themed.color["selection"]) >= 3.0,
                "{seed} {}",
                base.name
            );
            assert!(
                themed.color["accent_text-selected"].contrast(themed.color["selection"]) >= 4.5,
                "a link in a selected row, {seed} {}",
                base.name
            );
            assert_eq!(themed.space, base.space);
        }
    }
}

fn stale(extra: &str) -> Vec<String> {
    load(&format!("format = 1\nname = \"t\"\nextends = \"dark\"\n{extra}"))
        .unwrap_or_else(|problems| panic!("{problems:?}"))
        .warnings
        .iter()
        .filter(|warning| warning.code == Code::StaleStateColor)
        .map(|warning| warning.message.clone())
        .collect()
}

#[test]
fn a_changed_seed_keeping_the_base_state_colors_is_warned_about() {
    let warnings = stale("[color]\naccent = \"#c8960c\"\n");
    assert!(
        warnings.iter().any(|message| message.contains("accent-pressed")),
        "{warnings:?}"
    );
    assert!(
        warnings.iter().any(|message| message.contains("accent-hover")),
        "{warnings:?}"
    );
}

#[test]
fn a_seed_in_shades_or_with_its_own_state_colors_is_not_warned_about() {
    let color = "[color]\naccent = \"#c8960c\"\n";
    let shaded = stale(&format!("shades = [\"accent\"]\n{color}"));
    assert!(shaded.is_empty(), "{shaded:?}");
    let own = format!("{color}accent-hover = \"#d8a61c\"\naccent-pressed = \"#b8860b\"\n");
    assert!(stale(&own).is_empty());
}

#[test]
fn the_built_in_themes_do_not_warn() {
    for base in ["dark", "light", "neon", "high_contrast"] {
        let loaded = load(&format!("format = 1\nname = \"t\"\nextends = \"{base}\"\n")).unwrap();
        assert!(
            loaded
                .warnings
                .iter()
                .all(|warning| warning.code != Code::StaleStateColor),
            "{base}"
        );
    }
}
