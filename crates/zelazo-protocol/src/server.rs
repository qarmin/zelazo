use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use zelazo_app::{App, debug_up_to};
use zelazo_ir::{Diagnostics, WindowId};
use zelazo_raster_cpu::Frame;
use zelazo_scene::{Assets, DisplayList};
use zelazo_test::{Harness, Registry, TreeDump};

use crate::{
    rpc::{INVALID_REQUEST, METHOD_NOT_FOUND, RpcError, answer_requests, failure, parse_line, success},
    schema::{
        ClockParams, ClockResult, HelloResult, LogEntryDto, LogParams, Method, PROTOCOL_FORMAT, ReplayParams,
        WINDOW_METHOD,
    },
};

mod explore;
mod input;
mod lints;
mod observe;
mod poses;
mod screens;

/// How much of a message an answer shows.
const MOST_MESSAGE_CHARS: usize = 10_000;

fn parse_params<T: DeserializeOwned>(params: Value) -> Result<T, RpcError> {
    let params = if params.is_null() { json!({}) } else { params };
    serde_json::from_value(params).map_err(|error| RpcError::invalid_params(error.to_string()))
}

fn to_value<T: serde::Serialize>(value: &T) -> Result<Value, RpcError> {
    serde_json::to_value(value).map_err(|error| RpcError::new(crate::rpc::HARNESS_ERROR, error.to_string()))
}

/// Answers control requests for one running application. All methods take and return JSON; the transports only
/// move lines of text to and from [`Server::handle_line`].
pub struct Server<A: App> {
    pub(crate) harness: Harness<A>,
    registry: Registry,
    pub(crate) replay: Option<crate::replay::ReplayHooks<A>>,
    /// The screen as `tree` or `diff` last answered it: what the next `diff` compares with.
    last_tree: Option<TreeDump>,
    /// What the window's renderer drew, or why that cannot be read; `None` without a window.
    window_frame: Option<Result<WindowFrame, String>>,
    in_window: bool,
    live_data: bool,
    explore_check: Option<explore::ExploreCheck<A>>,
}

/// What a window drew, for `screenshot` with `source: "window"`.
#[derive(Clone)]
pub struct WindowFrame {
    pub picture: Frame,
    /// The debug overlay of this frame in physical pixels, drawn over `picture` when a screenshot asks for it.
    pub overlay: DisplayList,
    /// The pictures and video frames the window's renderer drew `picture` from, which the reference it is compared
    /// with is drawn from too: a live video has newer frames by the time the request is answered.
    pub drawn_from: Option<Arc<dyn Assets>>,
}

impl<A: App> Server<A> {
    pub fn new(harness: Harness<A>) -> Self {
        Self {
            harness,
            registry: Registry::new(),
            replay: None,
            last_tree: None,
            window_frame: None,
            in_window: false,
            live_data: false,
            explore_check: None,
        }
    }

    /// Makes the screen states of the application listable and photographable through `screens`.
    #[must_use]
    pub fn with_registry(mut self, registry: Registry) -> Self {
        self.registry = registry;
        self
    }

    /// The frame the window's renderer drew for the current state, for `screenshot` with `source: "window"`; the
    /// window sets it before such a request and takes it away after.
    pub fn set_window_frame(&mut self, frame: Option<Result<WindowFrame, String>>) {
        self.window_frame = frame;
    }

    /// Says that a window answers `WINDOW_METHOD` in front of this server, so `hello` lists it.
    pub fn set_in_window(&mut self) {
        self.in_window = true;
        self.harness.wait_as_in_window();
    }

    pub fn harness(&self) -> &Harness<A> {
        &self.harness
    }

    pub fn harness_mut(&mut self) -> &mut Harness<A> {
        &mut self.harness
    }

    /// One JSON-RPC message in, the response out. `None` for notifications, which get no answer.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let response = match parse_line(line) {
            Ok(message) => answer_requests(&message, |request| self.handle_request(request)),
            Err(refused) => Some(refused),
        };
        response.map(|value| value.to_string())
    }

    /// Answers one request of a line; `None` for a notification.
    pub fn handle_request(&mut self, request: &Value) -> Option<Value> {
        let id = request.get("id").cloned();
        let method = request.get("method").and_then(Value::as_str);
        let (Some(method), true) = (method, request.is_object()) else {
            return Some(failure(
                &id.unwrap_or(Value::Null),
                &RpcError::new(INVALID_REQUEST, "a request is an object with a string `method`"),
            ));
        };
        let result = self.call(method, request.get("params").cloned().unwrap_or(Value::Null));
        let id = id?;
        Some(match result {
            Ok(value) => success(&id, &value),
            Err(error) => failure(&id, &error),
        })
    }

    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        let method = method.parse::<Method>().map_err(|error| {
            RpcError::new(METHOD_NOT_FOUND, format!("unknown method {:?}", error.name))
                .with_data(json!({"kind": "method_not_found", "methods": Method::ALL.iter().map(|method| method.as_str()).collect::<Vec<_>>()}))
        })?;
        self.call_method(method, params)
    }

    /// Makes the window a request names in `params.window` the active one.
    pub fn select_window(&mut self, window: &Value) -> Result<WindowId, RpcError> {
        let id = window
            .as_u64()
            .and_then(|id| u32::try_from(id).ok())
            .map(WindowId)
            .ok_or_else(|| RpcError::invalid_params("`window` is the number of an open window"))?;
        if !self.harness.select_window(id) {
            let open: Vec<u32> = self.harness.windows().iter().map(|window| window.0).collect();
            return Err(RpcError::invalid_params(format!("no open window {}", id.0))
                .with_data(json!({"kind": "no_window", "windows": open})));
        }
        Ok(id)
    }

    /// `params.window`, when there is one, picks the window the request is about for its length; without it the
    /// request is about the active window, which is the main one unless something chose another.
    pub fn call_method(&mut self, method: Method, mut params: Value) -> Result<Value, RpcError> {
        let Some(window) = params.as_object_mut().and_then(|params| params.remove("window")) else {
            return self.call_in_window(method, params);
        };
        let before = self.harness.active_window();
        self.select_window(&window)?;
        let params = if params.as_object().is_some_and(serde_json::Map::is_empty) {
            Value::Null
        } else {
            params
        };
        let result = self.call_in_window(method, params);
        self.harness.select_window(before);
        result
    }

    fn call_in_window(&mut self, method: Method, params: Value) -> Result<Value, RpcError> {
        match method {
            Method::Hello => to_value(&self.hello()),
            Method::Tree => to_value(&self.tree(parse_params(params)?)?),
            Method::Stats => to_value(&self.harness.stats()?),
            Method::Diagnostics => to_value::<Diagnostics>(&self.harness.diagnostics()?),
            Method::Screenshot => to_value(&self.screenshot(parse_params(params)?)?),
            Method::Input => {
                let done = self.input(parse_params(params)?)?;
                // As in a window, the frame comes with the input: a transition it starts runs from now on the clock.
                self.harness.layout()?;
                to_value(&done)
            }
            Method::Clock => to_value(&self.clock(parse_params(params)?)),
            Method::Set => to_value(&self.set(parse_params(params)?)?),
            Method::Log => to_value(&self.log(parse_params(params)?)),
            Method::Record => self.record(),
            Method::Replay => to_value(&self.replay(parse_params::<ReplayParams>(params)?.log)?),
            Method::Screens => to_value(&self.screens(&parse_params(params)?)?),
            Method::Clipboard => to_value(&self.clipboard(parse_params(params)?)),
            Method::Ui => self.ui(parse_params(params)?),
            Method::Wait => to_value(&self.wait(parse_params(params)?)?),
            Method::Diff => to_value(&self.diff(parse_params(params)?)?),
            Method::Sample => to_value(&self.sample(parse_params(params)?)?),
            Method::Poses => to_value(&self.poses(parse_params(params)?)?),
            Method::Lints => to_value(&self.lints(&parse_params(params)?)?),
            Method::SlowFrames => to_value(&self.slow_frames(parse_params(params)?)),
            Method::Explore => to_value(&self.explore(parse_params(params)?)?),
            Method::Frames => to_value(&self.frames(parse_params(params)?)?),
            Method::Tray => to_value(&self.tray(&parse_params(params)?)?),
        }
    }

    fn tray(&mut self, params: &crate::schema::TrayParams) -> Result<crate::schema::TrayResult, RpcError> {
        if let Some(press) = &params.press {
            self.harness.press_tray(press)?;
        }
        Ok(crate::schema::TrayResult {
            tray: self.harness.tray(),
        })
    }

    fn ui(&mut self, params: crate::schema::UiParams) -> Result<Value, RpcError> {
        if let Some(state) = params.set {
            let restored = zelazo_app::UiStore::from_json(&state.to_string()).map_err(|error| {
                RpcError::invalid_params(error.to_string()).with_data(json!({"kind": "invalid_ui"}))
            })?;
            let runtime = self.harness.runtime_mut();
            *runtime.ui_mut() = restored;
            runtime.refresh();
        }
        serde_json::to_value(self.harness.runtime().ui()).map_err(|error| RpcError::invalid_params(error.to_string()))
    }

    fn hello(&self) -> HelloResult {
        let runtime = self.harness.runtime();
        let (width, height) = self.harness.window();
        let windows = runtime
            .windows()
            .into_iter()
            .map(|id| match runtime.window_spec(id) {
                Some(spec) => crate::schema::OpenWindow {
                    id: id.0,
                    title: spec.title.clone(),
                    width: spec.width,
                    height: spec.height,
                },
                None => crate::schema::OpenWindow {
                    id: id.0,
                    title: String::new(),
                    width,
                    height,
                },
            })
            .collect::<Vec<_>>();
        HelloResult {
            protocol_format: PROTOCOL_FORMAT,
            window: self.harness.window(),
            theme: runtime.theme().name.clone(),
            methods: Method::ALL
                .iter()
                .map(|method| method.as_str())
                .chain(self.in_window.then_some(WINDOW_METHOD))
                .map(str::to_owned)
                .collect(),
            windows: if windows.len() > 1 { windows } else { Vec::new() },
        }
    }

    fn clock(&mut self, params: ClockParams) -> ClockResult {
        let applied = params.advance_ms.map_or(0, |ms| self.harness.advance(ms));
        ClockResult {
            now_ms: self.harness.clock().now_ms(),
            applied_messages: applied,
        }
    }

    fn log(&self, params: LogParams) -> Vec<LogEntryDto> {
        self.harness
            .runtime()
            .log()
            .entries
            .iter()
            .filter(|entry| params.after.is_none_or(|seen| entry.seq > seen))
            .map(|entry| LogEntryDto {
                seq: entry.seq,
                time_ms: entry.time_ms,
                source: format!("{:?}", entry.source),
                message: debug_up_to(&entry.msg, MOST_MESSAGE_CHARS),
            })
            .collect()
    }
}
