use std::time::Duration;

use jni::{
    jni_sig, jni_str,
    objects::{JObject, JValue},
};

use crate::{activity::Android, error::AndroidError};

const VIBRATOR_SERVICE: &str = "vibrator";
const DEFAULT_AMPLITUDE: i32 = -1;
const HAPTIC_VIRTUAL_KEY: i32 = 1;

impl Android {
    /// Vibrates for `duration` (a short tick of 10-20 ms works as touch feedback). Needs `android.permission.VIBRATE`
    /// in the manifest; without it Android refuses and the error says so.
    pub fn vibrate(&self, duration: Duration) -> Result<(), AndroidError> {
        let millis = i64::try_from(duration.as_millis()).unwrap_or(i64::MAX);
        self.with(|env, activity| {
            let name = env.new_string(VIBRATOR_SERVICE)?;
            let vibrator = env
                .call_method(
                    activity,
                    jni_str!("getSystemService"),
                    jni_sig!((name: java.lang.String) -> java.lang.Object),
                    &[JValue::Object(&name)],
                )?
                .l()?;
            if vibrator.is_null() {
                return Err(AndroidError::Unavailable("vibrator"));
            }
            let effect = one_shot_effect(env, millis)?;
            env.call_method(
                &vibrator,
                jni_str!("vibrate"),
                jni_sig!((effect: android.os.VibrationEffect) -> void),
                &[JValue::Object(&effect)],
            )?;
            Ok(())
        })
    }

    /// System touch feedback (the virtual key tick) on the activity's decor view; needs no permission and respects the
    /// user's touch feedback setting.
    pub fn haptic_tick(&self) -> Result<(), AndroidError> {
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
            env.call_method(
                &decor,
                jni_str!("performHapticFeedback"),
                jni_sig!((feedback: int) -> boolean),
                &[JValue::Int(HAPTIC_VIRTUAL_KEY)],
            )?;
            Ok(())
        })
    }
}

fn one_shot_effect<'local>(env: &mut jni::Env<'local>, millis: i64) -> Result<JObject<'local>, AndroidError> {
    Ok(env
        .call_static_method(
            jni_str!("android/os/VibrationEffect"),
            jni_str!("createOneShot"),
            jni_sig!((milliseconds: long, amplitude: int) -> android.os.VibrationEffect),
            &[JValue::Long(millis), JValue::Int(DEFAULT_AMPLITUDE)],
        )?
        .l()?)
}
