use winit::platform::web::EventLoopExtWebSys;
use zelazo_app::{App, Clock, InlineExecutor, Runtime};
use zelazo_protocol::Server;
use zelazo_test::Harness;

use super::Shell;
use crate::options::{ShellError, WindowOptions};

const DEFAULT_VIEWPORT: (u32, u32) = (1024, 768);

impl Shell {
    /// Hands the application to the browser's event loop and returns at once: the page keeps it running.
    pub fn spawn<A: App + 'static>(mut self, server: Server<A>, options: WindowOptions) -> Result<(), ShellError> {
        super::web_control::install(self.event_loop.create_proxy());
        let handler = self.handler(server, options)?;
        self.event_loop.spawn_app(handler);
        Ok(())
    }
}

/// The whole of an application in a browser page: tasks run on the page's thread when it wakes, frames are drawn by
/// the CPU renderer into a canvas, input comes from the canvas. `prepare` is the one of `run_app`.
pub fn run_app_web<A: App + 'static>(
    app: A,
    options: WindowOptions,
    prepare: impl FnOnce(Harness<A>) -> Server<A>,
) -> Result<(), ShellError> {
    let mut shell = Shell::new()?;
    shell.warm_up(options.renderer);
    let executor = InlineExecutor::with_waker(shell.waker());
    let mut runtime = Runtime::new(app, Box::new(executor), Clock::default());
    runtime.keep_log(zelazo_app::message_log_wanted(options.control.is_some()));
    runtime.defer_views();
    let mut harness = Harness::with_runtime(runtime);
    let (width, height) = viewport();
    harness.resize(width, height);
    shell.spawn(prepare(harness), options)
}

/// The page's visible area in CSS pixels, which is the window's size in units of layout.
fn viewport() -> (u32, u32) {
    let size = |value: Result<web_sys::wasm_bindgen::JsValue, web_sys::wasm_bindgen::JsValue>| -> Option<u32> {
        value.ok()?.as_f64().map(|pixels| pixels.max(1.0) as u32)
    };
    web_sys::window().map_or((DEFAULT_VIEWPORT.0, DEFAULT_VIEWPORT.1), |window| {
        (
            size(window.inner_width()).unwrap_or(DEFAULT_VIEWPORT.0),
            size(window.inner_height()).unwrap_or(DEFAULT_VIEWPORT.1),
        )
    })
}
