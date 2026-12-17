use jni::{
    jni_sig, jni_str,
    objects::{JObject, JValue},
};

use crate::{activity::Android, error::AndroidError};

const ACTION_VIEW: &str = "android.intent.action.VIEW";
const ACTION_SEND: &str = "android.intent.action.SEND";
const MIME_TEXT: &str = "text/plain";
const EXTRA_TEXT: &str = "android.intent.extra.TEXT";

impl Android {
    /// Opens `url` in the app Android picks for it (a browser for http, the mail app for mailto).
    pub fn open_url(&self, url: &str) -> Result<(), AndroidError> {
        self.with(|env, activity| {
            let text = env.new_string(url)?;
            let uri = env
                .call_static_method(
                    jni_str!("android/net/Uri"),
                    jni_str!("parse"),
                    jni_sig!((uri: java.lang.String) -> android.net.Uri),
                    &[JValue::Object(&text)],
                )?
                .l()?;
            let action = env.new_string(ACTION_VIEW)?;
            let intent = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!((action: java.lang.String, uri: android.net.Uri) -> void),
                &[JValue::Object(&action), JValue::Object(&uri)],
            )?;
            env.call_method(
                activity,
                jni_str!("startActivity"),
                jni_sig!((intent: android.content.Intent) -> void),
                &[JValue::Object(&intent)],
            )?;
            Ok(())
        })
    }

    /// Opens the system share sheet with `text`, so the user picks the app to send it to.
    pub fn share_text(&self, text: &str) -> Result<(), AndroidError> {
        self.with(|env, activity| {
            let action = env.new_string(ACTION_SEND)?;
            let intent = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!((action: java.lang.String) -> void),
                &[JValue::Object(&action)],
            )?;
            let mime = env.new_string(MIME_TEXT)?;
            env.call_method(
                &intent,
                jni_str!("setType"),
                jni_sig!((mime: java.lang.String) -> android.content.Intent),
                &[JValue::Object(&mime)],
            )?;
            let key = env.new_string(EXTRA_TEXT)?;
            let value = env.new_string(text)?;
            env.call_method(
                &intent,
                jni_str!("putExtra"),
                jni_sig!((name: java.lang.String, value: java.lang.CharSequence) -> android.content.Intent),
                &[JValue::Object(&key), JValue::Object(&value)],
            )?;
            let chooser = env
                .call_static_method(
                    jni_str!("android/content/Intent"),
                    jni_str!("createChooser"),
                    jni_sig!((target: android.content.Intent, title: java.lang.CharSequence) -> android.content.Intent),
                    &[JValue::Object(&intent), JValue::Object(&JObject::null())],
                )?
                .l()?;
            env.call_method(
                activity,
                jni_str!("startActivity"),
                jni_sig!((intent: android.content.Intent) -> void),
                &[JValue::Object(&chooser)],
            )?;
            Ok(())
        })
    }
}
