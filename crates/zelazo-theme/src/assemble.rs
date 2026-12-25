use std::collections::BTreeMap;

use zelazo_ir::{Code, DataValue, Diagnostic, Diagnostics, Severity, tokens::short_name};

use crate::{
    color::Color,
    colors::{ColorFailure, color_diagnostic, resolve_colors},
    file::{ElevationDef, FORMAT_VERSION, Motion, ThemeFile, Typography},
    raster::{TextCoverage, TextRaster},
    required::{CONTRAST_PAIRS, REQUIRED},
    theme::{FocusRingLook, Shadow, Theme},
    token::{Category, is_valid_name},
};

#[derive(Debug)]
pub struct Loaded {
    pub theme: Theme,
    pub warnings: Diagnostics,
}

/// Turns a merged theme file into a validated theme, collecting every problem instead of stopping at the first.
pub fn assemble(file: ThemeFile) -> Result<Loaded, Diagnostics> {
    let mut found = Diagnostics::default();
    let Some(scheme) = file.scheme else {
        let message = "the theme has no `scheme`";
        found.push(
            Diagnostic::new(Code::MalformedTheme, message)
                .hint("set `scheme = \"light\"` or `\"dark\"`, or extend a built-in theme"),
        );
        return Err(found);
    };
    check_names(&file, &mut found);
    let color = resolve_colors(&file.color, &file.shades, scheme, &mut found);
    let elevation = resolve_elevations(&file.elevation, &color, &mut found);
    check_numbers(&file, &mut found);
    let stale_states = file.stale_states;
    let mut typography = file.typography;
    if let Some(advances) = file.text_advances {
        for style in typography.values_mut() {
            style.advances = advances;
        }
    }
    let theme = Theme {
        format: FORMAT_VERSION,
        default_motion: file.default_motion.unwrap_or_else(|| "none".to_owned()),
        name: file.name,
        text_raster: TextRaster {
            hinting: file.text_hinting.unwrap_or_default(),
            coverage: file.text_coverage.unwrap_or(TextCoverage::of_scheme(scheme)),
            position: file.text_position.unwrap_or_default(),
        },
        focus_ring: FocusRingLook {
            width: file.focus_ring_width.unwrap_or(FocusRingLook::default().width),
            offset: file.focus_ring_offset.unwrap_or(FocusRingLook::default().offset),
        },
        scheme,
        color,
        space: file.space,
        radius: file.radius,
        elevation,
        typography,
        motion: file.motion,
        text_scale: crate::TextScale::ONE,
        nested: crate::Nested::default(),
    };
    check_required(&theme, &mut found);
    check_default_motion(&theme, &mut found);
    check_contrast(&theme, &mut found);
    for variant in &stale_states {
        let message =
            format!("color.{variant} is the base theme's: its seed is overridden, so the state shows a foreign color");
        found.push(
            Diagnostic::new(Code::StaleStateColor, message)
                .hint("list the seed in `shades`, or override the state color")
                .with("token", DataValue::Text(format!("color.{variant}"))),
        );
    }
    if found.worst() == Some(Severity::Error) {
        Err(found)
    } else {
        Ok(Loaded { theme, warnings: found })
    }
}

fn check_names(file: &ThemeFile, found: &mut Diagnostics) {
    let groups: [(Category, Vec<&String>); 6] = [
        (Category::Color, file.color.keys().collect()),
        (Category::Space, file.space.keys().collect()),
        (Category::Radius, file.radius.keys().collect()),
        (Category::Elevation, file.elevation.keys().collect()),
        (Category::Type, file.typography.keys().collect()),
        (Category::Motion, file.motion.keys().collect()),
    ];
    for (category, names) in groups {
        for name in names.into_iter().filter(|name| !is_valid_name(name)) {
            let message = format!("{}.{name} is not a valid token name", category.prefix());
            found.push(
                Diagnostic::new(Code::InvalidTokenName, message).hint("use lowercase letters, digits, `_` and `-`"),
            );
        }
    }
}

fn resolve_elevations(
    raw: &BTreeMap<String, ElevationDef>,
    colors: &BTreeMap<String, Color>,
    found: &mut Diagnostics,
) -> BTreeMap<String, Shadow> {
    let mut resolved = BTreeMap::new();
    for (name, definition) in raw {
        match shadow_color(&definition.color, colors) {
            Ok(color) => {
                let shadow = Shadow {
                    x: definition.x,
                    y: definition.y,
                    blur: definition.blur,
                    spread: definition.spread,
                    color,
                };
                resolved.insert(name.clone(), shadow);
            }
            Err(failure) => found.push(color_diagnostic(&format!("(elevation.{name}.color)"), &failure)),
        }
    }
    resolved
}

fn shadow_color(text: &str, colors: &BTreeMap<String, Color>) -> Result<Color, ColorFailure> {
    match text.strip_prefix('@') {
        Some(alias) => alias
            .strip_prefix("color.")
            .and_then(|target| colors.get(target))
            .copied()
            .ok_or_else(|| ColorFailure::UnknownAlias(alias.to_owned())),
        None => Color::parse(text).map_err(ColorFailure::Invalid),
    }
}

fn check_numbers(file: &ThemeFile, found: &mut Diagnostics) {
    let non_negative = |category: Category, map: &BTreeMap<String, f32>, found: &mut Diagnostics| {
        for (name, value) in map {
            check_value(category, name, "value", *value, 0.0, found);
        }
    };
    non_negative(Category::Space, &file.space, found);
    for (field, value) in [
        ("focus_ring_width", file.focus_ring_width),
        ("focus_ring_offset", file.focus_ring_offset),
    ] {
        if let Some(value) = value.filter(|value| !value.is_finite() || *value < 0.0) {
            found.push(Diagnostic::new(
                Code::MalformedTheme,
                format!("`{field}` is {value}, it must be 0 or more"),
            ));
        }
    }
    non_negative(Category::Radius, &file.radius, found);
    for (name, shadow) in &file.elevation {
        check_value(Category::Elevation, name, "blur", shadow.blur, 0.0, found);
        for (field, value) in [("x", shadow.x), ("y", shadow.y), ("spread", shadow.spread)] {
            check_value(Category::Elevation, name, field, value, f32::NEG_INFINITY, found);
        }
    }
    for (name, typography) in &file.typography {
        check_typography(name, typography, found);
    }
    for (name, motion) in &file.motion {
        if let Motion::Spring { stiffness, damping } = motion {
            check_value(
                Category::Motion,
                name,
                "stiffness",
                *stiffness,
                f32::MIN_POSITIVE,
                found,
            );
            check_value(Category::Motion, name, "damping", *damping, 0.0, found);
        }
    }
}

fn check_typography(name: &str, typography: &Typography, found: &mut Diagnostics) {
    check_value(Category::Type, name, "size", typography.size, f32::MIN_POSITIVE, found);
    check_value(
        Category::Type,
        name,
        "line_height",
        typography.line_height,
        f32::MIN_POSITIVE,
        found,
    );
    check_value(
        Category::Type,
        name,
        "letter_spacing",
        typography.letter_spacing,
        f32::NEG_INFINITY,
        found,
    );
    if !(1..=1000).contains(&typography.weight) {
        let message = format!("type.{name}.weight is {}, expected 1 to 1000", typography.weight);
        found
            .push(Diagnostic::new(Code::InvalidNumber, message).with("token", DataValue::Text(format!("type.{name}"))));
    }
}

fn check_value(category: Category, name: &str, field: &str, value: f32, minimum: f32, found: &mut Diagnostics) {
    if value.is_finite() && value >= minimum {
        return;
    }
    let message = format!(
        "{}.{name}.{field} is {value}, which is NaN, infinite or below the allowed minimum",
        category.prefix()
    );
    found.push(
        Diagnostic::new(Code::InvalidNumber, message)
            .with("token", DataValue::Text(format!("{}.{name}", category.prefix()))),
    );
}

fn check_required(theme: &Theme, found: &mut Diagnostics) {
    for (category, names) in REQUIRED {
        let present: Vec<&String> = match category {
            Category::Color => theme.color.keys().collect(),
            Category::Space => theme.space.keys().collect(),
            Category::Radius => theme.radius.keys().collect(),
            Category::Elevation => theme.elevation.keys().collect(),
            Category::Type => theme.typography.keys().collect(),
            Category::Motion => theme.motion.keys().collect(),
        };
        for token in names
            .iter()
            .filter(|token| !present.iter().any(|have| *have == short_name(token)))
        {
            let message = format!("the theme does not define {token}");
            let hint = format!(
                "add `{}` to the `[{}]` table or extend a built-in theme with `extends = \"dark\"`",
                short_name(token),
                category.prefix()
            );
            found.push(
                Diagnostic::new(Code::MissingRequiredToken, message)
                    .hint(hint)
                    .with("token", DataValue::Text((*token).to_owned())),
            );
        }
    }
}

fn check_default_motion(theme: &Theme, found: &mut Diagnostics) {
    if !theme.motion.contains_key(&theme.default_motion) {
        let message = format!(
            "default_motion {:?} is not defined in the `[motion]` table",
            theme.default_motion
        );
        found.push(
            Diagnostic::new(Code::UnknownToken, message).hint("point it at a defined motion, for example \"none\""),
        );
    }
}

fn check_contrast(theme: &Theme, found: &mut Diagnostics) {
    for (text, background, minimum) in CONTRAST_PAIRS {
        let (Some(text_color), Some(background_color)) = (
            theme.color.get(short_name(text)),
            theme.color.get(short_name(background)),
        ) else {
            continue;
        };
        let ratio = text_color.contrast(*background_color);
        if ratio < minimum {
            let message =
                format!("{text} on {background} has contrast {ratio:.2}:1, below the WCAG minimum {minimum}:1");
            found.push(
                Diagnostic::new(Code::LowContrast, message)
                    .hint("make the two colors differ more in lightness")
                    .with("ratio", DataValue::Float(ratio))
                    .with("minimum", DataValue::Float(minimum)),
            );
        }
    }
}
