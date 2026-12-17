use jni::{jni_sig, jni_str, objects::JValue};

use crate::{activity::Android, error::AndroidError};

const ACTION_VIEW: &str = "android.intent.action.VIEW";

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
}
