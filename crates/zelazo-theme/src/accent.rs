//! A theme with another accent: the colors that follow the accent are derived from the seed the way `shades` derives
//! them in a theme file.

use crate::{
    Color, Scheme, Theme,
    oklch::{lighter, lightness, mix},
};

const NEAR_WHITE: f32 = 0.8;
const HOVER_STEP: f32 = 0.05;
const HOVER_STEP_NEAR_WHITE: f32 = -0.03;
const PRESSED_STEP: f32 = -0.06;
const FOCUS_RING_STEP: f32 = 0.1;
const SELECTION_SHARE: f32 = 0.35;
const TEXT_ON_LIGHT: Color = Color::rgba(0x0b, 0x10, 0x20, 0xff);
const TEXT_ON_DARK: Color = Color::rgba(0xff, 0xff, 0xff, 0xff);

impl Theme {
    /// The theme with `accent` as its accent color: `accent-hover`, `accent-pressed`, `on_accent` (the more legible of
    /// near black and white), `focus_ring` and `selection` follow it. What the OS accent (`ViewCx::system_accent`) or
    /// an application's brand color is applied with.
    #[must_use]
    pub fn with_accent(mut self, accent: Color) -> Self {
        let hover_step = if lightness(accent) > NEAR_WHITE {
            HOVER_STEP_NEAR_WHITE
        } else {
            HOVER_STEP
        };
        let ring_step = match self.scheme {
            Scheme::Dark => FOCUS_RING_STEP,
            Scheme::Light => -FOCUS_RING_STEP,
        };
        let on_accent = if accent.contrast(TEXT_ON_LIGHT) >= accent.contrast(TEXT_ON_DARK) {
            TEXT_ON_LIGHT
        } else {
            TEXT_ON_DARK
        };
        self.color.insert("accent".into(), accent);
        self.color.insert("accent-hover".into(), lighter(accent, hover_step));
        self.color
            .insert("accent-pressed".into(), lighter(accent, PRESSED_STEP));
        self.color.insert("on_accent".into(), on_accent);
        self.color.insert("focus_ring".into(), lighter(accent, ring_step));
        if let Some(background) = self.color.get("background").copied() {
            let selection = mix(background, accent, SELECTION_SHARE);
            self.color.insert("selection".into(), selection);
            self.color.insert("surface-selected".into(), selection);
            self.color
                .insert("surface-selected-hover".into(), lighter(selection, HOVER_STEP));
            self.color
                .insert("surface-selected-pressed".into(), lighter(selection, PRESSED_STEP));
        }
        self
    }
}
