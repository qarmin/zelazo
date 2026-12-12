use crate::{Scheme, Theme};

/// Which theme a view is built with: one theme, or the light or the dark one as the system's dark mode setting says
/// (egui's `ThemePreference::System`, Slint's `ColorScheme`); a theme file with `[light]` and `[dark]` loads as one.
#[derive(Clone, Debug)]
pub enum ThemeChoice {
    Fixed(Box<Theme>),
    /// The light or the dark theme as the system prefers; the dark one while the system has not said.
    System {
        light: Box<Theme>,
        dark: Box<Theme>,
    },
}

impl ThemeChoice {
    pub fn system(light: Theme, dark: Theme) -> Self {
        Self::System {
            light: Box::new(light),
            dark: Box::new(dark),
        }
    }

    pub fn pick(&self, scheme: Option<Scheme>) -> &Theme {
        match (self, scheme) {
            (Self::Fixed(theme), _) => theme,
            (Self::System { light, .. }, Some(Scheme::Light)) => light,
            (Self::System { dark, .. }, _) => dark,
        }
    }
}

impl From<Theme> for ThemeChoice {
    fn from(theme: Theme) -> Self {
        Self::Fixed(Box::new(theme))
    }
}
