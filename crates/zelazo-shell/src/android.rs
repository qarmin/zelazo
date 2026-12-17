//! The whole start of an Android application in one call, so `android_main` is a single line.

use winit::platform::android::activity::AndroidApp;
use zelazo_app::App;
use zelazo_protocol::Server;

use crate::{Renderer, Shell, ShellError, WindowOptions, run_app_in};

/// Logcat tag of `log` lines when the application has not installed a logger of its own.
const LOG_TAG: &str = "zelazo";

/// Runs `application` in the activity: installs a logcat logger when there is none, opens the shell, and picks the CPU
/// renderer on the emulator (the GPU drivers of its host crash) where `options.renderer` is `Auto`. Errors are logged
/// and also returned.
pub fn run<A>(app: AndroidApp, application: A, mut options: WindowOptions) -> Result<(), ShellError>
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
        let emulator = zelazo_android::Android::current().is_some_and(|android| android.is_emulator().unwrap_or(false));
        if emulator && options.renderer == Renderer::Auto {
            options.renderer = Renderer::Cpu;
        }
        run_app_in(shell, application, options, Server::new).map(drop)
    });
    if let Err(error) = &result {
        log::error!("{error}");
    }
    result
}
