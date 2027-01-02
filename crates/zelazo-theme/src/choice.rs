use crate::{Scheme, Theme};

/// Which theme a view is built with: one theme, or the light or the dark one as the system's dark mode setting says
/// (egui's `ThemePreference::System`, Slint's `ColorScheme`); a theme file with `[light]` and `[dark]` loads as one.
#[derive(Clone, Debug)]
pub enum ThemeChoice {
    Fixed(Box<Theme>),
    /// The light or the dark theme as the system prefers; the dark one while the system has not said. While the system
    /// shows high contrast, the theme for that, when there is one.
    System {
        light: Box<Theme>,
        dark: Box<Theme>,
        high_contrast: Option<Box<Theme>>,
    },
    /// The choice inside, with the colors that follow the accent derived from the system's accent color while it
    /// has one (`Theme::with_accent`).
    FollowAccent(Box<Self>),
}

impl ThemeChoice {
    /// The built-in pair comes with the built-in theme of high contrast. Another pair may have tokens of its own, which
    /// that theme lacks, so it names one with [`Self::with_high_contrast`].
    pub fn system(light: Theme, dark: Theme) -> Self {
        let builtin = light == Theme::light() && dark == Theme::dark();
        Self::System {
            light: Box::new(light),
            dark: Box::new(dark),
            high_contrast: builtin.then(|| Box::new(Theme::high_contrast())),
        }
    }

    /// The theme shown while the system shows high contrast; a fixed theme stays as it is.
    #[must_use]
    pub fn with_high_contrast(self, theme: Theme) -> Self {
        match self {
            Self::Fixed(_) => self,
            Self::System { light, dark, .. } => Self::System {
                light,
                dark,
                high_contrast: Some(Box::new(theme)),
            },
            Self::FollowAccent(inner) => Self::FollowAccent(Box::new(inner.with_high_contrast(theme))),
        }
    }

    /// The theme for a system that shows high contrast; `None` when this choice has none.
    pub fn high_contrast(&self) -> Option<&Theme> {
        match self {
            Self::Fixed(_) => None,
            Self::System { high_contrast, .. } => high_contrast.as_deref(),
            Self::FollowAccent(inner) => inner.high_contrast(),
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

    /// The theme for a system that prefers `scheme` and shows high contrast or not.
    pub fn pick(&self, scheme: Option<Scheme>, high_contrast: bool) -> &Theme {
        if let Some(theme) = self.high_contrast().filter(|_| high_contrast) {
            return theme;
        }
        match (self, scheme) {
            (Self::FollowAccent(inner), _) => inner.pick(scheme, high_contrast),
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
