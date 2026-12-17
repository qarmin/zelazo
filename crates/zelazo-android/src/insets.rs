use jni::{jni_sig, jni_str};

use crate::{activity::Android, error::AndroidError};

/// How much of each edge of the window the system covers (status bar, navigation bar, camera cut-out), in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Insets {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl Android {
    /// The edges the system covers now; all zero before the window has been laid out.
    pub fn insets(&self) -> Result<Insets, AndroidError> {
        self.with(|env, activity| {
            let window = env
                .call_method(
                    activity,
                    jni_str!("getWindow"),
                    jni_sig!(() -> android.view.Window),
                    &[],
                )?
                .l()?;
            let decor = env
                .call_method(
                    &window,
                    jni_str!("getDecorView"),
                    jni_sig!(() -> android.view.View),
                    &[],
                )?
                .l()?;
            let root = env
                .call_method(
                    &decor,
                    jni_str!("getRootWindowInsets"),
                    jni_sig!(() -> android.view.WindowInsets),
                    &[],
                )?
                .l()?;
            if root.is_null() {
                return Ok(Insets::default());
            }
            let mut edge = |name: &jni::strings::JNIStr| -> Result<u32, AndroidError> {
                let pixels = env.call_method(&root, name, jni_sig!(() -> int), &[])?.i()?;
                Ok(u32::try_from(pixels).unwrap_or(0))
            };
            // These four exist on every supported version; the keyboard is only reported from API 30.
            let mut insets = Insets {
                left: edge(jni_str!("getSystemWindowInsetLeft"))?,
                top: edge(jni_str!("getSystemWindowInsetTop"))?,
                right: edge(jni_str!("getSystemWindowInsetRight"))?,
                bottom: edge(jni_str!("getSystemWindowInsetBottom"))?,
            };
            if crate::bars::sdk_version(env)? >= crate::bars::API_INSETS_CONTROLLER {
                insets.bottom = insets.bottom.max(keyboard_height(env, &root)?);
            }
            Ok(insets)
        })
    }
}

/// The height of the soft keyboard when it is shown, 0 when it is hidden or Android is older than 11.
fn keyboard_height(env: &mut jni::Env, root: &jni::objects::JObject) -> Result<u32, AndroidError> {
    let ime = env
        .call_static_method(
            jni_str!("android/view/WindowInsets$Type"),
            jni_str!("ime"),
            jni_sig!(() -> int),
            &[],
        )?
        .i()?;
    let insets = env
        .call_method(
            root,
            jni_str!("getInsets"),
            jni_sig!((types: int) -> android.graphics.Insets),
            &[jni::objects::JValue::Int(ime)],
        )?
        .l()?;
    let bottom = env.get_field(&insets, jni_str!("bottom"), jni_sig!(int))?.i()?;
    Ok(u32::try_from(bottom).unwrap_or(0))
}
