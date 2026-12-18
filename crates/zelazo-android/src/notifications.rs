use std::sync::atomic::{AtomicI32, Ordering};

use jni::{
    jni_sig, jni_str,
    objects::{JObject, JValue},
};

use crate::{activity::Android, error::AndroidError};

const NOTIFICATION_SERVICE: &str = "notification";
const CHANNEL_ID: &str = "zelazo";
const CHANNEL_NAME: &str = "Notifications";
const CHANNEL_IMPORTANCE_DEFAULT: i32 = 3;
const CHANNELS_FIRST_SDK: i32 = 26;
const NOTIFICATION_PERMISSION_FIRST_SDK: i32 = 33;
const POST_NOTIFICATIONS: &str = "POST_NOTIFICATIONS";

static NEXT_ID: AtomicI32 = AtomicI32::new(1);

impl Android {
    /// Posts a notification with `title` and `body` in the app's own channel (made on first use, Android 8 and newer).
    /// Android 13 and newer need the notification permission: when it is missing the system dialog is shown and this
    /// returns an error, because the notification would be dropped; ask again after the answer
    /// (`App::window_focused` fires when the dialog closes).
    pub fn notify(&self, title: &str, body: &str) -> Result<(), AndroidError> {
        let sdk = self.sdk_int()?;
        if sdk >= NOTIFICATION_PERMISSION_FIRST_SDK && !self.has_permission(POST_NOTIFICATIONS)? {
            self.request_permissions(&[POST_NOTIFICATIONS])?;
            return Err(AndroidError::Unavailable("notification permission yet (asked)"));
        }
        self.with(|env, activity| {
            let service = env.new_string(NOTIFICATION_SERVICE)?;
            let manager = env
                .call_method(
                    activity,
                    jni_str!("getSystemService"),
                    jni_sig!((name: java.lang.String) -> java.lang.Object),
                    &[JValue::Object(&service)],
                )?
                .l()?;
            if manager.is_null() {
                return Err(AndroidError::Unavailable("notification manager"));
            }
            let channel_id = env.new_string(CHANNEL_ID)?;
            let builder = if sdk >= CHANNELS_FIRST_SDK {
                let name = env.new_string(CHANNEL_NAME)?;
                let channel = env.new_object(
                    jni_str!("android/app/NotificationChannel"),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/CharSequence;I)V"),
                    &[
                        JValue::Object(&channel_id),
                        JValue::Object(&name),
                        JValue::Int(CHANNEL_IMPORTANCE_DEFAULT),
                    ],
                )?;
                env.call_method(
                    &manager,
                    jni_str!("createNotificationChannel"),
                    jni_sig!("(Landroid/app/NotificationChannel;)V"),
                    &[JValue::Object(&channel)],
                )?;
                env.new_object(
                    jni_str!("android/app/Notification$Builder"),
                    jni_sig!("(Landroid/content/Context;Ljava/lang/String;)V"),
                    &[JValue::Object(activity), JValue::Object(&channel_id)],
                )?
            } else {
                env.new_object(
                    jni_str!("android/app/Notification$Builder"),
                    jni_sig!("(Landroid/content/Context;)V"),
                    &[JValue::Object(activity)],
                )?
            };
            let title = env.new_string(title)?;
            let body = env.new_string(body)?;
            let icon = small_icon(env, activity)?;
            env.call_method(
                &builder,
                jni_str!("setContentTitle"),
                jni_sig!("(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;"),
                &[JValue::Object(&title)],
            )?;
            env.call_method(
                &builder,
                jni_str!("setContentText"),
                jni_sig!("(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;"),
                &[JValue::Object(&body)],
            )?;
            env.call_method(
                &builder,
                jni_str!("setSmallIcon"),
                jni_sig!("(I)Landroid/app/Notification$Builder;"),
                &[JValue::Int(icon)],
            )?;
            env.call_method(
                &builder,
                jni_str!("setAutoCancel"),
                jni_sig!("(Z)Landroid/app/Notification$Builder;"),
                &[JValue::Bool(true)],
            )?;
            let notification = env
                .call_method(
                    &builder,
                    jni_str!("build"),
                    jni_sig!("()Landroid/app/Notification;"),
                    &[],
                )?
                .l()?;
            env.call_method(
                &manager,
                jni_str!("notify"),
                jni_sig!("(ILandroid/app/Notification;)V"),
                &[
                    JValue::Int(NEXT_ID.fetch_add(1, Ordering::Relaxed)),
                    JValue::Object(&notification),
                ],
            )?;
            Ok(())
        })
    }
}

/// The app's own icon, or the system's info icon when the manifest names none.
fn small_icon(env: &mut jni::Env, activity: &JObject) -> Result<i32, AndroidError> {
    let info = env
        .call_method(
            activity,
            jni_str!("getApplicationInfo"),
            jni_sig!("()Landroid/content/pm/ApplicationInfo;"),
            &[],
        )?
        .l()?;
    let own = env.get_field(&info, jni_str!("icon"), jni_sig!(int))?.i()?;
    if own != 0 {
        return Ok(own);
    }
    Ok(env
        .get_static_field(
            jni_str!("android/R$drawable"),
            jni_str!("ic_dialog_info"),
            jni_sig!(int),
        )?
        .i()?)
}
