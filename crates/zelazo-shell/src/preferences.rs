//! What the desktop says the user prefers: dark or light, contrast, motion, the size of text, how the caret blinks and how
//! slow a double click may be. Read from the XDG desktop portal over D-Bus on Linux (feature `system-preferences`), now
//! and whenever it changes; on Windows from the system at the start and when a window gets the keyboard, on macOS at the
//! start.

#[cfg(any(target_os = "macos", test))]
mod macos;
#[cfg(all(feature = "system-preferences", target_os = "linux"))]
mod portal;
#[cfg(windows)]
mod win32;

#[cfg(windows)]
pub(crate) use win32::read_now;
use zelazo_ir::WritingDirection;
use zelazo_theme::{Color, Scheme, TextScale};

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    not(all(feature = "system-preferences", target_os = "linux")),
    expect(
        dead_code,
        reason = "only the portal tells every preference, Windows and macOS tell some"
    )
)]
pub(crate) enum Preference {
    Scheme(Option<Scheme>),
    ReducedMotion(bool),
    TextScale(TextScale),
    Accent(Option<Color>),
    HighContrast(bool),
    /// Whether the text caret blinks at all.
    CaretBlinks(bool),
    /// How long the caret is on and then off, in milliseconds.
    CaretPeriod(u64),
    /// How many milliseconds after a press another one makes it a double click.
    DoubleClick(u64),
    /// Whether the pointer is hidden while the user types.
    #[cfg(windows)]
    TypingHidesPointer(bool),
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
        .name("zelazo-prefer".to_owned())
        .spawn(move || {
            tell(Preference::Accent(crate::accent_native::read()));
            #[cfg(target_os = "macos")]
            macos::read(&tell);
        });
    if let Err(error) = spawned {
        log::warn!("no thread to read the user's preferences: {error}");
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
    forced("ZELAZO_REDUCED_MOTION")
}

/// `ZELAZO_HIGH_CONTRAST=1` or `0`: the setting forced whatever the system says.
pub(crate) fn forced_high_contrast() -> Option<bool> {
    forced("ZELAZO_HIGH_CONTRAST")
}

fn forced(variable: &str) -> Option<bool> {
    match std::env::var(variable).as_deref() {
        Ok("1") => Some(true),
        Ok("0") => Some(false),
        _ => None,
    }
}
