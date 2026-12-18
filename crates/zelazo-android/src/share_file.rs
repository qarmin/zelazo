use std::{fs::File, io::Read, path::Path};

use jni::{
    jni_sig, jni_str,
    objects::{JObject, JValue},
};

use crate::{activity::Android, error::AndroidError};

const MEDIA_STORE_FIRST_SDK: i32 = 29;
const ACTION_SEND: &str = "android.intent.action.SEND";
const EXTRA_STREAM: &str = "android.intent.extra.STREAM";
const FLAG_GRANT_READ_URI_PERMISSION: i32 = 1;
const DISPLAY_NAME: &str = "_display_name";
const MIME_TYPE: &str = "mime_type";
const RELATIVE_PATH: &str = "relative_path";
const DOWNLOADS: &str = "Download";
const CHUNK: usize = 64 * 1024;

impl Android {
    /// Opens the share sheet with the file at `path` of type `mime` (`"image/png"`). A file of the app's private
    /// directory cannot be handed to another app without a `FileProvider`, which needs Java code and a manifest entry
    /// a `NativeActivity` app does not have; so the file is copied into the user's Downloads (`MediaStore`, no
    /// permission needed) and that copy is shared. Android 10 and newer; earlier versions get an error.
    pub fn share_file(&self, path: &Path, mime: &str) -> Result<(), AndroidError> {
        if self.sdk_int()? < MEDIA_STORE_FIRST_SDK {
            return Err(AndroidError::Unavailable("file sharing before Android 10"));
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(AndroidError::Unavailable("file name"))?;
        let mut file = File::open(path).map_err(|_| AndroidError::Unavailable("readable file"))?;
        self.with(|env, activity| {
            let resolver = env
                .call_method(
                    activity,
                    jni_str!("getContentResolver"),
                    jni_sig!("()Landroid/content/ContentResolver;"),
                    &[],
                )?
                .l()?;
            let values = env.new_object(jni_str!("android/content/ContentValues"), jni_sig!("()V"), &[])?;
            for (key, value) in [(DISPLAY_NAME, name), (MIME_TYPE, mime), (RELATIVE_PATH, DOWNLOADS)] {
                let (key, value) = (env.new_string(key)?, env.new_string(value)?);
                env.call_method(
                    &values,
                    jni_str!("put"),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
                    &[JValue::Object(&key), JValue::Object(&value)],
                )?;
            }
            let collection = env
                .get_static_field(
                    jni_str!("android/provider/MediaStore$Downloads"),
                    jni_str!("EXTERNAL_CONTENT_URI"),
                    jni_sig!("Landroid/net/Uri;"),
                )?
                .l()?;
            let uri = env
                .call_method(
                    &resolver,
                    jni_str!("insert"),
                    jni_sig!("(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;"),
                    &[JValue::Object(&collection), JValue::Object(&values)],
                )?
                .l()?;
            if uri.is_null() {
                return Err(AndroidError::Unavailable("place in Downloads"));
            }
            copy_into(env, &resolver, &uri, &mut file)?;
            send(env, activity, &uri, mime)
        })
    }
}

fn copy_into(env: &mut jni::Env, resolver: &JObject, uri: &JObject, file: &mut File) -> Result<(), AndroidError> {
    let out = env
        .call_method(
            resolver,
            jni_str!("openOutputStream"),
            jni_sig!("(Landroid/net/Uri;)Ljava/io/OutputStream;"),
            &[JValue::Object(uri)],
        )?
        .l()?;
    if out.is_null() {
        return Err(AndroidError::Unavailable("output stream"));
    }
    let mut buffer = vec![0_u8; CHUNK];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|_| AndroidError::Unavailable("readable file"))?;
        if read == 0 {
            break;
        }
        let Some(part) = buffer.get(..read) else {
            break;
        };
        let bytes = env.byte_array_from_slice(part)?;
        env.call_method(&out, jni_str!("write"), jni_sig!("([B)V"), &[JValue::Object(&bytes)])?;
    }
    env.call_method(&out, jni_str!("close"), jni_sig!("()V"), &[])?;
    Ok(())
}

fn send(env: &mut jni::Env, activity: &JObject, uri: &JObject, mime: &str) -> Result<(), AndroidError> {
    let action = env.new_string(ACTION_SEND)?;
    let intent = env.new_object(
        jni_str!("android/content/Intent"),
        jni_sig!("(Ljava/lang/String;)V"),
        &[JValue::Object(&action)],
    )?;
    let mime = env.new_string(mime)?;
    env.call_method(
        &intent,
        jni_str!("setType"),
        jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
        &[JValue::Object(&mime)],
    )?;
    let key = env.new_string(EXTRA_STREAM)?;
    env.call_method(
        &intent,
        jni_str!("putExtra"),
        jni_sig!("(Ljava/lang/String;Landroid/os/Parcelable;)Landroid/content/Intent;"),
        &[JValue::Object(&key), JValue::Object(uri)],
    )?;
    env.call_method(
        &intent,
        jni_str!("addFlags"),
        jni_sig!("(I)Landroid/content/Intent;"),
        &[JValue::Int(FLAG_GRANT_READ_URI_PERMISSION)],
    )?;
    let chooser = env
        .call_static_method(
            jni_str!("android/content/Intent"),
            jni_str!("createChooser"),
            jni_sig!("(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;"),
            &[JValue::Object(&intent), JValue::Object(&JObject::null())],
        )?
        .l()?;
    env.call_method(
        activity,
        jni_str!("startActivity"),
        jni_sig!("(Landroid/content/Intent;)V"),
        &[JValue::Object(&chooser)],
    )?;
    Ok(())
}
