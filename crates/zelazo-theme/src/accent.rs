//! A theme with another accent: the colors that follow the accent are derived from the seed, near those `shades` gives
//! it in a theme file.

use crate::{
    Color, Scheme, Theme,
    oklch::{lighter, lightness, mix},
};

const NEAR_WHITE: f32 = 0.8;
const HOVER_STEP: f32 = 0.05;
const HOVER_STEP_NEAR_WHITE: f32 = -0.03;
const PRESSED_STEP: f32 = -0.06;
const HOVER_STEP_UNDER_WHITE: f32 = -0.035;
const PRESSED_STEP_UNDER_WHITE: f32 = -0.08;
const FOCUS_RING_STEP: f32 = 0.1;
const SELECTION_SHARE: f32 = 0.35;
const READABLE_CONTRAST: f64 = 4.5;
const READABLE_STEP: f32 = 0.02;
const READABLE_STEPS: usize = 50;
const TEXT_ON_LIGHT: Color = Color::rgba(0x0b, 0x10, 0x20, 0xff);
const TEXT_ON_DARK: Color = Color::rgba(0xff, 0xff, 0xff, 0xff);

/// `text` moved by `step` in lightness until it can be read on `ground`, or as far as the lightness goes.
fn readable(text: Color, ground: Color, step: f32) -> Color {
    let mut shown = text;
    for _ in 0..READABLE_STEPS {
        if shown.contrast(ground) >= READABLE_CONTRAST {
            break;
        }
        shown = lighter(shown, step);
    }
    shown
}

impl Theme {
    /// The theme with `accent` as its accent color: `accent-hover`, `accent-pressed`, `on_accent` (the more legible of
    /// near black and white), `focus_ring` and `selection` follow it. Under the pointer an accent with a white label gets
    /// darker, so that the label stays as legible as at rest. What the OS accent (`ViewCx::system_accent`) or
    /// an application's brand color is applied with.
    #[must_use]
    pub fn with_accent(mut self, accent: Color) -> Self {
        let ring_step = match self.scheme {
            Scheme::Dark => FOCUS_RING_STEP,
            Scheme::Light => -FOCUS_RING_STEP,
        };
        let on_accent = if accent.contrast(TEXT_ON_LIGHT) >= accent.contrast(TEXT_ON_DARK) {
            TEXT_ON_LIGHT
        } else {
            TEXT_ON_DARK
        };
        let (hover_step, pressed_step) = if on_accent == TEXT_ON_DARK {
            (HOVER_STEP_UNDER_WHITE, PRESSED_STEP_UNDER_WHITE)
        } else if lightness(accent) > NEAR_WHITE {
            (HOVER_STEP_NEAR_WHITE, PRESSED_STEP)
        } else {
            (HOVER_STEP, PRESSED_STEP)
        };
        self.color.insert("accent".into(), accent);
        self.color.insert("accent-hover".into(), lighter(accent, hover_step));
        self.color
            .insert("accent-pressed".into(), lighter(accent, pressed_step));
        self.color.insert("on_accent".into(), on_accent);
        self.color.insert("accent_text".into(), accent);
        self.color
            .insert("accent_text-hover".into(), lighter(accent, hover_step));
        self.color
            .insert("accent_text-pressed".into(), lighter(accent, pressed_step));
        self.color.insert("focus_ring".into(), lighter(accent, ring_step));
        if let Some(background) = self.color.get("background").copied() {
            let selection = mix(background, accent, SELECTION_SHARE);
            self.color.insert("selection".into(), selection);
            let away = match self.scheme {
                Scheme::Dark => READABLE_STEP,
                Scheme::Light => -READABLE_STEP,
            };
            self.color
                .insert("accent_text-selected".into(), readable(accent, selection, away));
            self.color.insert("surface-selected".into(), selection);
            self.color
                .insert("surface-selected-hover".into(), lighter(selection, HOVER_STEP));
            self.color
                .insert("surface-selected-pressed".into(), lighter(selection, PRESSED_STEP));
        }
        self
    }
}
