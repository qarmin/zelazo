//! The gallery as an Android activity (`cargo apk build -p zelazo-example-android-gallery`); the entry point exists
//! only on Android.

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: zelazo_shell::AndroidApp) {
    let _ = zelazo_shell::android::run(
        app,
        zelazo_example_gallery::still(),
        zelazo_shell::WindowOptions::default(),
    );
}
