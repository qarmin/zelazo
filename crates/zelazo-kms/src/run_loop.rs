use std::{
    io::{Read, Write},
    os::{fd::AsRawFd, unix::net::UnixStream},
    sync::Arc,
    time::{Duration, Instant},
};

use zelazo_app::{App, Clock, Runtime, ThreadPool};
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::{Harness, Raster};

use crate::{
    console::GraphicsMode,
    error::KmsError,
    input::Inputs,
    output::{Display, Output},
    rotation::Rotation,
    stop,
};

const ROTATION_VARIABLE: &str = "ZELAZO_KMS_ROTATION";
/// Upper bound of a wait while a frame is owed, so a busy application still reads its input.
const FRAME_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Clone, Debug, Default)]
pub struct KmsOptions {
    pub output: Output,
    /// How the picture is turned on the panel; `ZELAZO_KMS_ROTATION` (`0`, `90`, `180`, `270`, or weston's
    /// `rotate-270`) wins over it.
    pub rotation: Rotation,
}

impl KmsOptions {
    fn rotation(&self) -> Result<Rotation, KmsError> {
        std::env::var(ROTATION_VARIABLE).map_or(Ok(self.rotation), |text| text.parse())
    }
}

/// Runs the application on the console until the process is stopped or the application closes.
/// `prepare` gets the harness before the first frame, as in `zelazo_shell::run_app`.
pub fn run_app<A>(
    app: A,
    options: &KmsOptions,
    prepare: impl FnOnce(Harness<A>) -> Server<A>,
) -> Result<Server<A>, KmsError>
where
    A: App,
    A::Msg: Send + 'static,
{
    let (wake_reader, wake_writer) = UnixStream::pair().map_err(KmsError::Loop)?;
    wake_reader.set_nonblocking(true).map_err(KmsError::Loop)?;
    wake_writer.set_nonblocking(true).map_err(KmsError::Loop)?;
    let wake_writer = Arc::new(wake_writer);
    let waker: zelazo_app::Waker = Arc::new(move || drop((&*wake_writer).write(&[1])));
    let executor = ThreadPool::with_default_threads(Some(&waker));
    let mut runtime = Runtime::new(app, Box::new(executor), Clock::default());
    runtime.keep_log(zelazo_app::message_log_wanted(false));
    runtime.defer_views();
    let mut session = Session::new(prepare(Harness::with_runtime(runtime)));
    session.harness().runtime().inbox().set_waker(waker);

    let rotation = options.rotation()?;
    let mut display = Display::open(&options.output)?;
    let panel = display.size();
    let app_size = rotation.app_size(panel);
    report(&format!(
        "drawing: the CPU reference renderer on {}, the application {}x{} turned {rotation:?}",
        display.describe(),
        app_size.0,
        app_size.1
    ));
    let _graphics = GraphicsMode::enter();
    stop::catch();
    let mut inputs = Inputs::open(panel, rotation)?;
    session.set_raster(Raster::Incremental);
    session.resized(app_size.0, app_size.1);
    session.harness_mut().runtime_mut().resume_views();

    let started = Instant::now();
    let now_ms = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut stale = true;
    loop {
        session.set_time(now_ms());
        session.deliver_tasks();
        if session.close_requested || stop::asked() {
            session.harness_mut().runtime_mut().close();
            return Ok(session.into_server());
        }
        if session.needs_frame() || stale {
            stale = false;
            show(&mut session, &mut display, rotation)?;
        }
        let wait = if session.needs_frame() {
            Some(FRAME_INTERVAL)
        } else {
            let due = [session.blink(), session.next_timer_ms()].into_iter().flatten().min();
            due.map(|at_ms| Duration::from_millis(at_ms.saturating_sub(now_ms())))
        };
        wait_for_input(&inputs, &wake_reader, wait).map_err(KmsError::Loop)?;
        drain(&wake_reader);
        session.set_time(now_ms());
        inputs.apply(&mut session, now_ms()).map_err(KmsError::Loop)?;
    }
}

fn show<A: App>(session: &mut Session<A>, display: &mut Display, rotation: Rotation) -> Result<(), KmsError> {
    let paint = match session.paint() {
        Ok(paint) => paint,
        Err(error) => {
            log::error!("frame: {error}");
            return Ok(());
        }
    };
    let (width, height) = (paint.size.0 as usize, paint.size.1 as usize);
    let rows = match &paint.damage {
        None => 0..height,
        Some(damage) => {
            let top = damage.iter().map(|rect| rect.y as usize).min();
            let bottom = damage.iter().map(|rect| (rect.y + rect.height) as usize).max();
            match (top, bottom) {
                (Some(top), Some(bottom)) => top..bottom.min(height),
                _ => return Ok(()),
            }
        }
    };
    display.present(paint.rgba, (width, height), rows, rotation)
}

#[expect(
    clippy::print_stderr,
    reason = "without a logger the startup line is for the terminal the application runs in"
)]
fn report(line: &str) {
    if log::max_level() == log::LevelFilter::Off {
        eprintln!("[zelazo] {line}");
    } else {
        log::info!(target: "zelazo", "{line}");
    }
}

fn wait_for_input(inputs: &Inputs, wake: &UnixStream, timeout: Option<Duration>) -> std::io::Result<()> {
    let mut fds = [
        libc::pollfd {
            fd: inputs.fd(),
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: wake.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    let milliseconds = timeout.map_or(-1, |timeout| {
        i32::try_from(timeout.as_millis().max(1)).unwrap_or(i32::MAX)
    });
    // SAFETY: `fds` is a valid array of two initialised `pollfd`s that lives for the whole call.
    let result = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, milliseconds) };
    if result >= 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    if error.kind() == std::io::ErrorKind::Interrupted {
        Ok(())
    } else {
        Err(error)
    }
}

fn drain(wake: &UnixStream) {
    let mut sink = [0_u8; 64];
    while (&*wake).read(&mut sink).is_ok_and(|read| read > 0) {}
}
