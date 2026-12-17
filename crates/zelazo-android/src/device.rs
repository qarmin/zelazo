use jni::{jni_sig, jni_str, objects::JString};

use crate::{activity::Android, error::AndroidError};

/// `Build.HARDWARE` of the Android emulator.
const EMULATOR_HARDWARE: [&str; 2] = ["ranchu", "goldfish"];

impl Android {
    /// `Build.VERSION.SDK_INT`: the API level of the system.
    pub fn sdk_int(&self) -> Result<i32, AndroidError> {
        self.with(|env, _activity| {
            Ok(env
                .get_static_field(jni_str!("android/os/Build$VERSION"), jni_str!("SDK_INT"), jni_sig!(int))?
                .i()?)
        })
    }

    /// Whether this is the Android emulator, where the GPU drivers of the host are not those of a phone.
    pub fn is_emulator(&self) -> Result<bool, AndroidError> {
        self.with(|env, _activity| {
            let hardware = env
                .get_static_field(
                    jni_str!("android/os/Build"),
                    jni_str!("HARDWARE"),
                    jni_sig!(java.lang.String),
                )?
                .l()?;
            let hardware = env.cast_local::<JString>(hardware)?.try_to_string(env)?;
            Ok(EMULATOR_HARDWARE.contains(&hardware.as_str()))
        })
    }
}
