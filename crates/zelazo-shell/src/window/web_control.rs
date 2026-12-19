//! The control protocol of a page: `window.zelazoRequest(line)` takes one JSON-RPC request (the lines of
//! `docs/PROTOCOL.md`) and returns a promise of the response line, or of `null` when the window is gone. The same
//! operations a test harness and an agent on stdio have (`tree`, `input`, `screenshot`, `wait`) run between frames.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use js_sys::{Function, Promise, Reflect};
use web_sys::wasm_bindgen::{JsCast, JsValue, closure::Closure};
use winit::event_loop::EventLoopProxy;

use super::ShellEvent;

const FUNCTION_NAME: &str = "zelazoRequest";
const POLL_MS: i32 = 4;

pub(crate) fn install(proxy: EventLoopProxy<ShellEvent>) {
    let call = Closure::<dyn FnMut(String) -> Promise>::new(move |line: String| {
        let (sender, receiver) = mpsc::channel();
        let sent = proxy.send_event(ShellEvent::Request(line, sender)).is_ok();
        let mut receiver = sent.then_some(receiver);
        Promise::new(&mut |resolve: Function, _reject: Function| match receiver.take() {
            Some(receiver) => poll_until_answered(receiver, resolve),
            None => answer(&resolve, None),
        })
    });
    if Reflect::set(&js_sys::global(), &JsValue::from_str(FUNCTION_NAME), call.as_ref()).is_err() {
        log::warn!("the page's control function could not be installed");
    }
    // The function lives as long as the page.
    call.forget();
}

fn answer(resolve: &Function, line: Option<String>) {
    let value = line.map_or(JsValue::NULL, |line| JsValue::from_str(&line));
    drop(resolve.call1(&JsValue::NULL, &value));
}

fn poll_until_answered(receiver: Receiver<Option<String>>, resolve: Function) {
    match receiver.try_recv() {
        Ok(line) => answer(&resolve, line),
        Err(TryRecvError::Disconnected) => answer(&resolve, None),
        Err(TryRecvError::Empty) => {
            let again = Closure::once_into_js(move || poll_until_answered(receiver, resolve));
            let scheduled = web_sys::window().is_some_and(|window| {
                window
                    .set_timeout_with_callback_and_timeout_and_arguments_0(again.unchecked_ref(), POLL_MS)
                    .is_ok()
            });
            if !scheduled {
                log::warn!("the page could not schedule the answer of a control request");
            }
        }
    }
}
