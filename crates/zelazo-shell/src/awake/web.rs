//! The screen wake lock of the browser. The browser takes it back from a page that is hidden, as this application does.

use std::{cell::RefCell, rc::Rc};

use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

use super::{Held, Hold};

enum Lock {
    Asked,
    Given(JsValue),
    /// Let go, maybe before the browser answered.
    Gone,
}

struct WakeLock(Rc<RefCell<Lock>>);

impl Hold for WakeLock {}

impl Drop for WakeLock {
    fn drop(&mut self) {
        if let Lock::Given(sentinel) = self.0.replace(Lock::Gone) {
            release(&sentinel);
        }
    }
}

fn call(object: &JsValue, method: &str, argument: &JsValue) -> Result<Promise, JsValue> {
    let function: Function = Reflect::get(object, &method.into())?.dyn_into()?;
    function.call1(object, argument)?.dyn_into()
}

fn release(sentinel: &JsValue) {
    if let Err(error) = call(sentinel, "release", &JsValue::UNDEFINED) {
        log::info!("the wake lock was not released: {error:?}");
    }
}

pub(super) fn hold() -> Result<Option<Held>, String> {
    let Some(window) = web_sys::window() else {
        return Ok(None);
    };
    let wake_lock = Reflect::get(&window.navigator(), &"wakeLock".into()).unwrap_or(JsValue::UNDEFINED);
    if wake_lock.is_undefined() {
        return Err("the browser has no wake lock, or the page is not served over https".to_owned());
    }
    let asked = call(&wake_lock, "request", &"screen".into()).map_err(|error| format!("{error:?}"))?;
    let lock = Rc::new(RefCell::new(Lock::Asked));
    let given = Rc::clone(&lock);
    wasm_bindgen_futures::spawn_local(async move {
        match JsFuture::from(asked).await {
            Ok(sentinel) => {
                if matches!(*given.borrow(), Lock::Gone) {
                    release(&sentinel);
                } else {
                    given.replace(Lock::Given(sentinel));
                }
            }
            Err(error) => log::info!("the browser does not keep the screen on: {error:?}"),
        }
    });
    Ok(Some(Box::new(WakeLock(lock))))
}
