//! What the desktop says the user prefers: dark or light, reduced motion and the size of text, read from the XDG desktop portal over
//! D-Bus on Linux (feature `system-preferences`), now and whenever it changes.

use zelazo_ir::WritingDirection;
use zelazo_theme::{Color, Scheme, TextScale};

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    not(all(feature = "system-preferences", target_os = "linux")),
    expect(
        dead_code,
        reason = "only the portal tells every preference, Windows and macOS tell the accent"
    )
)]
pub(crate) enum Preference {
    Scheme(Option<Scheme>),
    ReducedMotion(bool),
    TextScale(TextScale),
    Accent(Option<Color>),
}

/// Calls `tell` with what the portal reports and again on every change; the reading runs on a thread of its own.
#[cfg(all(feature = "system-preferences", target_os = "linux"))]
pub(crate) fn watch(tell: impl Fn(Preference) + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("zelazo-portal".to_owned())
        .spawn(move || {
            if let Err(error) = portal::listen(&tell) {
                log::info!("the desktop portal does not tell the user's preferences: {error}");
            }
        });
    if let Err(error) = spawned {
        log::warn!("no thread to read the user's preferences: {error}");
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn watch(tell: impl Fn(Preference) + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("zelazo-accent".to_owned())
        .spawn(move || tell(Preference::Accent(crate::accent_native::read())));
    if let Err(error) = spawned {
        log::warn!("no thread to read the system accent: {error}");
    }
}

#[cfg(not(any(
    all(feature = "system-preferences", target_os = "linux"),
    windows,
    target_os = "macos"
)))]
pub(crate) fn watch(tell: impl Fn(Preference) + Send + 'static) {
    drop(tell);
}

pub(crate) fn scheme_of(theme: winit::window::Theme) -> Scheme {
    match theme {
        winit::window::Theme::Light => Scheme::Light,
        winit::window::Theme::Dark => Scheme::Dark,
    }
}

/// What the environment says of a run without a window (`ZELAZO_FONTS`, `ZELAZO_TEXT_SCALE`, `ZELAZO_DIRECTION`), so
/// that it shows the texts a window would. The runs of [`crate::cli`] do it themselves; an application calls it for a
/// picture it takes on its own.
pub fn apply_environment(harness: &mut zelazo_test::HarnessCore) {
    crate::fonts::load_from_env(harness);
    if let Some(scale) = forced_text_scale() {
        harness.set_text_scale(scale);
    }
    if let Some(direction) = forced_direction() {
        harness.set_direction(direction);
    }
}

/// `ZELAZO_DIRECTION=rtl`: the views run from the right where they do not say it themselves.
pub(crate) fn forced_direction() -> Option<WritingDirection> {
    let text = std::env::var("ZELAZO_DIRECTION").ok()?;
    let direction = serde_json::from_value(text.as_str().into()).ok();
    if direction.is_none() {
        log::warn!("ZELAZO_DIRECTION={text} is neither ltr nor rtl");
    }
    direction
}

/// `ZELAZO_TEXT_SCALE=1.25`: the size of text forced whatever the system says.
pub(crate) fn forced_text_scale() -> Option<TextScale> {
    let text = std::env::var("ZELAZO_TEXT_SCALE").ok()?;
    let scale = text.parse::<f32>().ok().and_then(TextScale::new);
    if scale.is_none() {
        log::warn!("ZELAZO_TEXT_SCALE={text} is not a number");
    }
    scale
}

/// The font size the user chose in the Android settings; read again whenever the app returns, as it can change in the
/// background (the activity declares `fontScale` among its `configChanges`, so no restart tells the app).
#[cfg(target_os = "android")]
pub(crate) fn android_text_scale() -> Option<TextScale> {
    jni_high::android::device::font_scale().ok().and_then(TextScale::new)
}

#[cfg(not(target_os = "android"))]
pub(crate) fn android_text_scale() -> Option<TextScale> {
    None
}

/// `ZELAZO_REDUCED_MOTION=1` or `0`: the setting forced whatever the system says.
pub(crate) fn forced_reduced_motion() -> Option<bool> {
    match std::env::var("ZELAZO_REDUCED_MOTION").as_deref() {
        Ok("1") => Some(true),
        Ok("0") => Some(false),
        _ => None,
    }
}

#[cfg(all(feature = "system-preferences", target_os = "linux"))]
mod portal {
    use futures_lite::StreamExt;
    use zbus::{Connection, OwnedVariant, Proxy, Variant};
    use zelazo_theme::{Color, Scheme, TextScale};

    use super::Preference;

    const APPEARANCE: &str = "org.freedesktop.appearance";
    const COLOR_SCHEME: &str = "color-scheme";
    const REDUCED_MOTION: &str = "reduced-motion";
    const ACCENT_COLOR: &str = "accent-color";
    /// What GNOME says where the portal has no `reduced-motion` yet.
    const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";
    const ENABLE_ANIMATIONS: &str = "enable-animations";
    /// GNOME's "Large Text" and the text scaling of its tweaks.
    const TEXT_SCALING: &str = "text-scaling-factor";

    pub(super) fn listen(tell: &dyn Fn(Preference)) -> zbus::Result<()> {
        zbus::block_on(listen_async(tell))
    }

    async fn listen_async(tell: &dyn Fn(Preference)) -> zbus::Result<()> {
        let connection = Connection::session().await?;
        let settings = Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )
        .await?;
        // Subscribed before reading, so a change between the two is not lost.
        let mut changes = settings.receive_signal("SettingChanged").await?;
        let read = async |namespace: &str, key: &str| {
            settings
                .call::<_, _, OwnedVariant>("ReadOne", &(namespace, key))
                .await
                .ok()
        };
        tell(Preference::Scheme(
            read(APPEARANCE, COLOR_SCHEME).await.and_then(|value| scheme_of(&value)),
        ));
        let portal_motion = read(APPEARANCE, REDUCED_MOTION).await;
        let has_portal_motion = portal_motion.is_some();
        let motion = match portal_motion {
            Some(value) => reduced_of(&value),
            None => read(GNOME_INTERFACE, ENABLE_ANIMATIONS)
                .await
                .is_some_and(|value| animations_off(&value)),
        };
        tell(Preference::ReducedMotion(motion));
        tell(Preference::Accent(
            read(APPEARANCE, ACCENT_COLOR).await.and_then(|value| accent_of(&value)),
        ));
        if let Some(scale) = read(GNOME_INTERFACE, TEXT_SCALING)
            .await
            .and_then(|value| text_scale_of(&value))
        {
            tell(Preference::TextScale(scale));
        }
        while let Some(message) = changes.next().await {
            let Ok((namespace, key, value)) = message.body().deserialize::<(String, String, OwnedVariant)>() else {
                continue;
            };
            match (namespace.as_str(), key.as_str()) {
                (APPEARANCE, COLOR_SCHEME) => tell(Preference::Scheme(scheme_of(&value))),
                (APPEARANCE, ACCENT_COLOR) => tell(Preference::Accent(accent_of(&value))),
                (APPEARANCE, REDUCED_MOTION) => tell(Preference::ReducedMotion(reduced_of(&value))),
                (GNOME_INTERFACE, ENABLE_ANIMATIONS) if !has_portal_motion => {
                    tell(Preference::ReducedMotion(animations_off(&value)));
                }
                (GNOME_INTERFACE, TEXT_SCALING) => {
                    if let Some(scale) = text_scale_of(&value) {
                        tell(Preference::TextScale(scale));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Some portals wrap a value in one more variant.
    fn unwrapped<'a>(value: &'a Variant<'a>) -> &'a Variant<'a> {
        match value {
            Variant::Variant(inner) => unwrapped(inner),
            other => other,
        }
    }

    /// The portal's `color-scheme`: 1 prefers dark, 2 prefers light, 0 says nothing.
    pub(super) fn scheme_of(value: &Variant<'_>) -> Option<Scheme> {
        match unwrapped(value) {
            Variant::U32(1) => Some(Scheme::Dark),
            Variant::U32(2) => Some(Scheme::Light),
            _ => None,
        }
    }

    /// The portal's `reduced-motion`: 1 asks for less motion, anything else says nothing.
    pub(super) fn reduced_of(value: &Variant<'_>) -> bool {
        matches!(unwrapped(value), Variant::U32(1))
    }

    pub(super) fn animations_off(value: &Variant<'_>) -> bool {
        matches!(unwrapped(value), Variant::Bool(false))
    }

    /// The portal's `accent-color`: red, green and blue in 0 to 1; a value outside that range means no accent.
    pub(super) fn accent_of(value: &Variant<'_>) -> Option<Color> {
        let (red, green, blue) = <(f64, f64, f64)>::try_from(unwrapped(value).try_clone().ok()?).ok()?;
        let channel = |value: f64| (0.0..=1.0).contains(&value).then(|| (value * 255.0).round() as u8);
        Some(Color::rgb(channel(red)?, channel(green)?, channel(blue)?))
    }

    pub(super) fn text_scale_of(value: &Variant<'_>) -> Option<TextScale> {
        match unwrapped(value) {
            Variant::F64(scale) => TextScale::new(*scale as f32),
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_portal_values_name_a_scheme_and_reduced_motion() {
            assert_eq!(scheme_of(&Variant::U32(1)), Some(Scheme::Dark));
            assert_eq!(scheme_of(&Variant::U32(2)), Some(Scheme::Light));
            assert_eq!(scheme_of(&Variant::U32(0)), None);
            assert_eq!(
                scheme_of(&Variant::Variant(Box::new(Variant::U32(2)))),
                Some(Scheme::Light)
            );
            assert_eq!(scheme_of(&Variant::from("dark")), None);
            assert!(reduced_of(&Variant::U32(1)) && !reduced_of(&Variant::U32(0)));
            assert!(animations_off(&Variant::Bool(false)) && !animations_off(&Variant::Bool(true)));
            assert_eq!(text_scale_of(&Variant::F64(1.25)).map(TextScale::get), Some(1.25));
            assert_eq!(
                text_scale_of(&Variant::F64(9.0)).map(TextScale::get),
                Some(TextScale::MAX)
            );
            assert_eq!(text_scale_of(&Variant::U32(1)), None);
            assert_eq!(
                accent_of(&Variant::from((1.0_f64, 0.0_f64, 0.5_f64))),
                Some(Color::rgb(255, 0, 128))
            );
            assert_eq!(accent_of(&Variant::from((-1.0_f64, -1.0_f64, -1.0_f64))), None);
            assert_eq!(accent_of(&Variant::U32(1)), None);
        }
    }
}
