use std::path::PathBuf;

use jni::{
    jni_sig, jni_str,
    objects::{JObject, JString},
};

use crate::{activity::Android, error::AndroidError};

impl Android {
    /// The private directory of the app for settings and data; deleted with the app, needs no permission.
    pub fn files_dir(&self) -> Result<PathBuf, AndroidError> {
        self.with(|env, activity| directory(env, activity, jni_str!("getFilesDir")))
    }

    /// The private directory of the app for what can be made again; the system may clear it when it needs room.
    pub fn cache_dir(&self) -> Result<PathBuf, AndroidError> {
        self.with(|env, activity| directory(env, activity, jni_str!("getCacheDir")))
    }
}

fn directory(env: &mut jni::Env, activity: &JObject, getter: &jni::strings::JNIStr) -> Result<PathBuf, AndroidError> {
    let file = env
        .call_method(activity, getter, jni_sig!(() -> java.io.File), &[])?
        .l()?;
    if file.is_null() {
        return Err(AndroidError::Unavailable("private directory"));
    }
    let path = env
        .call_method(
            &file,
            jni_str!("getAbsolutePath"),
            jni_sig!(() -> java.lang.String),
            &[],
        )?
        .l()?;
    let path = env.cast_local::<JString>(path)?;
    Ok(PathBuf::from(path.try_to_string(env)?))
}
