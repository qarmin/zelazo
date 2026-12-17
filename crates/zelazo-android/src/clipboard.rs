use jni::{
    jni_sig, jni_str,
    objects::{JObject, JString, JValue},
};

use crate::{activity::Android, error::AndroidError};

const CLIPBOARD_SERVICE: &str = "clipboard";
const CLIP_LABEL: &str = "zelazo";

impl Android {
    /// The text on the clipboard; `None` when it is empty or holds something that is not text.
    pub fn clipboard_text(&self) -> Result<Option<String>, AndroidError> {
        self.with(|env, activity| {
            let manager = clipboard_manager(env, activity)?;
            let clip = env
                .call_method(
                    &manager,
                    jni_str!("getPrimaryClip"),
                    jni_sig!(() -> android.content.ClipData),
                    &[],
                )?
                .l()?;
            if clip.is_null() {
                return Ok(None);
            }
            let count = env
                .call_method(&clip, jni_str!("getItemCount"), jni_sig!(() -> int), &[])?
                .i()?;
            if count < 1 {
                return Ok(None);
            }
            let item = env
                .call_method(
                    &clip,
                    jni_str!("getItemAt"),
                    jni_sig!((index: int) -> android.content.ClipData::Item),
                    &[JValue::Int(0)],
                )?
                .l()?;
            let text = env
                .call_method(
                    &item,
                    jni_str!("coerceToText"),
                    jni_sig!((context: android.content.Context) -> java.lang.CharSequence),
                    &[JValue::Object(activity)],
                )?
                .l()?;
            if text.is_null() {
                return Ok(None);
            }
            let string = env
                .call_method(&text, jni_str!("toString"), jni_sig!(() -> java.lang.String), &[])?
                .l()?;
            let string = env.cast_local::<JString>(string)?;
            Ok(Some(string.try_to_string(env)?))
        })
    }

    pub fn set_clipboard_text(&self, text: &str) -> Result<(), AndroidError> {
        self.with(|env, activity| {
            let manager = clipboard_manager(env, activity)?;
            let label = env.new_string(CLIP_LABEL)?;
            let content = env.new_string(text)?;
            let clip = env
                .call_static_method(
                    jni_str!("android/content/ClipData"),
                    jni_str!("newPlainText"),
                    jni_sig!(
                        (label: java.lang.CharSequence, text: java.lang.CharSequence) -> android.content.ClipData
                    ),
                    &[JValue::Object(&label), JValue::Object(&content)],
                )?
                .l()?;
            env.call_method(
                &manager,
                jni_str!("setPrimaryClip"),
                jni_sig!((clip: android.content.ClipData) -> void),
                &[JValue::Object(&clip)],
            )?;
            Ok(())
        })
    }
}

fn clipboard_manager<'local>(env: &mut jni::Env<'local>, activity: &JObject) -> Result<JObject<'local>, AndroidError> {
    let name = env.new_string(CLIPBOARD_SERVICE)?;
    let manager = env
        .call_method(
            activity,
            jni_str!("getSystemService"),
            jni_sig!((name: java.lang.String) -> java.lang.Object),
            &[JValue::Object(&name)],
        )?
        .l()?;
    if manager.is_null() {
        return Err(AndroidError::Unavailable("clipboard"));
    }
    Ok(manager)
}
