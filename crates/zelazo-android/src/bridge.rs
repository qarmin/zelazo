//! Results that Android hands to the Java side of an activity (`onActivityResult`, `onRequestPermissionsResult`), which
//! a `NativeActivity` has no class of its own to receive. A 3 KB dex (`java/`, built by `tools/android_dex.sh`) with a
//! view-less fragment is loaded at run time into the process and its native methods are registered here; the fragment
//! starts the activity or the dialog and calls back with the answer.

use std::{
    collections::HashMap,
    sync::{
        LazyLock, Mutex, OnceLock,
        mpsc::{Receiver, Sender, channel},
    },
};

use jni::{
    Env, EnvUnowned, NativeMethod,
    errors::ThrowRuntimeExAndDefault,
    jni_sig, jni_str,
    objects::{Global, JClass, JIntArray, JObject, JObjectArray, JString, JValue},
};

use crate::{activity::Android, error::AndroidError};

const DEX: &[u8] = include_bytes!("../dex/bridge.dex");
const CLASS_NAME: &str = "rs.zelazo.bridge.ResultFragment";
const RESULT_OK: i32 = -1;
const FIRST_REQUEST_CODE: i32 = 0x2e10;

/// What an activity started with `Android::start_for_result` answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityOutcome {
    pub ok: bool,
    /// `Intent.getData()` as text (the tree of a directory chooser, a document).
    pub uri: Option<String>,
}

/// What the user answered to a permission dialog: each permission by its full name and whether it is granted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionOutcome {
    pub granted: Vec<(String, bool)>,
}

enum Answer {
    Activity(ActivityOutcome),
    Permissions(PermissionOutcome),
}

#[derive(Default)]
struct Waiting {
    next: i32,
    senders: HashMap<i32, Sender<Answer>>,
}

static WAITING: LazyLock<Mutex<Waiting>> = LazyLock::new(Mutex::default);
static FRAGMENT: OnceLock<Global<JClass<'static>>> = OnceLock::new();

fn register(sender: Sender<Answer>) -> i32 {
    let mut waiting = WAITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let code = FIRST_REQUEST_CODE + waiting.next;
    waiting.next = (waiting.next + 1) % 0x1000;
    waiting.senders.insert(code, sender);
    code
}

fn deliver(code: i32, answer: Answer) {
    let sender = WAITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .senders
        .remove(&code);
    if let Some(sender) = sender {
        let _ = sender.send(answer);
    }
}

fn fragment_class(env: &mut Env, activity: &JObject) -> Result<&'static Global<JClass<'static>>, AndroidError> {
    if let Some(class) = FRAGMENT.get() {
        return Ok(class);
    }
    // SAFETY: `DEX` is a static, so the buffer outlives the class loader that reads it.
    let buffer = unsafe { env.new_direct_byte_buffer(DEX.as_ptr().cast_mut(), DEX.len()) }?;
    let parent = env
        .call_method(
            activity,
            jni_str!("getClassLoader"),
            jni_sig!(() -> java.lang.ClassLoader),
            &[],
        )?
        .l()?;
    let loader = env.new_object(
        jni_str!("dalvik/system/InMemoryDexClassLoader"),
        jni_sig!((buffer: java.nio.ByteBuffer, parent: java.lang.ClassLoader) -> void),
        &[JValue::Object(&buffer), JValue::Object(&parent)],
    )?;
    let name = env.new_string(CLASS_NAME)?;
    let class = env
        .call_method(
            &loader,
            jni_str!("loadClass"),
            jni_sig!((name: java.lang.String) -> java.lang.Class),
            &[JValue::Object(&name)],
        )?
        .l()?;
    // SAFETY: `loadClass` returned a `java.lang.Class`.
    let class = unsafe { JClass::from_raw(env, class.into_raw()) };
    // SAFETY: both functions below have the signatures their descriptors name.
    unsafe {
        let activity_result = NativeMethod::from_raw_parts(
            jni_str!("nativeActivityResult"),
            jni_str!("(IILandroid/content/Intent;)V"),
            on_activity_result as *mut std::ffi::c_void,
        );
        let permission_result = NativeMethod::from_raw_parts(
            jni_str!("nativePermissionResult"),
            jni_str!("(I[Ljava/lang/String;[I)V"),
            on_permission_result as *mut std::ffi::c_void,
        );
        env.register_native_methods(&class, &[activity_result, permission_result])
    }?;
    let global = env.new_global_ref(class)?;
    Ok(FRAGMENT.get_or_init(|| global))
}

extern "system" fn on_activity_result<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    request: i32,
    result: i32,
    data: JObject<'l>,
) {
    let uri = env
        .with_env(|env| -> Result<Option<String>, jni::errors::Error> {
            if data.is_null() {
                return Ok(None);
            }
            let uri = env
                .call_method(&data, jni_str!("getData"), jni_sig!(() -> android.net.Uri), &[])?
                .l()?;
            if uri.is_null() {
                return Ok(None);
            }
            let text = env
                .call_method(&uri, jni_str!("toString"), jni_sig!(() -> java.lang.String), &[])?
                .l()?;
            // SAFETY: `toString` returns a `java.lang.String`.
            let text = unsafe { JString::from_raw(env, text.into_raw()) };
            Ok(Some(text.try_to_string(env)?))
        })
        .resolve::<ThrowRuntimeExAndDefault>();
    deliver(
        request,
        Answer::Activity(ActivityOutcome {
            ok: result == RESULT_OK,
            uri,
        }),
    );
}

extern "system" fn on_permission_result<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    request: i32,
    names: JObjectArray<'l, JString<'l>>,
    results: JIntArray<'l>,
) {
    let granted = env
        .with_env(|env| -> Result<Vec<(String, bool)>, jni::errors::Error> {
            let count = names.len(env)?;
            let mut codes = vec![0; count];
            results.get_region(env, 0, &mut codes)?;
            let mut granted = Vec::with_capacity(count);
            for (index, code) in codes.into_iter().enumerate() {
                let name = names.get_element(env, index)?;
                granted.push((name.try_to_string(env)?, code == 0));
            }
            Ok(granted)
        })
        .resolve::<ThrowRuntimeExAndDefault>();
    deliver(request, Answer::Permissions(PermissionOutcome { granted }));
}

impl Android {
    /// Starts the activity of the intent `build` makes and returns the channel its answer comes on, when the user
    /// has chosen or gone back. Block on `recv` from a worker thread, never from the thread that draws.
    pub fn start_for_result(
        &self,
        build: impl for<'a> FnOnce(&mut Env<'a>, &JObject<'_>) -> Result<JObject<'a>, AndroidError>,
    ) -> Result<Receiver<ActivityOutcome>, AndroidError> {
        let (sender, receiver) = channel();
        let (relay, answers) = channel();
        let code = register(relay);
        let started = self.with(|env, activity| {
            let class = fragment_class(env, activity)?;
            let intent = build(env, activity)?;
            env.call_static_method(
                class,
                jni_str!("launch"),
                jni_sig!((activity: android.app.Activity, intent: android.content.Intent, code: int) -> void),
                &[JValue::Object(activity), JValue::Object(&intent), JValue::Int(code)],
            )?;
            Ok(())
        });
        if let Err(error) = started {
            deliver(code, Answer::Activity(ActivityOutcome { ok: false, uri: None }));
            return Err(error);
        }
        std::thread::spawn(move || {
            if let Ok(Answer::Activity(outcome)) = answers.recv() {
                let _ = sender.send(outcome);
            }
        });
        Ok(receiver)
    }

    /// Asks for permissions by their short names and returns the channel the user's answer comes on.
    pub fn request_permissions_for_result(&self, names: &[&str]) -> Result<Receiver<PermissionOutcome>, AndroidError> {
        let (sender, receiver) = channel();
        let (relay, answers) = channel();
        let code = register(relay);
        let started = self.with(|env, activity| {
            let class = fragment_class(env, activity)?;
            let length = i32::try_from(names.len()).map_err(|_| AndroidError::Unavailable("that many permissions"))?;
            let array = env.new_object_array(length, jni_str!("java/lang/String"), JObject::null())?;
            for (index, name) in names.iter().enumerate() {
                let name = env.new_string(format!("{}{name}", crate::permissions::PERMISSION_PREFIX))?;
                array.set_element(env, index, &name)?;
            }
            env.call_static_method(
                class,
                jni_str!("askPermissions"),
                jni_sig!((activity: android.app.Activity, permissions: java.lang.String[], code: int) -> void),
                &[JValue::Object(activity), JValue::Object(&array), JValue::Int(code)],
            )?;
            Ok(())
        });
        if let Err(error) = started {
            deliver(code, Answer::Permissions(PermissionOutcome { granted: Vec::new() }));
            return Err(error);
        }
        std::thread::spawn(move || {
            if let Ok(Answer::Permissions(outcome)) = answers.recv() {
                let _ = sender.send(outcome);
            }
        });
        Ok(receiver)
    }
}
