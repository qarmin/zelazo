use jni::{
    jni_sig, jni_str,
    objects::{JObject, JString, JValue},
};

use crate::{activity::Android, error::AndroidError};

pub(crate) const PERMISSION_PREFIX: &str = "android.permission.";
const GRANTED: i32 = 0;
const REQUEST_CODE: i32 = 1;
const ALL_FILES_FIRST_SDK: i32 = 30;
const ACTION_ALL_FILES_OF_APP: &str = "android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION";
const ACTION_ALL_FILES: &str = "android.settings.MANAGE_ALL_FILES_ACCESS_PERMISSION";
const WRITE_STORAGE: &str = "WRITE_EXTERNAL_STORAGE";

impl Android {
    /// Whether the app holds a permission, by its short name (`"POST_NOTIFICATIONS"`, `"READ_EXTERNAL_STORAGE"`).
    pub fn has_permission(&self, name: &str) -> Result<bool, AndroidError> {
        self.with(|env, activity| {
            let name = env.new_string(format!("{PERMISSION_PREFIX}{name}"))?;
            let result = env
                .call_method(
                    activity,
                    jni_str!("checkSelfPermission"),
                    jni_sig!((permission: java.lang.String) -> int),
                    &[JValue::Object(&name)],
                )?
                .i()?;
            Ok(result == GRANTED)
        })
    }

    /// Shows the system dialog that asks for permissions (short names, as in `has_permission`). The answer is not
    /// delivered to the app: ask `has_permission` again when the window has the focus again (`App::window_focused`).
    pub fn request_permissions(&self, names: &[&str]) -> Result<(), AndroidError> {
        self.with(|env, activity| {
            let length = i32::try_from(names.len()).map_err(|_| AndroidError::Unavailable("that many permissions"))?;
            let array = env.new_object_array(length, jni_str!("java/lang/String"), JObject::null())?;
            for (index, name) in names.iter().enumerate() {
                let name = env.new_string(format!("{PERMISSION_PREFIX}{name}"))?;
                array.set_element(env, index, &name)?;
            }
            env.call_method(
                activity,
                jni_str!("requestPermissions"),
                jni_sig!((permissions: java.lang.String[], code: int) -> void),
                &[JValue::Object(&array), JValue::Int(REQUEST_CODE)],
            )?;
            Ok(())
        })
    }

    /// Whether the app may read and write every file of the shared storage: the "all files access" of Android 11 and
    /// newer, the storage permission before it.
    pub fn has_all_files_access(&self) -> Result<bool, AndroidError> {
        if self.sdk_int()? < ALL_FILES_FIRST_SDK {
            return self.has_permission(WRITE_STORAGE);
        }
        self.with(|env, _activity| {
            Ok(env
                .call_static_method(
                    jni_str!("android/os/Environment"),
                    jni_str!("isExternalStorageManager"),
                    jni_sig!(() -> boolean),
                    &[],
                )?
                .z()?)
        })
    }

    /// Opens the system page where the user grants all files access to this app (the permission cannot be asked for
    /// in a dialog); before Android 11 it asks for the storage permission instead.
    pub fn request_all_files_access(&self) -> Result<(), AndroidError> {
        if self.sdk_int()? < ALL_FILES_FIRST_SDK {
            return self.request_permissions(&[WRITE_STORAGE]);
        }
        self.open_settings(ACTION_ALL_FILES_OF_APP, true)
            .or_else(|_| self.open_settings(ACTION_ALL_FILES, false))
    }

    fn open_settings(&self, action: &str, of_this_app: bool) -> Result<(), AndroidError> {
        self.with(|env, activity| {
            let action = env.new_string(action)?;
            let intent = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!((action: java.lang.String) -> void),
                &[JValue::Object(&action)],
            )?;
            if of_this_app {
                let package = env
                    .call_method(
                        activity,
                        jni_str!("getPackageName"),
                        jni_sig!(() -> java.lang.String),
                        &[],
                    )?
                    .l()?;
                let package = env.cast_local::<JString>(package)?.try_to_string(env)?;
                let text = env.new_string(format!("package:{package}"))?;
                let uri = env
                    .call_static_method(
                        jni_str!("android/net/Uri"),
                        jni_str!("parse"),
                        jni_sig!((uri: java.lang.String) -> android.net.Uri),
                        &[JValue::Object(&text)],
                    )?
                    .l()?;
                env.call_method(
                    &intent,
                    jni_str!("setData"),
                    jni_sig!((data: android.net.Uri) -> android.content.Intent),
                    &[JValue::Object(&uri)],
                )?;
            }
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
