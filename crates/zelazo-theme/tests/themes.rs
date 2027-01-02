use std::path::PathBuf;

use zelazo_ir::{Code, DataValue, Diagnostics, Effects, NodeKey, NodePath, Severity, Style, Token};
use zelazo_theme::{
    Color, Lift, Motion, Scheme, TextAdvances, TextCoverage, TextHinting, TextPosition, TextRaster, Theme, load,
};

const NEON: &str = r##"
format = 1
name = "neon"
extends = "dark"
shades = ["accent"]

[color]
background = "#05010f"
accent = "#ff2bd6"
on_accent = "#05010f"
focus_ring = "@color.accent"
"##;

fn codes(result: Result<zelazo_theme::Loaded, Diagnostics>) -> Vec<Code> {
    result
        .expect_err("the theme must be rejected")
        .into_iter()
        .map(|d| d.code)
        .collect()
}

fn dark_with(extra: &str) -> String {
    format!("format = 1\nname = \"t\"\nextends = \"dark\"\n{extra}")
}

#[test]
fn built_in_themes_load_without_warnings() {
    for (text, scheme) in [
        (include_str!("../themes/dark.toml"), Scheme::Dark),
        (include_str!("../themes/light.toml"), Scheme::Light),
        (include_str!("../themes/neon.toml"), Scheme::Dark),
        (include_str!("../themes/high_contrast.toml"), Scheme::Dark),
    ] {
        let loaded = load(text).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert_eq!(loaded.theme.scheme, scheme);
    }
    assert_eq!(Theme::dark().name, "dark");
    assert_eq!(Theme::light().name, "light");
    for which in zelazo_theme::Builtin::ALL {
        assert_eq!(Theme::builtin(*which).name, which.as_str());
    }
    "sepia".parse::<zelazo_theme::Builtin>().unwrap_err();
}

#[test]
fn muted_text_and_links_can_be_read_on_a_selected_row_of_every_built_in_theme() {
    for which in zelazo_theme::Builtin::ALL {
        let theme = Theme::builtin(*which);
        let color = |name: &str| theme.color.get(name).copied();
        for name in ["on_surface_muted", "accent_text"] {
            let text = color(&format!("{name}-selected")).or_else(|| color(name)).unwrap();
            for fill in ["surface-selected", "surface-selected-hover", "surface-selected-pressed"] {
                let contrast = text.contrast(color(fill).unwrap());
                assert!(contrast >= 4.5, "{which:?} {name} on {fill}: {contrast:.2}");
            }
        }
    }
}

#[test]
fn motion_is_off_unless_a_style_asks_for_it() {
    let theme = Theme::dark();
    assert_eq!(theme.default_motion(), Motion::None);
    let (plain, found) = theme.resolve(&Style::default(), None);
    assert!(found.is_empty());
    assert_eq!(plain.motion, Motion::None);
    let animated = Style {
        effects: Effects {
            motion: Some("motion.quick".into()),
            ..Effects::default()
        }
        .into(),
        ..Style::default()
    };
    assert!(matches!(
        theme.resolve(&animated, None).0.motion,
        Motion::Ease { duration_ms: 120, .. }
    ));
}

#[test]
fn a_user_theme_extends_a_built_in_one_and_overrides_only_what_it_names() {
    let neon = load(NEON).unwrap();
    assert!(neon.warnings.is_empty(), "{:?}", neon.warnings);
    let dark = Theme::dark();
    assert_eq!(neon.theme.name, "neon");
    assert_eq!(neon.theme.scheme, Scheme::Dark);
    assert_eq!(neon.theme.color["accent"], Color::rgb(0xff, 0x2b, 0xd6));
    assert_eq!(neon.theme.color["focus_ring"], Color::rgb(0xff, 0x2b, 0xd6));
    assert_eq!(neon.theme.color["surface"], dark.color["surface"]);
    assert_eq!(neon.theme.space, dark.space);
}

#[test]
fn resolving_a_style_returns_values_and_collects_every_bad_token_with_its_node() {
    let theme = Theme::dark();
    let style = Style {
        fill: Some("color.surface".into()),
        radius: Some("radius.md".into()),
        foreground: Some("color.sufrace".into()),
        border: Some("space.md".into()),
        typography: Some("type.body".into()),
        effects: Effects {
            elevation: Some("elevation.low".into()),
            ..Effects::default()
        }
        .into(),
    };
    let mut path = NodePath::root(&NodeKey::new("root"));
    path.push(NodeKey::new("card"), 0);
    let (resolved, found) = theme.resolve(&style, Some(&path));
    assert_eq!(resolved.fill, Some(theme.color["surface"]));
    assert_eq!(resolved.radius.map(f32::to_bits), Some(6.0f32.to_bits()));
    assert!(resolved.typography.is_some() && resolved.elevation.is_some());
    assert_eq!((resolved.foreground, resolved.border), (None, None));
    let found: Vec<_> = found.into_iter().collect();
    assert_eq!(
        found.iter().map(|d| d.code).collect::<Vec<_>>(),
        [Code::UnknownToken, Code::WrongTokenCategory]
    );
    assert_eq!(found[0].hint.as_deref(), Some("did you mean `color.surface`?"));
    assert!(found.iter().all(|d| d.node.as_deref() == Some(&path)));
}

#[test]
fn alias_cycles_are_reported_once_per_cycle() {
    let text =
        dark_with("[color]\na = \"@color.b\"\nb = \"@color.c\"\nc = \"@color.a\"\nself_ref = \"@color.self_ref\"\n");
    assert_eq!(codes(load(&text)), [Code::AliasCycle, Code::AliasCycle]);
}

#[test]
fn bad_colors_aliases_and_numbers_are_each_reported() {
    let text = dark_with(
        "[color]\nred = \"red\"\nghost = \"@color.nothing\"\nwrong = \"@space.md\"\n[space]\nmd = -4\n[radius]\nsm = inf\n[type.body]\nfamily = \"sans\"\nsize = 0\nweight = 5000\nline_height = 20\n",
    );
    let found = load(&text).expect_err("rejected");
    let codes: Vec<Code> = found.iter().map(|d| d.code).collect();
    assert_eq!(codes.iter().filter(|c| **c == Code::InvalidColor).count(), 1);
    assert_eq!(codes.iter().filter(|c| **c == Code::UnknownAlias).count(), 2);
    assert_eq!(codes.iter().filter(|c| **c == Code::InvalidNumber).count(), 4);
    assert!(
        found
            .iter()
            .all(|d| d.data.contains_key("token") || d.code == Code::InvalidNumber),
        "{found:?}"
    );
}

#[test]
fn missing_required_tokens_name_the_token_and_the_fix() {
    let text = "format = 1\nname = \"bare\"\nscheme = \"dark\"\n[color]\nbackground = \"#000000\"\n";
    let found = load(text).expect_err("rejected");
    let missing: Vec<&str> = found
        .iter()
        .filter(|d| d.code == Code::MissingRequiredToken)
        .filter_map(|d| match d.data.get("token") {
            Some(DataValue::Text(token)) => Some(token.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        missing.contains(&"color.surface") && missing.contains(&"space.md") && missing.contains(&"motion.none"),
        "{missing:?}"
    );
    assert!(
        found
            .iter()
            .filter(|d| d.code == Code::MissingRequiredToken)
            .all(|d| d.hint.as_deref().is_some_and(|hint| hint.contains("extends")))
    );
}

#[test]
fn scheme_is_required_without_extends() {
    assert_eq!(codes(load("format = 1\nname = \"x\"\n")), [Code::MalformedTheme]);
}

#[test]
fn unknown_default_motion_and_bad_token_names_are_rejected() {
    assert_eq!(
        codes(load(&dark_with("default_motion = \"bouncy\"\n"))),
        [Code::UnknownToken]
    );
    assert_eq!(codes(load(&dark_with("[space]\nBig = 40\n"))), [Code::InvalidTokenName]);
}

#[test]
fn low_contrast_is_a_warning_not_an_error() {
    let loaded = load(&dark_with("[color]\non_surface = \"#222831\"\n")).unwrap();
    let ratios: Vec<_> = loaded.warnings.iter().collect();
    assert!(ratios.len() >= 2);
    assert!(
        ratios
            .iter()
            .all(|d| d.code == Code::LowContrast && d.severity == Severity::Warning)
    );
    assert!(matches!(ratios[0].data.get("ratio"), Some(DataValue::Float(ratio)) if *ratio < 4.5));
}

#[test]
fn numbers_that_overflow_are_a_parse_error_with_a_position() {
    let found = load(&dark_with("[space]\nmd = 1e999\n")).expect_err("rejected");
    let first = found.iter().next().unwrap();
    assert_eq!(first.code, Code::MalformedTheme);
    assert_eq!(first.data["line"], DataValue::Int(5));
}

#[test]
fn parse_errors_are_diagnostics_with_a_position() {
    let found = load("format = 1\nname = \"x\"\nscheme = \"purple\"\n").expect_err("rejected");
    let first = found.iter().next().unwrap();
    assert_eq!(first.code, Code::MalformedTheme);
    assert_eq!(first.data["line"], DataValue::Int(3));
}

#[test]
fn token_categories_are_checked_by_each_typed_lookup() {
    let theme = Theme::dark();
    assert_eq!(
        theme.space(&Token::new("space.md")).unwrap().to_bits(),
        12.0f32.to_bits()
    );
    assert_eq!(
        theme.space(&Token::new("color.surface")).unwrap_err().code,
        Code::WrongTokenCategory
    );
    assert_eq!(
        theme.color(&Token::new("surface")).unwrap_err().code,
        Code::InvalidTokenName
    );
    assert_eq!(
        theme.motion(&Token::new("motion.nope")).unwrap_err().code,
        Code::UnknownToken
    );
}

#[test]
fn resolved_dark_theme_matches_the_stored_tokens_snapshot() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/dark_tokens.json");
    let json = Theme::dark().to_json().unwrap();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, format!("{json}\n")).unwrap();
    }
    let stored = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        stored.trim_end(),
        json,
        "run with UPDATE_GOLDEN=1 only for a deliberate change of the built-in theme"
    );
    assert_eq!(json, Theme::dark().to_json().unwrap());
}

#[test]
fn a_literal_color_resolves_without_the_theme_and_a_bad_one_is_reported() {
    let theme = Theme::dark();
    assert_eq!(theme.color(&"#ff8000".into()), Ok(Color::rgb(255, 128, 0)));
    assert_eq!(theme.color(&"#10203080".into()), Ok(Color::rgba(16, 32, 48, 128)));
    assert_eq!(
        theme.color(&"#zz0000".into()).unwrap_err().code,
        zelazo_ir::Code::InvalidColor
    );
    for color in [Color::rgb(1, 2, 3), Color::rgba(250, 128, 0, 7)] {
        assert_eq!(Color::parse(&color.to_hex()), Ok(color));
    }
    assert_eq!(Color::rgb(255, 128, 0).to_hex(), "#ff8000");
}

#[test]
fn a_percent_suffix_takes_part_of_a_colors_opacity() {
    let theme = Theme::dark();
    let accent = theme.color(&Token::new("color.accent")).unwrap();
    let quarter = theme.color(&Token::new("color.accent/25")).unwrap();
    assert_eq!(quarter, Color { a: 63, ..accent });
    assert_eq!(
        theme.color(&Token::new("#ff000080/50")).unwrap(),
        Color::rgba(255, 0, 0, 64)
    );
    for bad in ["color.accent/150", "color.accent/x", "color.nope/20"] {
        assert!(theme.color(&Token::new(bad)).is_err(), "{bad}");
    }
}

#[test]
fn a_radius_can_be_a_literal_number_of_pixels() {
    let theme = Theme::dark();
    assert_eq!(theme.radius(&Token::new("6")), Ok(6.0));
    assert_eq!(theme.radius(&Token::new("2.5")), Ok(2.5));
    assert_eq!(theme.radius(&Token::new("radius.sm")), Ok(theme.radius["sm"]));
    for bad in ["-2", "6px", "inf", "radius.nope", "color.accent"] {
        assert!(theme.radius(&Token::new(bad)).is_err(), "{bad}");
    }
}

#[test]
fn text_is_hinted_and_its_coverage_follows_the_scheme_unless_the_theme_names_both() {
    let plain = TextRaster::default();
    assert_eq!(
        Theme::dark().text_raster,
        TextRaster {
            coverage: TextCoverage::Fuller,
            ..plain
        }
    );
    assert_eq!(Theme::light().text_raster, plain);
    assert_eq!(plain.hinting, TextHinting::Smooth);
    let named = load(&dark_with("text_hinting = \"off\"\ntext_coverage = \"linear\"\n")).unwrap();
    assert_eq!(named.theme.text_raster, TextRaster::PLAIN);
    let light = "format = 1\nname = \"t\"\nextends = \"light\"\ntext_coverage = \"fuller\"\n";
    assert_eq!(load(light).unwrap().theme.text_raster.coverage, TextCoverage::Fuller);
    assert_eq!(
        codes(load(&dark_with("text_coverage = \"bold\"\n"))),
        vec![Code::MalformedTheme]
    );
    let whole = load(&dark_with("text_position = \"whole\"\n")).unwrap();
    assert_eq!(whole.theme.text_raster.position, TextPosition::Whole);
    assert_eq!(Theme::dark().text_raster.position, TextPosition::Quarter);
    let lifted = load(&dark_with("text_coverage = { lifted = 50 }\n")).unwrap();
    assert_eq!(
        lifted.theme.text_raster.coverage,
        TextCoverage::Lifted(Lift::new(50).unwrap())
    );
    for bad in ["0", "100", "-3"] {
        let file = dark_with(&format!("text_coverage = {{ lifted = {bad} }}\n"));
        assert_eq!(codes(load(&file)), vec![Code::MalformedTheme], "{bad}");
    }
}

#[test]
fn glyph_advances_are_fractional_unless_the_theme_rounds_them_for_every_type_token() {
    let advances = |theme: &Theme| {
        theme
            .typography
            .values()
            .map(|style| style.advances)
            .collect::<Vec<_>>()
    };
    assert!(advances(&Theme::dark()).iter().all(|a| *a == TextAdvances::Fractional));
    let pixel = load(&dark_with("text_advances = \"pixel\"\n")).unwrap().theme;
    assert!(!pixel.typography.is_empty());
    assert!(advances(&pixel).iter().all(|a| *a == TextAdvances::Pixel));
    let json = pixel.to_json().unwrap();
    assert!(json.contains("\"advances\": \"pixel\""), "{json}");
    assert!(!Theme::dark().to_json().unwrap().contains("advances"));
    let child = "format = 1\nname = \"c\"\nextends = \"light\"\ntext_advances = \"pixel\"\n";
    assert!(
        advances(&load(child).unwrap().theme)
            .iter()
            .all(|a| *a == TextAdvances::Pixel)
    );
    assert_eq!(
        codes(load(&dark_with("text_advances = \"subpixel\"\n"))),
        vec![Code::MalformedTheme]
    );
}

#[test]
fn the_focus_ring_is_two_pixels_on_the_edge_unless_the_theme_sets_its_width_and_offset() {
    let default = Theme::dark().focus_ring;
    assert_eq!((default.width, default.offset), (2.0, 0.0));
    assert!(!Theme::dark().to_json().unwrap().contains("\"focus_ring\": {"));
    let m3 = load(&dark_with("focus_ring_width = 3.0\nfocus_ring_offset = 3.5\n"))
        .unwrap()
        .theme;
    assert_eq!((m3.focus_ring.width, m3.focus_ring.offset), (3.0, 3.5));
    load(&dark_with("focus_ring_offset = -1.0\n")).unwrap_err();
}

#[test]
fn a_type_token_is_upright_unless_it_asks_for_italic() {
    let dark = Theme::dark();
    let mut italic: Vec<_> = dark
        .typography
        .iter()
        .filter(|(_, style)| style.italic)
        .map(|(token, _)| token.as_str().to_owned())
        .collect();
    italic.sort();
    assert_eq!(italic, ["emphasis", "strong_emphasis"]);
    let theme = load(&dark_with(
        "[type.quote]\nfamily = \"sans\"\nsize = 14\nline_height = 20\nitalic = true\n",
    ))
    .unwrap()
    .theme;
    assert!(theme.typography(&"type.quote".into()).unwrap().italic);
    assert!(!theme.typography(&"type.body".into()).unwrap().italic);
    assert!(theme.to_json().unwrap().contains("\"italic\": true"));
    assert_eq!(
        codes(load(&dark_with(
            "[type.quote]\nfamily = \"sans\"\nsize = 14\nline_height = 20\nitalic = \"yes\"\n"
        ))),
        vec![Code::MalformedTheme]
    );
}

#[test]
fn optional_lookups_answer_what_the_reporting_ones_answer() {
    let theme = Theme::dark();
    let colors = [
        "color.accent",
        "color.accent/25",
        "color.accent/250",
        "color.nothing",
        "color.nothing/50",
        "#336699",
        "#33669",
        "space.md",
        "color.Accent",
        "accent",
    ];
    for name in colors {
        let token = Token::new(name);
        assert_eq!(theme.optional_color(&token), theme.color(&token).ok(), "{name}");
    }
    for name in ["space.md", "space.scroll_bar", "color.accent", "space"] {
        let token = Token::new(name);
        assert_eq!(theme.optional_space(&token), theme.space(&token).ok(), "{name}");
    }
    for name in ["motion.quick", "motion.nothing", "color.accent"] {
        let token = Token::new(name);
        assert_eq!(theme.optional_motion(&token), theme.motion(&token).ok(), "{name}");
    }
    assert!(theme.optional_color(&Token::new("color.accent/25")).is_some());
    assert!(theme.optional_space(&Token::new("space.md")).is_some());
    assert!(theme.optional_motion(&Token::new("motion.quick")).is_some());
}

#[test]
fn the_high_contrast_theme_keeps_every_text_pair_above_seven_to_one() {
    let theme = Theme::high_contrast();
    for (text, background, _) in zelazo_theme::CONTRAST_PAIRS {
        let ratio = theme.color[zelazo_ir::tokens::short_name(text)]
            .contrast(theme.color[zelazo_ir::tokens::short_name(background)]);
        assert!(ratio >= 7.0, "{text} on {background}: {ratio:.2}");
    }
    assert!(theme.focus_ring.width >= 3.0);
}

#[test]
fn labels_stay_as_legible_under_the_pointer_as_at_rest() {
    for which in zelazo_theme::Builtin::ALL {
        let theme = Theme::builtin(*which);
        for (text, background, least) in zelazo_theme::CONTRAST_PAIRS {
            let (text, background) = (
                zelazo_ir::tokens::short_name(text),
                zelazo_ir::tokens::short_name(background),
            );
            for state in ["-hover", "-pressed"] {
                let Some(shown) = theme.color.get(format!("{background}{state}").as_str()) else {
                    continue;
                };
                let ratio = theme.color[text].contrast(*shown);
                assert!(
                    ratio >= least,
                    "{}: {text} on {background}{state}: {ratio:.2}",
                    theme.name
                );
            }
        }
    }
}

#[test]
fn a_muted_label_stays_legible_on_the_veil_of_a_bare_control() {
    for which in zelazo_theme::Builtin::ALL {
        let theme = Theme::builtin(*which);
        for (veil, ground) in ["ghost-hover", "ghost-pressed"]
            .into_iter()
            .flat_map(|veil| ["background", "surface"].map(|ground| (veil, ground)))
        {
            let (over, under) = (theme.color[veil], theme.color[ground]);
            let share = f32::from(over.a) / f32::from(u8::MAX);
            let mix = |over: u8, under: u8| (f32::from(over) * share + f32::from(under) * (1.0 - share)).round() as u8;
            let shown = Color::rgb(mix(over.r, under.r), mix(over.g, under.g), mix(over.b, under.b));
            let ratio = theme.color["on_surface_muted"].contrast(shown);
            assert!(ratio >= 4.5, "{}: on {veil} over {ground}: {ratio:.2}", theme.name);
        }
    }
}

#[test]
fn a_type_token_names_the_features_of_its_font() {
    let file = |features: &str| {
        let token = format!("[type.clock]\nfamily = \"sans\"\nsize = 20\nline_height = 24\nfeatures = [{features}]\n");
        format!("format = 1\nname = \"clock\"\nextends = \"dark\"\n{token}")
    };
    let theme = load(&file("\"tnum\", \"-liga\"")).unwrap().theme;
    let features = &theme.typography["clock"].features;
    assert_eq!(
        features.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["tnum", "-liga"]
    );
    assert_eq!(theme.typography["clock"].scaled(2.0).features, *features);

    let problems = load(&file("\"tabular\"")).unwrap_err();
    let told = problems.iter().next().unwrap();
    assert_eq!(told.code, Code::MalformedTheme);
    assert!(
        told.message.contains("\"tabular\" is not written as `tnum`"),
        "{}",
        told.message
    );
}
