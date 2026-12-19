//! The gallery in a browser page: `just web-build` makes the wasm module and its script, `index.html` loads it. The entry
//! point exists only on wasm32.

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
fn start() {
    console_error_panic_hook::set_once();
    drop(console_log::init_with_level(log::Level::Info));
    if let Err(error) = zelazo_shell::run_app_web(
        zelazo_example_gallery::still(),
        zelazo_shell::WindowOptions::default(),
        zelazo_protocol::Server::new,
    ) {
        wasm_bindgen::throw_str(&error.to_string());
    }
}
