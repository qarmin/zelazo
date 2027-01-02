//! The theme a harness shows: fixed or following the system's dark mode, and the system's reduced motion setting.

use zelazo_app::ThemeChoice;
use zelazo_theme::{Scheme, TextScale, Theme};

use crate::{cause::Reason, harness::HarnessCore};

impl HarnessCore {
    /// The application's code changed under it (a hot patch): its views are built anew.
    pub fn code_changed(&mut self) {
        self.runtime.code_changed();
        self.dirty.add(Reason::Settings);
    }

    #[must_use]
    pub fn theme(mut self, theme: Theme) -> Self {
        self.set_theme(theme);
        self
    }

    #[must_use]
    pub fn theme_choice(mut self, choice: ThemeChoice) -> Self {
        self.set_theme_choice(choice);
        self
    }

    /// Switches the theme; state, log and UI state stay, the view is rebuilt.
    pub fn set_theme(&mut self, theme: Theme) {
        self.set_theme_choice(theme.into());
    }

    /// A fixed theme, or a light and a dark one that the system's dark mode setting picks from.
    pub fn set_theme_choice(&mut self, choice: ThemeChoice) {
        self.runtime.set_theme_choice(choice);
        self.dirty.add(Reason::Settings);
    }

    /// The system's high contrast setting: an application that follows the system shows its theme for that while it is on.
    pub fn set_high_contrast(&mut self, on: bool) {
        self.runtime.set_high_contrast(on);
        self.dirty.add(Reason::Settings);
    }

    /// The system's reduced motion setting: every motion of the theme jumps while it is on.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.runtime.set_reduced_motion(reduced);
        self.dirty.add(Reason::Settings);
    }

    /// The system's text size: every `type.*` token of the theme is that much larger while it is not one.
    pub fn set_text_scale(&mut self, scale: TextScale) {
        self.runtime.set_text_scale(scale);
        self.dirty.add(Reason::Settings);
    }

    /// Every text a third longer and accented, as a translation may be, for an application without translations too.
    pub fn set_longer_texts(&mut self, longer: bool) {
        self.runtime.set_longer_texts(longer);
        self.dirty.add(Reason::Settings);
    }

    /// Which way the views of every window run where they do not say it themselves ([`zelazo_app::ViewCx::directed`]).
    pub fn set_direction(&mut self, direction: zelazo_ir::WritingDirection) {
        self.runtime.set_direction(direction);
        self.dirty.add(Reason::Settings);
    }

    /// The system's accent color, as `ViewCx::system_accent` reads it.
    pub fn set_system_accent(&mut self, accent: Option<zelazo_theme::Color>) {
        self.runtime.set_system_accent(accent);
        self.dirty.add(Reason::Settings);
    }

    /// What the system prefers, as a window hears it; a harness that follows the system switches its theme.
    pub fn set_system_scheme(&mut self, scheme: Option<Scheme>) {
        self.runtime.set_system_scheme(scheme);
        self.dirty.add(Reason::Settings);
    }
}
