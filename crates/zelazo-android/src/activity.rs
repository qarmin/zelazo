use std::sync::OnceLock;

use android_activity::AndroidApp;
use jni::{
    Env, JavaVM,
    objects::{Global, JObject},
};

use crate::error::AndroidError;

static CURRENT: OnceLock<Android> = OnceLock::new();

/// The running activity and the Java VM; cheap to share by reference between threads.
pub struct Android {
    vm: JavaVM,
    activity: Global<JObject<'static>>,
}

impl Android {
    /// Makes the one `Android` of the process (call it first thing in `android_main`; later calls return the same).
    /// `zelazo_android::current()` then finds it from anywhere, which is how the shell's clipboard reaches it.
    pub fn init(app: &AndroidApp) -> Result<&'static Self, AndroidError> {
        if let Some(existing) = CURRENT.get() {
            return Ok(existing);
        }
        let made = Self::new(app)?;
        Ok(CURRENT.get_or_init(|| made))
    }

    /// The `Android` made by `init`, if any.
    pub fn current() -> Option<&'static Self> {
        CURRENT.get()
    }

    fn new(app: &AndroidApp) -> Result<Self, AndroidError> {
        let (vm_pointer, activity_pointer) = (app.vm_as_ptr(), app.activity_as_ptr());
        if vm_pointer.is_null() || activity_pointer.is_null() {
            return Err(AndroidError::NoActivity);
        }
        // SAFETY: android-activity hands out the VM of this process and the activity's global reference, both valid
        // until `android_main` returns; the null checks are above and the activity is made a global of our own here.
        let vm = unsafe { JavaVM::from_raw(vm_pointer.cast()) };
        let activity = vm.attach_current_thread(|env| {
            // SAFETY: `activity_pointer` is a live jobject, and the local wrapper only lives in this closure.
            let local = unsafe { JObject::from_raw(env, activity_pointer.cast()) };
            let global = env.new_global_ref(&local)?;
            Ok::<_, jni::errors::Error>(global)
        })?;
        Ok(Self { vm, activity })
    }

    /// Runs `call` with the JNI environment of the calling thread and the activity.
    pub(crate) fn with<T>(
        &self,
        call: impl FnOnce(&mut Env, &JObject) -> Result<T, AndroidError>,
    ) -> Result<T, AndroidError> {
        self.vm.attach_current_thread(|env| call(env, &self.activity))
    }
}
