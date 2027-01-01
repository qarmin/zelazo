use std::{
    sync::{Arc, mpsc},
    thread::JoinHandle,
};

use winit::window::Window;
use zelazo_gpu::{Attempt, GpuError};
use zelazo_raster_cpu::Frame as Picture;
use zelazo_video::RenderDevice;

use crate::{
    frame::Frame,
    options::ShellError,
    painter::{Painter, Report},
    window::ShellEvent,
};

/// What the painter did with the frame it was given, if any, and the picture it drew.
type Captured = (Option<Result<Report, GpuError>>, Result<Picture, String>);

pub(crate) enum Job {
    Resize(u32, u32),
    Frame(Box<Frame>),
    Capture(Option<Box<Frame>>, mpsc::Sender<Captured>),
    /// Answers whether the painter kept its device and only let go of the surface.
    Suspend(mpsc::Sender<bool>),
    Resume(Arc<Window>),
}

/// What the window learns of a painter its render thread made: every backend tried, and what draws (`None` when
/// none could be made).
pub(crate) struct Made {
    pub attempts: Vec<Attempt>,
    pub backend: Option<String>,
    pub device: RenderDevice,
}

/// Makes the painter on the render thread.
#[cfg(feature = "glow")]
pub(crate) type Maker = Box<dyn FnOnce() -> (Option<Painter>, Made) + Send>;

/// The way from the window thread to the painter.
pub(crate) enum Link {
    /// The painter runs on the window thread and a frame is on screen when `show` returns.
    Inline(Box<Guarded>),
    /// The painter has its own thread, so preparing a frame for the GPU and waiting for the display do not hold
    /// up input and the application. One frame is in flight at most; its report comes back as a window event.
    Thread {
        jobs: Option<mpsc::Sender<Job>>,
        thread: Option<JoinHandle<()>>,
        in_flight: bool,
    },
}

/// Where the render thread of a window sends the reports of its frames.
#[derive(Clone)]
pub(crate) struct Reporter {
    pub proxy: winit::event_loop::EventLoopProxy<ShellEvent>,
    pub window: zelazo_ir::WindowId,
    /// Which painter of the window it is, counted from 0: a report of one the window gave up is nobody's.
    pub painter: u32,
}

/// A painter whose panic is a failed frame, as an error is: a driver or a renderer that gives up must not take the
/// application with it, nor leave the window waiting for a report that never comes.
pub(crate) struct Guarded {
    painter: Painter,
    fail_in: Option<u32>,
}

impl Guarded {
    pub fn new(painter: Painter, nth: u32) -> Self {
        Self {
            painter,
            fail_in: crate::fallback::fails_at(nth),
        }
    }

    fn show(&mut self, frame: Frame) -> Result<Report, GpuError> {
        let fails = match &mut self.fail_in {
            Some(left) => {
                *left = left.saturating_sub(1);
                *left == 0
            }
            None => false,
        };
        let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if fails {
                self.painter.fail()?;
            }
            self.painter.show(frame)
        }));
        drawn.unwrap_or_else(|panic| {
            let text = panic.downcast_ref::<String>().map(String::as_str);
            let text = text.or_else(|| panic.downcast_ref::<&str>().copied());
            Err(GpuError::Panicked(text.unwrap_or("without a message").to_owned()))
        })
    }
}

impl Link {
    pub fn new(painter: Painter, threaded: bool, proxy: Reporter) -> Result<Self, ShellError> {
        if !threaded {
            return Ok(Self::Inline(Box::new(Guarded::new(painter, proxy.painter))));
        }
        let (jobs, queue) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("zelazo-render".to_owned())
            .spawn(move || run(painter, &queue, &proxy))
            .map_err(|error| ShellError::RenderThread(error.to_string()))?;
        Ok(Self::Thread {
            jobs: Some(jobs),
            thread: Some(thread),
            in_flight: false,
        })
    }

    /// A render thread that makes its painter first: a context and its programs take a weak device tens of
    /// milliseconds, in which the window's thread builds the first frame. What was made comes through the receiver;
    /// frames sent before it wait in the queue.
    #[cfg(feature = "glow")]
    pub fn making(make: Maker, proxy: Reporter) -> Result<(Self, mpsc::Receiver<Made>), ShellError> {
        let (jobs, queue) = mpsc::channel();
        let (made_sender, made) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("zelazo-render".to_owned())
            .spawn(move || {
                let (painter, outcome) = make();
                if made_sender.send(outcome).is_ok()
                    && let Some(painter) = painter
                {
                    run(painter, &queue, &proxy);
                }
            })
            .map_err(|error| ShellError::RenderThread(error.to_string()))?;
        let link = Self::Thread {
            jobs: Some(jobs),
            thread: Some(thread),
            in_flight: false,
        };
        Ok((link, made))
    }

    /// No painter: what it is given goes nowhere.
    pub fn none() -> Self {
        Self::Thread {
            jobs: None,
            thread: None,
            in_flight: false,
        }
    }

    pub fn threaded(&self) -> bool {
        matches!(self, Self::Thread { .. })
    }

    /// A frame is with the render thread and its report has not arrived.
    pub fn busy(&self) -> bool {
        matches!(self, Self::Thread { in_flight: true, .. })
    }

    fn send(&self, job: Job) -> Result<(), ShellError> {
        let Self::Thread { jobs: Some(jobs), .. } = self else {
            return Ok(());
        };
        jobs.send(job)
            .map_err(|_| ShellError::RenderThread("it stopped while the window was open".to_owned()))
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), ShellError> {
        match self {
            Self::Inline(painter) => {
                painter.painter.resize(width, height);
                Ok(())
            }
            Self::Thread { .. } => self.send(Job::Resize(width, height)),
        }
    }

    /// Shows the frame. The report is returned when the painter is inline, and arrives as `ShellEvent::Frame`
    /// when it has a thread; until `reported` the link is busy.
    pub fn show(&mut self, frame: Frame) -> Result<Option<Report>, ShellError> {
        match self {
            Self::Inline(painter) => Ok(Some(painter.show(frame)?)),
            Self::Thread { .. } => {
                self.send(Job::Frame(Box::new(frame)))?;
                if let Self::Thread { in_flight, .. } = self {
                    *in_flight = true;
                }
                Ok(None)
            }
        }
    }

    /// Shows `frame` when there is one and reads back what the window holds then. It waits for the render thread,
    /// which must not have a frame in flight.
    pub fn capture(&mut self, frame: Option<Frame>) -> Result<(Option<Report>, Result<Picture, String>), ShellError> {
        let (report, drawn) = match self {
            Self::Inline(painter) => (frame.map(|frame| painter.show(frame)), painter.painter.capture()),
            Self::Thread { .. } => {
                let (sender, receiver) = mpsc::channel();
                self.send(Job::Capture(frame.map(Box::new), sender))?;
                receiver
                    .recv()
                    .map_err(|_| ShellError::RenderThread("it stopped while the window was open".to_owned()))?
            }
        };
        Ok((report.transpose()?, drawn))
    }

    /// Lets go of the window's surface while the painter, the device and the render thread stay; false when the painter
    /// cannot and the whole window has to go.
    pub fn suspend(&mut self) -> Result<bool, ShellError> {
        match self {
            Self::Inline(painter) => Ok(painter.painter.suspend()),
            Self::Thread { .. } => {
                let (sender, receiver) = mpsc::channel();
                self.send(Job::Suspend(sender))?;
                receiver
                    .recv()
                    .map_err(|_| ShellError::RenderThread("it stopped while the window was open".to_owned()))
            }
        }
    }

    pub fn resume(&mut self, window: &Arc<Window>) -> Result<(), ShellError> {
        match self {
            Self::Inline(painter) => Ok(painter.painter.resume(window)?),
            Self::Thread { .. } => self.send(Job::Resume(Arc::clone(window))),
        }
    }

    pub fn reported(&mut self) {
        if let Self::Thread { in_flight, .. } = self {
            *in_flight = false;
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        if let Self::Thread { jobs, thread, .. } = self {
            // The thread ends when its queue closes; the surface must be gone before the window is.
            drop(jobs.take());
            if let Some(thread) = thread.take() {
                drop(thread.join());
            }
        }
    }
}

fn run(painter: Painter, queue: &mpsc::Receiver<Job>, proxy: &Reporter) {
    let mut painter = Guarded::new(painter, proxy.painter);
    // The loop is gone only when the window closed.
    let tell = |report| {
        let event = ShellEvent::Frame(proxy.window, proxy.painter, report);
        proxy.proxy.send_event(event).is_ok()
    };
    for job in queue {
        match job {
            Job::Resize(width, height) => painter.painter.resize(width, height),
            Job::Frame(frame) => {
                let report = painter.show(*frame);
                let failed = report.is_err();
                if !tell(report) || failed {
                    return;
                }
            }
            Job::Suspend(answer) => {
                let kept = painter.painter.suspend();
                if answer.send(kept).is_err() || !kept {
                    return;
                }
            }
            Job::Resume(window) => {
                if let Err(error) = painter.painter.resume(&window) {
                    tell(Err(error));
                    return;
                }
            }
            Job::Capture(frame, answer) => {
                let report = frame.map(|frame| painter.show(*frame));
                let failed = report.as_ref().is_some_and(Result::is_err);
                if answer.send((report, painter.painter.capture())).is_err() || failed {
                    return;
                }
            }
        }
    }
}
