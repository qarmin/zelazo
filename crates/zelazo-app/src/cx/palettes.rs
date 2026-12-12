//! Subtrees in a theme of their own (a dark panel in a light window, a preview of another theme, a window of its own
//! look): the view names the theme, and the runtime lays it over the window's theme for the scene.

use std::collections::BTreeMap;
use std::sync::Arc;

use zelazo_theme::Theme;

use super::ViewCx;
use crate::Element;

/// The themes views have named so far, by name; kept across builds, so a remembered subtree keeps its colors.
#[derive(Debug, Default)]
pub(crate) struct Palettes {
    themes: BTreeMap<String, Theme>,
    changed: bool,
}

impl ViewCx {
    /// Builds a subtree whose colors come from `theme`: the context it builds with has that theme's colors (and the
    /// window's sizes, type and motion), and the scene paints the subtree in them. Themes are told apart by name.
    pub fn themed<Msg>(&self, theme: &Theme, build: impl FnOnce(&Self) -> Element<Msg>) -> Element<Msg> {
        {
            let mut palettes = self.palettes.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if palettes.themes.get(&theme.name) != Some(theme) {
                palettes.themes.insert(theme.name.clone(), theme.clone());
                palettes.changed = true;
            }
        }
        let laid = self
            .theme
            .nested(&theme.name)
            .cloned()
            .unwrap_or_else(|| Arc::new(self.theme.recolored(theme)));
        let inner = Self {
            theme: laid,
            ..self.clone()
        };
        let mut element = build(&inner);
        element.node.style.effects.theme = Some(theme.name.clone());
        element
    }

    /// The themes named so far when one was added or changed since the last call.
    pub(crate) fn take_new_palettes(&self) -> Option<Vec<Theme>> {
        let mut palettes = self.palettes.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        std::mem::take(&mut palettes.changed).then(|| palettes.themes.values().cloned().collect())
    }

    /// Every theme named so far.
    pub(crate) fn palettes(&self) -> Vec<Theme> {
        let palettes = self.palettes.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        palettes.themes.values().cloned().collect()
    }
}
