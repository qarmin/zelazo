//! Notifications on Android: the app's own channel, and the question for the permission Android 13 asks for.

use std::sync::atomic::{AtomicI32, Ordering};

use jni_high::android::{device, notifications, permissions};

const CHANNEL_ID: &str = "zelazo";
const CHANNEL_NAME: &str = "Notifications";
const NOTIFICATION_PERMISSION_FIRST_SDK: i32 = 33;

static NEXT_ID: AtomicI32 = AtomicI32::new(1);

/// Posts a notification. On Android 13 and newer without the permission the system dialog is shown instead and this
/// notification is dropped (it would be anyway); the application sends it again after the answer
/// (`App::window_focused` fires when the dialog closes).
pub fn notify(title: &str, body: &str) {
    if let Err(error) = try_notify(title, body) {
        log::warn!("notification: {error}");
    }
}

fn try_notify(title: &str, body: &str) -> jni_high::BridgeResult<()> {
    if device::sdk_int()? >= NOTIFICATION_PERMISSION_FIRST_SDK
        && !permissions::is_granted(permissions::POST_NOTIFICATIONS)?
    {
        notifications::ask_permission()?;
        return Err(jni_high::BridgeError::Unavailable(
            "notification permission yet (asked)",
        ));
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    notifications::try_send(title, body, CHANNEL_ID, CHANNEL_NAME, id)
}
