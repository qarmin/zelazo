//! Which theme the view is built with: one the application fixed, or the light or the dark one as the system's dark
//! mode setting says (egui's `ThemePreference::System`, Slint's `ColorScheme`).

use zelazo_theme::{Color, Scheme, TextScale, Theme, ThemeChoice};

use super::{App, Runtime};

/// What the system said about dark mode, contrast, motion and text size, and the pair of themes to pick from while the
/// application follows it.
#[derive(Default)]
pub(super) struct SystemTheme {
    scheme: Option<Scheme>,
    high_contrast: bool,
    following: Option<Box<ThemeChoice>>,
    accented: bool,
    reduced_motion: bool,
    text_scale: TextScale,
    /// While motion is reduced, text scaled or the accent followed: the theme as it was given, before either.
    given: Option<Box<Theme>>,
}

impl<A: App> Runtime<A> {
    /// Switches the theme and rebuilds the view; the application state, the log and the UI state are untouched.
    pub fn set_theme(&mut self, theme: Theme) {
        self.set_theme_choice(ThemeChoice::from(theme));
    }

    /// A fixed theme, or a pair the system's dark mode setting picks from now on (see [`Runtime::set_system_scheme`]).
    pub fn set_theme_choice(&mut self, choice: ThemeChoice) {
        let theme = choice.pick(self.system.scheme, self.system.high_contrast).clone();
        self.system.accented = choice.follows_accent();
        self.system.following = choice.follows_scheme().then(|| Box::new(choice));
        self.apply_theme(theme);
    }

    /// What the system prefers, as the window hears it (or a test says); a runtime that follows the system switches
    /// to the theme of that scheme.
    pub fn set_system_scheme(&mut self, scheme: Option<Scheme>) {
        if self.system.scheme == scheme {
            return;
        }
        self.system.scheme = scheme;
        self.follow_system();
    }

    /// The system shows high contrast, as the window hears it (or a test says): a runtime that follows the system
    /// switches to its theme for that, if it has one ([`ThemeChoice::with_high_contrast`]).
    pub fn set_high_contrast(&mut self, on: bool) {
        if self.system.high_contrast == on {
            return;
        }
        self.system.high_contrast = on;
        self.follow_system();
    }

    pub fn high_contrast(&self) -> bool {
        self.system.high_contrast
    }

    fn follow_system(&mut self) {
        let (scheme, high_contrast) = (self.system.scheme, self.system.high_contrast);
        let following = self.system.following.as_deref();
        if let Some(theme) = following.map(|choice| choice.pick(scheme, high_contrast).clone()) {
            self.apply_theme(theme);
        }
    }

    /// The accent would take the contrast away.
    fn shows_high_contrast(&self) -> bool {
        let following = self.system.following.as_deref();
        self.system.high_contrast && following.is_some_and(|choice| choice.high_contrast().is_some())
    }

    /// The system's accent color (or a test says so), as [`crate::ViewCx::system_accent`] reads it; the view is built again
    /// when it changes.
    pub fn set_system_accent(&mut self, accent: Option<Color>) {
        if !self.cx.set_system_accent(accent) {
            return;
        }
        self.cx.forget_memos();
        if self.system.accented {
            self.apply_given_theme();
        } else {
            self.rebuild();
        }
    }

    pub fn system_accent(&self) -> Option<Color> {
        self.cx.system_accent()
    }

    pub fn system_scheme(&self) -> Option<Scheme> {
        self.system.scheme
    }

    pub fn follows_system_theme(&self) -> bool {
        self.system.following.is_some()
    }

    /// The system asks for reduced motion (or a test or `ZELAZO_REDUCED_MOTION=1` says so): every motion token of the
    /// theme jumps, now and in every theme set later, until this is turned off again.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        if self.system.reduced_motion == reduced {
            return;
        }
        self.system.reduced_motion = reduced;
        self.apply_given_theme();
    }

    pub fn reduced_motion(&self) -> bool {
        self.system.reduced_motion
    }

    /// The system's text size (or a test or `ZELAZO_TEXT_SCALE` says so): every `type.*` token of the theme is that
    /// much larger, now and in every theme set later; the zoom of the whole interface stays apart.
    pub fn set_text_scale(&mut self, scale: TextScale) {
        if self.system.text_scale == scale {
            return;
        }
        self.system.text_scale = scale;
        self.apply_given_theme();
    }

    pub fn text_scale(&self) -> TextScale {
        self.system.text_scale
    }

    fn apply_given_theme(&mut self) {
        let theme = self
            .system
            .given
            .take()
            .map_or_else(|| self.theme().clone(), |given| *given);
        self.apply_theme(theme);
    }

    fn apply_theme(&mut self, theme: Theme) {
        let takes_accent = self.system.accented && !self.shows_high_contrast();
        let accent = takes_accent.then(|| self.cx.system_accent()).flatten();
        let adjusted = self.system.reduced_motion || self.system.text_scale != TextScale::ONE || self.system.accented;
        self.system.given = adjusted.then(|| Box::new(theme.clone()));
        let theme = match accent {
            Some(accent) => theme.with_accent(accent),
            None => theme,
        };
        let theme = if self.system.reduced_motion {
            theme.without_motion()
        } else {
            theme
        };
        let theme = theme.with_text_scale(self.system.text_scale);
        let theme = theme.with_nested(&self.cx.palettes());
        self.theme_revision += 1;
        for surface in &mut self.windows.others {
            surface.set_theme(&theme);
        }
        self.cx = self.cx.with_theme(theme);
        self.rebuild();
    }

    /// A view named a theme for a subtree that the window's theme does not carry yet: the theme gets it and the views
    /// are built again in it.
    pub(super) fn nest_new_palettes(&mut self) -> bool {
        let Some(palettes) = self.cx.take_new_palettes() else {
            return false;
        };
        let theme = self.theme().clone().with_nested(&palettes);
        self.theme_revision += 1;
        for surface in &mut self.windows.others {
            surface.set_theme(&theme);
        }
        self.cx = self.cx.with_theme(theme);
        true
    }
}
