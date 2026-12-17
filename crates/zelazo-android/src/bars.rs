use jni::{
    Env, jni_sig, jni_str,
    objects::{JObject, JValue},
};

use crate::{activity::Android, error::AndroidError};

pub(crate) const API_INSETS_CONTROLLER: i32 = 30;
const API_LIGHT_NAVIGATION_BAR: i32 = 26;
const API_LIGHT_STATUS_BAR: i32 = 23;
const API_NAVIGATION_CONTRAST: i32 = 29;
const APPEARANCE_LIGHT_STATUS_BARS: i32 = 0x8;
const APPEARANCE_LIGHT_NAVIGATION_BARS: i32 = 0x10;
const FLAG_LIGHT_STATUS_BAR: i32 = 0x2000;
const FLAG_LIGHT_NAVIGATION_BAR: i32 = 0x10;
const TRANSPARENT: i32 = 0;

impl Android {
    /// Tells Android what the app draws behind the system bars: with `light` true the clock, battery and navigation
    /// icons turn dark, so they show on a light background; with false they are light for a dark one. The bars
    /// themselves become transparent, so the app's own background is what shows under the icons.
    pub fn set_system_bars_light(&self, light: bool) -> Result<(), AndroidError> {
        self.with(|env, activity| {
            let window = env
                .call_method(
                    activity,
                    jni_str!("getWindow"),
                    jni_sig!(() -> android.view.Window),
                    &[],
                )?
                .l()?;
            let sdk = sdk_version(env)?;
            make_transparent(env, &window, sdk)?;
            if sdk >= API_INSETS_CONTROLLER {
                set_appearance(env, &window, light)
            } else {
                set_visibility_flags(env, &window, sdk, light)
            }
        })
    }
}

pub(crate) fn sdk_version(env: &mut Env) -> Result<i32, AndroidError> {
    Ok(env
        .get_static_field(jni_str!("android/os/Build$VERSION"), jni_str!("SDK_INT"), jni_sig!(int))?
        .i()?)
}

fn make_transparent(env: &mut Env, window: &JObject, sdk: i32) -> Result<(), AndroidError> {
    for setter in [jni_str!("setStatusBarColor"), jni_str!("setNavigationBarColor")] {
        env.call_method(
            window,
            setter,
            jni_sig!((color: int) -> void),
            &[JValue::Int(TRANSPARENT)],
        )?;
    }
    if sdk >= API_NAVIGATION_CONTRAST {
        env.call_method(
            window,
            jni_str!("setNavigationBarContrastEnforced"),
            jni_sig!((enforce: boolean) -> void),
            &[JValue::Bool(false)],
        )?;
    }
    Ok(())
}

fn set_appearance(env: &mut Env, window: &JObject, light: bool) -> Result<(), AndroidError> {
    let controller = env
        .call_method(
            window,
            jni_str!("getInsetsController"),
            jni_sig!(() -> android.view.WindowInsetsController),
            &[],
        )?
        .l()?;
    if controller.is_null() {
        return Err(AndroidError::Unavailable("insets controller"));
    }
    let mask = APPEARANCE_LIGHT_STATUS_BARS | APPEARANCE_LIGHT_NAVIGATION_BARS;
    env.call_method(
        &controller,
        jni_str!("setSystemBarsAppearance"),
        jni_sig!((appearance: int, mask: int) -> void),
        &[JValue::Int(if light { mask } else { 0 }), JValue::Int(mask)],
    )?;
    Ok(())
}

fn set_visibility_flags(env: &mut Env, window: &JObject, sdk: i32, light: bool) -> Result<(), AndroidError> {
    let decor = env
        .call_method(window, jni_str!("getDecorView"), jni_sig!(() -> android.view.View), &[])?
        .l()?;
    let mut flags = 0;
    if sdk >= API_LIGHT_STATUS_BAR {
        flags |= FLAG_LIGHT_STATUS_BAR;
    }
    if sdk >= API_LIGHT_NAVIGATION_BAR {
        flags |= FLAG_LIGHT_NAVIGATION_BAR;
    }
    let current = env
        .call_method(&decor, jni_str!("getSystemUiVisibility"), jni_sig!(() -> int), &[])?
        .i()?;
    let next = if light { current | flags } else { current & !flags };
    env.call_method(
        &decor,
        jni_str!("setSystemUiVisibility"),
        jni_sig!((visibility: int) -> void),
        &[JValue::Int(next)],
    )?;
    Ok(())
}
