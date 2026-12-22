//! Notifications, sharing and links through the browser's own APIs. Both are best effort: a page may ask for them only from a
//! user gesture or after a permission, so a refusal is logged and the application goes on.

use js_sys::{Function, Object, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Notification, NotificationOptions, NotificationPermission};
use zelazo_app::WebUrl;

const SHARE_METHOD: &str = "share";
const SHARE_TEXT_FIELD: &str = "text";
const NEW_TAB: &str = "_blank";
const ISOLATED_TAB: &str = "noopener,noreferrer";

pub(crate) fn notify(title: &str, body: &str) {
    match Notification::permission() {
        NotificationPermission::Granted => show(title, body),
        NotificationPermission::Default => request_then_show(title, body),
        _ => log::info!("the browser does not allow notifications on this page"),
    }
}

fn show(title: &str, body: &str) {
    let options = NotificationOptions::new();
    options.set_body(body);
    if let Err(error) = Notification::new_with_options(title, &options) {
        log::info!("the browser did not show the notification: {error:?}");
    }
}

fn request_then_show(title: &str, body: &str) {
    let (title, body) = (title.to_owned(), body.to_owned());
    let Ok(promise) = Notification::request_permission() else {
        return;
    };
    wasm_bindgen_futures::spawn_local(async move {
        let granted = wasm_bindgen_futures::JsFuture::from(promise)
            .await
            .ok()
            .and_then(|value| value.as_string());
        if granted.as_deref() == Some("granted") {
            show(&title, &body);
        }
    });
}

/// Opens a new tab that cannot reach back into this page.
pub(crate) fn open_url(url: &WebUrl) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if let Err(error) = window.open_with_url_and_target_and_features(url.as_str(), NEW_TAB, ISOLATED_TAB) {
        log::info!("the browser did not open {}: {error:?}", url.as_str());
    }
}

pub(crate) fn share_text(text: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let navigator = window.navigator();
    let Ok(share) = Reflect::get(&navigator, &JsValue::from_str(SHARE_METHOD)) else {
        return;
    };
    let Some(share) = share.dyn_ref::<Function>() else {
        log::info!("this browser has no share sheet");
        return;
    };
    let data = Object::new();
    if Reflect::set(&data, &JsValue::from_str(SHARE_TEXT_FIELD), &JsValue::from_str(text)).is_err() {
        return;
    }
    match share.call1(&navigator, &data) {
        Ok(promise) => {
            if let Ok(promise) = promise.dyn_into::<Promise>() {
                wasm_bindgen_futures::spawn_local(async move {
                    if let Err(error) = wasm_bindgen_futures::JsFuture::from(promise).await {
                        log::info!("the share sheet was closed or refused: {error:?}");
                    }
                });
            }
        }
        Err(error) => log::info!("the browser did not open the share sheet: {error:?}"),
    }
}
