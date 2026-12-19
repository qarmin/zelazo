//! The browser's clipboard. Reading it is asynchronous and allowed only inside a user gesture, but `Platform::clipboard_text`
//! is a plain call: the text of the last `paste` event is kept here, and the key that caused it reaches the application
//! only after that (`window/web_input.rs`). Writing goes to `navigator.clipboard` and to the same copy, so a paste
//! inside the application works even where the browser refuses the write.

use std::cell::RefCell;

use wasm_bindgen::{JsValue, prelude::wasm_bindgen};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["navigator", "clipboard"], js_name = "writeText", catch)]
    fn write_text(text: &str) -> Result<JsValue, JsValue>;
}

thread_local! {
    static TEXT: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub(crate) fn text() -> Option<String> {
    TEXT.with_borrow(Clone::clone)
}

pub(crate) fn remember(text: String) {
    TEXT.with_borrow_mut(|held| *held = Some(text));
}

pub(crate) fn set_text(text: &str) {
    remember(text.to_owned());
    if let Err(error) = write_text(text) {
        log::info!("the browser did not take the copied text: {error:?}");
    }
}
