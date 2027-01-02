//! The settings of the XDG desktop portal: those of every desktop, and what GNOME says besides them.

use futures_lite::StreamExt;
use zbus::{Connection, OwnedVariant, Proxy, Variant};
use zelazo_theme::{Color, Scheme, TextScale};

use super::Preference;

const APPEARANCE: &str = "org.freedesktop.appearance";
const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";
const GNOME_ACCESS: &str = "org.gnome.desktop.a11y.interface";
const GNOME_MOUSE: &str = "org.gnome.desktop.peripherals.mouse";

/// One place a setting is kept in, and how it is read; `None` for a value that says nothing.
#[derive(Debug)]
struct Source {
    namespace: &'static str,
    key: &'static str,
    read: fn(&Variant<'_>) -> Option<Preference>,
}

const fn source(namespace: &'static str, key: &'static str, read: fn(&Variant<'_>) -> Option<Preference>) -> Source {
    Source { namespace, key, read }
}

/// The sources of each setting; the first one the portal knows is followed.
const SETTINGS: &[&[Source]] = &[
    &[source(APPEARANCE, "color-scheme", |value| {
        Some(Preference::Scheme(scheme_of(value)))
    })],
    &[
        source(APPEARANCE, "contrast", |value| {
            Some(Preference::HighContrast(is_one(value)))
        }),
        source(GNOME_ACCESS, "high-contrast", |value| {
            switch(value).map(Preference::HighContrast)
        }),
    ],
    &[
        source(APPEARANCE, "reduced-motion", |value| {
            Some(Preference::ReducedMotion(is_one(value)))
        }),
        source(GNOME_INTERFACE, "enable-animations", |value| {
            switch(value).map(|animated| Preference::ReducedMotion(!animated))
        }),
    ],
    &[source(APPEARANCE, "accent-color", |value| {
        Some(Preference::Accent(accent_of(value)))
    })],
    // GNOME's "Large Text" and the text scaling of its tweaks.
    &[source(GNOME_INTERFACE, "text-scaling-factor", |value| {
        text_scale_of(value).map(Preference::TextScale)
    })],
    &[source(GNOME_INTERFACE, "cursor-blink", |value| {
        switch(value).map(Preference::CaretBlinks)
    })],
    // GNOME's is the time of on and off together.
    &[source(GNOME_INTERFACE, "cursor-blink-time", |value| {
        milliseconds(value).map(|both| Preference::CaretPeriod((both / 2).max(1)))
    })],
    &[source(GNOME_MOUSE, "double-click", |value| {
        milliseconds(value).map(Preference::DoubleClick)
    })],
];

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
    let mut followed: Vec<&Source> = Vec::new();
    for sources in SETTINGS {
        let first = followed.len();
        for source in *sources {
            followed.push(source);
            let value = settings
                .call::<_, _, OwnedVariant>("ReadOne", &(source.namespace, source.key))
                .await;
            if let Ok(value) = value {
                followed.truncate(first);
                followed.push(source);
                if let Some(preference) = (source.read)(&value) {
                    tell(preference);
                }
                break;
            }
        }
    }
    while let Some(message) = changes.next().await {
        let Ok((namespace, key, value)) = message.body().deserialize::<(String, String, OwnedVariant)>() else {
            continue;
        };
        let changed = followed
            .iter()
            .find(|source| source.namespace == namespace && source.key == key);
        if let Some(preference) = changed.and_then(|source| (source.read)(&value)) {
            tell(preference);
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
fn scheme_of(value: &Variant<'_>) -> Option<Scheme> {
    match unwrapped(value) {
        Variant::U32(1) => Some(Scheme::Dark),
        Variant::U32(2) => Some(Scheme::Light),
        _ => None,
    }
}

/// The portal's `reduced-motion` and `contrast`: 1 asks for it, anything else says nothing.
fn is_one(value: &Variant<'_>) -> bool {
    matches!(unwrapped(value), Variant::U32(1))
}

fn switch(value: &Variant<'_>) -> Option<bool> {
    match unwrapped(value) {
        Variant::Bool(on) => Some(*on),
        _ => None,
    }
}

fn milliseconds(value: &Variant<'_>) -> Option<u64> {
    match unwrapped(value) {
        Variant::I32(time) => u64::try_from(*time).ok().filter(|time| *time > 0),
        _ => None,
    }
}

/// The portal's `accent-color`: red, green and blue in 0 to 1; a value outside that range means no accent.
fn accent_of(value: &Variant<'_>) -> Option<Color> {
    let (red, green, blue) = <(f64, f64, f64)>::try_from(unwrapped(value).try_clone().ok()?).ok()?;
    let channel = |value: f64| (0.0..=1.0).contains(&value).then(|| (value * 255.0).round() as u8);
    Some(Color::rgb(channel(red)?, channel(green)?, channel(blue)?))
}

fn text_scale_of(value: &Variant<'_>) -> Option<TextScale> {
    match unwrapped(value) {
        Variant::F64(scale) => TextScale::new(*scale as f32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(key: &str, value: impl Into<Variant<'static>>) -> Option<Preference> {
        let mut sources = SETTINGS.iter().copied().flatten();
        let source = sources.find(|source| source.key == key).expect("a known key");
        (source.read)(&value.into())
    }

    #[test]
    fn the_portal_values_name_a_scheme_and_the_switches() {
        let scheme = |value: u32| read("color-scheme", value);
        assert_eq!(scheme(1), Some(Preference::Scheme(Some(Scheme::Dark))));
        assert_eq!(scheme(2), Some(Preference::Scheme(Some(Scheme::Light))));
        assert_eq!(scheme(0), Some(Preference::Scheme(None)));
        assert_eq!(read("color-scheme", "dark"), Some(Preference::Scheme(None)));
        let wrapped = Variant::Variant(Box::new(Variant::U32(2)));
        assert_eq!(scheme_of(&wrapped), Some(Scheme::Light));
        assert_eq!(read("contrast", 1_u32), Some(Preference::HighContrast(true)));
        assert_eq!(read("contrast", 0_u32), Some(Preference::HighContrast(false)));
        assert_eq!(read("high-contrast", true), Some(Preference::HighContrast(true)));
        assert_eq!(read("reduced-motion", 1_u32), Some(Preference::ReducedMotion(true)));
        assert_eq!(read("enable-animations", true), Some(Preference::ReducedMotion(false)));
        assert_eq!(read("enable-animations", false), Some(Preference::ReducedMotion(true)));
        assert_eq!(read("cursor-blink", false), Some(Preference::CaretBlinks(false)));
    }

    #[test]
    fn the_portal_values_name_times_a_size_and_an_accent() {
        assert_eq!(read("cursor-blink-time", 1200), Some(Preference::CaretPeriod(600)));
        assert_eq!(read("double-click", 900), Some(Preference::DoubleClick(900)));
        assert_eq!(read("double-click", 0), None);
        assert_eq!(read("double-click", -5), None);
        assert_eq!(read("double-click", "400"), None);
        let scale = |value: f64| text_scale_of(&Variant::F64(value)).map(TextScale::get);
        assert_eq!(scale(1.25), Some(1.25));
        assert_eq!(scale(9.0), Some(TextScale::MAX));
        assert_eq!(text_scale_of(&Variant::U32(1)), None);
        let accent = |color: (f64, f64, f64)| accent_of(&Variant::from(color));
        assert_eq!(accent((1.0, 0.0, 0.5)), Some(Color::rgb(255, 0, 128)));
        assert_eq!(accent((-1.0, -1.0, -1.0)), None);
        assert_eq!(accent_of(&Variant::U32(1)), None);
    }
}
