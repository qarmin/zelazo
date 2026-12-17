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

use crate::{display::Display, error::KmsError, input::Inputs};

const DEFAULT_DEVICE: &str = "/dev/dri/card0";
const DEVICE_VARIABLE: &str = "ZELAZO_DRM_DEVICE";
/// Upper bound of a wait while a frame is owed, so a busy application still reads its input.
const FRAME_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Clone, Debug, Default)]
pub struct KmsOptions {
    /// The DRM device; `ZELAZO_DRM_DEVICE`, else `/dev/dri/card0`.
    pub device: Option<String>,
}

impl KmsOptions {
    fn device(&self) -> String {
        self.device
            .clone()
            .or_else(|| std::env::var(DEVICE_VARIABLE).ok())
            .unwrap_or_else(|| DEFAULT_DEVICE.to_owned())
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
    runtime.defer_views();
    let mut session = Session::new(prepare(Harness::with_runtime(runtime)));
    session.harness().runtime().inbox().set_waker(waker);

    let mut display = Display::open(&options.device())?;
    let size = display.size();
    let mut inputs = Inputs::open(size)?;
    session.set_raster(Raster::Incremental);
    session.resized(size.0, size.1);
    session.harness_mut().runtime_mut().resume_views();

    let started = Instant::now();
    let now_ms = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut stale = true;
    loop {
        session.set_time(now_ms());
        session.deliver_tasks();
        if session.close_requested {
            session.harness_mut().runtime_mut().close();
            return Ok(session.into_server());
        }
        if session.needs_frame() || stale {
            stale = false;
            show(&mut session, &mut display)?;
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

fn show<A: App>(session: &mut Session<A>, display: &mut Display) -> Result<(), KmsError> {
    let paint = match session.paint() {
        Ok(paint) => paint,
        Err(error) => {
            log::error!("frame: {error}");
            return Ok(());
        }
    };
    let height = paint.size.1 as usize;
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
    display.present(paint.rgba, rows)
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
