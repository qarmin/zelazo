use zelazo_ir::tokens::{color, elevation, motion, radius, space, typography};

use crate::token::Category;

/// Tokens every widget may rely on; a theme missing one is rejected at load time instead of failing at paint time.
pub const REQUIRED: [(Category, &[&str]); 6] = [
    (Category::Color, color::REQUIRED),
    (Category::Space, space::REQUIRED),
    (Category::Radius, radius::REQUIRED),
    (Category::Elevation, elevation::REQUIRED),
    (Category::Type, typography::REQUIRED),
    (Category::Motion, motion::REQUIRED),
];

/// Text color, background color, minimum WCAG contrast ratio.
pub const CONTRAST_PAIRS: [(&str, &str, f64); 10] = [
    (color::ON_SURFACE, color::SELECTION, 4.5),
    (color::ON_SURFACE, color::SURFACE, 4.5),
    (color::ON_SURFACE, color::BACKGROUND, 4.5),
    (color::ON_SURFACE_MUTED, color::SURFACE, 3.0),
    (color::ON_ACCENT, color::ACCENT, 4.5),
    (color::ON_SECONDARY, color::SECONDARY, 4.5),
    (color::ON_DANGER, color::DANGER, 4.5),
    (color::ON_WARNING, color::WARNING, 4.5),
    (color::ON_SUCCESS, color::SUCCESS, 4.5),
    (color::ON_INFO, color::INFO, 4.5),
];
