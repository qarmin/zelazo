//! Themes a subtree of a view takes its colors from (a dark panel in a light window, a preview of another theme), by
//! name, each already laid over the window's theme: colors, shadows, the scheme, the text raster and the focus ring
//! come from it, sizes, spacing, radii, type and motion stay the window's, so the layout does not change.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::Theme;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nested(Arc<BTreeMap<String, Arc<Theme>>>);

impl Theme {
    /// This theme with the colors and the look of `palette`, its sizes and motion kept.
    pub fn recolored(&self, palette: &Self) -> Self {
        Self {
            name: palette.name.clone(),
            scheme: palette.scheme,
            text_raster: palette.text_raster,
            focus_ring: palette.focus_ring,
            color: palette.color.clone(),
            elevation: palette.elevation.clone(),
            nested: Nested::default(),
            ..self.clone()
        }
    }

    /// This theme with `palettes` for subtrees that name them, each recolored over this one.
    #[must_use]
    pub fn with_nested<'a>(mut self, palettes: impl IntoIterator<Item = &'a Self>) -> Self {
        let nested = palettes
            .into_iter()
            .map(|palette| (palette.name.clone(), Arc::new(self.recolored(palette))))
            .collect();
        self.nested = Nested(Arc::new(nested));
        self
    }

    /// The theme a subtree that names `name` takes its colors from.
    pub fn nested(&self, name: &str) -> Option<&Arc<Self>> {
        self.nested.0.get(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nested_theme_has_the_colors_of_its_palette_and_the_sizes_of_the_window() {
        let mut light = Theme::light();
        light.space.insert("md".to_owned(), 99.0);
        let window = light.with_nested([&Theme::dark()]);
        let panel = window.nested("dark").unwrap();
        assert_eq!(panel.color, Theme::dark().color);
        assert_eq!(panel.scheme, Theme::dark().scheme);
        assert_eq!(panel.space["md"], 99.0);
        assert!(window.nested("neon").is_none());
        assert!(panel.nested("dark").is_none(), "no nesting further down");
    }
}
