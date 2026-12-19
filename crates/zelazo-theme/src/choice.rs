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
    /// The choice inside, with the colors that follow the accent derived from the system's accent color while it
    /// has one (`Theme::with_accent`).
    FollowAccent(Box<Self>),
}

impl ThemeChoice {
    pub fn system(light: Theme, dark: Theme) -> Self {
        Self::System {
            light: Box::new(light),
            dark: Box::new(dark),
        }
    }

    /// This choice, painted with the system's accent color whenever the system has one.
    #[must_use]
    pub fn following_accent(self) -> Self {
        match self {
            Self::FollowAccent(_) => self,
            other => Self::FollowAccent(Box::new(other)),
        }
    }

    pub fn follows_accent(&self) -> bool {
        matches!(self, Self::FollowAccent(_))
    }

    pub fn follows_scheme(&self) -> bool {
        match self {
            Self::Fixed(_) => false,
            Self::System { .. } => true,
            Self::FollowAccent(inner) => inner.follows_scheme(),
        }
    }

    pub fn pick(&self, scheme: Option<Scheme>) -> &Theme {
        match (self, scheme) {
            (Self::FollowAccent(inner), _) => inner.pick(scheme),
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
