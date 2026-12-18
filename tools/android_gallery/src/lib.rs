//! The gallery as an Android activity (`cargo apk build -p zelazo-example-android-gallery`); the entry point exists
//! only on Android.

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: zelazo_shell::AndroidApp) {
    #[cfg(feature = "bridge-probe")]
    probe::start(&app);
    let _ = zelazo_shell::android::run(
        app,
        zelazo_example_gallery::still(),
        zelazo_shell::WindowOptions::default(),
    );
}

#[cfg(all(target_os = "android", feature = "bridge-probe"))]
mod probe {
    pub fn start(app: &zelazo_shell::AndroidApp) {
        if jni_high::AndroidContext::init(app.clone()).is_err() {
            return;
        }
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(5));
            log::warn!("probe: asking for notifications");
            match jni_high::android::activity_result::request_permissions_for_result(&["POST_NOTIFICATIONS"]) {
                Ok(answer) => log::warn!("probe: permissions answered {:?}", answer.recv()),
                Err(error) => log::warn!("probe: permissions failed {error}"),
            }
            log::warn!("probe: asking for a directory");
            log::warn!("probe: directory answered {:?}", jni_high::android::activity_result::pick_directory_uri());
        });
    }
}
