//! The gallery in a browser page: `just web-build` makes the wasm module and its script, `index.html` loads it. The entry
//! point exists only on wasm32.

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
fn start() {
    console_error_panic_hook::set_once();
    drop(console_log::init_with_level(log::Level::Info));
    #[cfg(feature = "eguirs")]
    let app = zelazo_example_eguirs::EguiRs::new();
    #[cfg(not(feature = "eguirs"))]
    let app = zelazo_example_gallery::still();
    if let Err(error) = zelazo_shell::run_app_web(
        app,
        zelazo_shell::WindowOptions::default(),
        zelazo_protocol::Server::new,
    ) {
        wasm_bindgen::throw_str(&error.to_string());
    }
}
