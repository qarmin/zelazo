//! The gallery as an Android activity (`cargo apk build -p zelazo-example-android-gallery`); the entry point exists
//! only on Android.

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: zelazo_shell::AndroidApp) {
    let result = zelazo_shell::Shell::for_android(app).and_then(|shell| {
        // The emulator's host side crashes on the Vulkan device wgpu opens in the guest; a phone picks its GPU.
        let emulator = zelazo_android::Android::current().is_some_and(|android| android.is_emulator().unwrap_or(false));
        let renderer = if emulator {
            zelazo_shell::Renderer::Cpu
        } else {
            zelazo_shell::Renderer::Auto
        };
        zelazo_shell::run_app_in(
            shell,
            zelazo_example_gallery::still(),
            zelazo_shell::WindowOptions {
                renderer,
                trace_input: true,
                ..zelazo_shell::WindowOptions::default()
            },
            zelazo_protocol::Server::new,
        )
    });
    if let Err(error) = result {
        log::error!("gallery: {error}");
    }
}
