use jni::{jni_sig, jni_str};

use crate::{activity::Android, error::AndroidError};

impl Android {
    /// The user's preferred language as a BCP 47 tag such as `pl-PL`.
    pub fn locale(&self) -> Result<String, AndroidError> {
        self.with(|env, _activity| {
            let locale = env
                .call_static_method(
                    jni_str!("java/util/Locale"),
                    jni_str!("getDefault"),
                    jni_sig!(() -> java.util.Locale),
                    &[],
                )?
                .l()?;
            let tag = env
                .call_method(
                    &locale,
                    jni_str!("toLanguageTag"),
                    jni_sig!(() -> java.lang.String),
                    &[],
                )?
                .l()?;
            let tag = env.cast_local::<jni::objects::JString>(tag)?;
            Ok(tag.try_to_string(env)?)
        })
    }
}
