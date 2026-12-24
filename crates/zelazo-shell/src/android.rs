//! The whole start of an Android application in one call, so `android_main` is a single line.

use winit::platform::android::activity::AndroidApp;
use zelazo_app::App;
use zelazo_protocol::Server;
use zelazo_test::Harness;

use crate::{Renderer, Shell, WindowOptions, run_app_in};

/// Logcat tag of `log` lines when the application has not installed a logger of its own.
const LOG_TAG: &str = "zelazo";

/// Runs `application` in the activity: installs a logcat logger when there is none, opens the shell, and picks the CPU
/// renderer on the emulator (the GPU drivers of its host crash) where `options.renderer` is `Auto`. Errors are logged.
///
/// Ends the process when the application quits: Android starts the next activity in the process that is still there,
/// and winit makes only one event loop in a process (`EXTERNAL_DEPS.md` WI-17).
pub fn run<A>(app: AndroidApp, application: A, options: WindowOptions) -> !
where
    A: App,
    A::Msg: Send + 'static,
{
    run_with(app, application, options, Server::new)
}

/// Like [`run`], with the `prepare` closure of `run_app_in`: it gets the harness before the window opens, for an
/// application's own theme and assets.
pub fn run_with<A>(
    app: AndroidApp,
    application: A,
    mut options: WindowOptions,
    prepare: impl FnOnce(Harness<A>) -> Server<A>,
) -> !
where
    A: App,
    A::Msg: Send + 'static,
{
    if log::max_level() == log::LevelFilter::Off {
        android_logger::init_once(
            android_logger::Config::default()
                .with_max_level(log::LevelFilter::Info)
                .with_tag(LOG_TAG),
        );
    }
    let result = Shell::for_android(app).and_then(|shell| {
        let emulator = jni_high::android::device::is_emulator().unwrap_or(false);
        if emulator && options.renderer == Renderer::Auto {
            options.renderer = Renderer::Cpu;
        }
        run_app_in(shell, application, options, prepare).map(drop)
    });
    let code = match result {
        Ok(()) => 0,
        Err(error) => {
            log::error!("{error}");
            1
        }
    };
    std::process::exit(code)
}
