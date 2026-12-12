use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::frame::VideoFrame;
use crate::producer::ProducerReport;
use crate::showing::Showing;
use crate::surface::RenderDevice;
use crate::viewer::Viewer;

type Waker = Arc<dyn Fn() + Send + Sync>;

/// Per stream: what was published, what never reached the screen because a newer frame came first, and how many
/// frames a window presented.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamStats {
    pub published: u64,
    pub replaced_unseen: u64,
    pub last_sequence: u64,
    pub presented: u64,
}

/// The last frame of a stream a window put on screen, and when its presentation returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presented {
    pub sequence: u64,
    pub at: Instant,
}

/// What one window has of the hub: the streams it has not taken since they changed, the sequences it took for the
/// frame it is drawing, and where its last frame showed each stream (`None` before it drew one).
#[derive(Default)]
pub(crate) struct Viewing {
    pub(crate) changed: BTreeSet<String>,
    pub(crate) taken: BTreeMap<String, u64>,
    pub(crate) showing: Option<BTreeMap<String, Showing>>,
}

impl Viewing {
    pub(crate) fn showing(&self, source: &str) -> Showing {
        self.showing.as_ref().map_or(Showing::Unknown, |shown| {
            shown.get(source).copied().unwrap_or(Showing::Hidden)
        })
    }
}

#[derive(Default)]
pub(crate) struct Inner {
    pub(crate) frames: BTreeMap<String, Arc<VideoFrame>>,
    pub(crate) stats: BTreeMap<String, StreamStats>,
    pub(crate) presented: BTreeMap<String, Presented>,
    producers: BTreeMap<String, ProducerReport>,
    /// Streams a producer was made for: waiting for their first frame is not an error.
    announced: BTreeSet<String>,
    waker: Option<Waker>,
    device: Option<RenderDevice>,
    pub(crate) viewers: BTreeMap<u64, Viewing>,
    next_viewer: u64,
}

impl Inner {
    /// The largest size any window draws `source` at; hidden when every window has drawn it hidden, unknown when no
    /// window shows it and one has not drawn yet.
    pub(crate) fn showing(&self, source: &str) -> Showing {
        self.viewers
            .values()
            .map(|viewing| viewing.showing(source))
            .reduce(|one, other| match (one, other) {
                (Showing::Hidden, shown) | (shown, Showing::Hidden) => shown,
                _ => one.larger(other),
            })
            .unwrap_or_default()
    }

    /// A window that may show `source` has not taken its last frame yet; with no window, nobody has.
    fn unseen(&self, source: &str) -> bool {
        self.frames.contains_key(source)
            && (self.viewers.is_empty()
                || self
                    .viewers
                    .values()
                    .any(|viewing| viewing.changed.contains(source) && viewing.showing(source).wanted()))
    }

    fn quiet(&self) -> bool {
        self.viewers.values().all(|viewing| viewing.changed.is_empty())
    }

    /// Every window has `source` to take again; the waker to call when they had taken everything before.
    fn mark_changed(&mut self, source: &str) -> Option<Waker> {
        let was_quiet = self.quiet();
        for viewing in self.viewers.values_mut() {
            if !viewing.changed.contains(source) {
                viewing.changed.insert(source.to_owned());
            }
        }
        was_quiet.then(|| self.waker.clone()).flatten()
    }
}

#[derive(Default)]
pub(crate) struct Shared {
    pub(crate) inner: Mutex<Inner>,
    pub(crate) showing_changed: Condvar,
    pub(crate) taken: Condvar,
    pub(crate) presented: Condvar,
    device_told: Condvar,
}

/// The latest frame of every video stream, shared between the threads that produce frames and the windows that
/// show them (each through its [`Viewer`]). Only the newest frame of a stream is kept: a window that falls behind
/// skips frames, it never queues.
#[derive(Clone, Default)]
pub struct Videos {
    pub(crate) shared: Arc<Shared>,
}

impl Videos {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.shared.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits on `condvar` until `done` holds or `timeout` passes; returns the lock either way.
    fn wait_until(&self, condvar: &Condvar, timeout: Duration, done: impl Fn(&Inner) -> bool) -> MutexGuard<'_, Inner> {
        let deadline = Instant::now().checked_add(timeout);
        let mut inner = self.lock();
        loop {
            let left = deadline.map_or(Duration::MAX, |deadline| {
                deadline.saturating_duration_since(Instant::now())
            });
            if done(&inner) || left.is_zero() {
                return inner;
            }
            inner = condvar
                .wait_timeout(inner, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// A handle for the thread that produces the frames of `source`. The stream is announced from now on: until its
    /// first frame comes it is drawn as nothing (a camera warming up), not as a missing video.
    pub fn source(&self, source: &str) -> FrameSource {
        let wake = {
            let mut inner = self.lock();
            let announced = inner.announced.insert(source.to_owned());
            (announced && !inner.frames.contains_key(source))
                .then(|| inner.mark_changed(source))
                .flatten()
        };
        if let Some(waker) = wake {
            waker();
        }
        FrameSource {
            videos: self.clone(),
            source: source.to_owned(),
        }
    }

    /// Makes `frame` the current one of `source` and returns its sequence number. The waker runs once for every
    /// batch of changes the consumer has not taken yet, so producers faster than the screen wake it once a frame.
    pub fn publish(&self, source: &str, mut frame: VideoFrame) -> u64 {
        let wake = {
            let mut inner = self.lock();
            let unseen = inner.unseen(source);
            let waker = inner.mark_changed(source);
            let stats = inner.stats.entry(source.to_owned()).or_default();
            stats.published += 1;
            stats.replaced_unseen += u64::from(unseen);
            stats.last_sequence += 1;
            frame.sequence = stats.last_sequence;
            let sequence = frame.sequence;
            inner.frames.insert(source.to_owned(), Arc::new(frame));
            (waker, sequence)
        };
        if let (Some(waker), _) = &wake {
            waker();
        }
        wake.1
    }

    /// The stream is gone: its frame is dropped and it is no longer announced, so the video shows as missing.
    pub fn remove(&self, source: &str) {
        let wake = {
            let mut inner = self.lock();
            let announced = inner.announced.remove(source);
            inner.producers.remove(source);
            let had_frame = inner.frames.remove(source).is_some();
            (announced || had_frame).then(|| inner.mark_changed(source)).flatten()
        };
        // A decoder waiting for the window to take the frame of a stream that ended waits no longer.
        self.shared.taken.notify_all();
        if let Some(waker) = wake {
            waker();
        }
    }

    /// A producer was made for `source` and it has no frame yet.
    pub fn waiting(&self, source: &str) -> bool {
        let inner = self.lock();
        inner.announced.contains(source) && !inner.frames.contains_key(source)
    }

    /// The last frame of `source` has not been taken yet by a window that may show it (or there is no window): one
    /// published now would replace it unseen. A source whose frames stand alone (MJPEG, a camera) can skip decoding
    /// while this holds, at no loss.
    pub fn unseen(&self, source: &str) -> bool {
        self.lock().unseen(source)
    }

    /// Blocks while the last frame of `source` is unseen, at most `timeout`; returns whether the windows have taken it.
    /// A decoder that waits here before decoding its newest input decodes once for every frame the window draws.
    pub fn wait_while_unseen(&self, source: &str, timeout: Duration) -> bool {
        !self
            .wait_until(&self.shared.taken, timeout, |inner| !inner.unseen(source))
            .unseen(source)
    }

    pub fn latest(&self, source: &str) -> Option<Arc<VideoFrame>> {
        self.lock().frames.get(source).cloned()
    }

    /// Set by the window once its renderer runs, again when it changes renderer.
    pub fn set_render_device(&self, device: Option<RenderDevice>) {
        self.lock().device = device;
        self.shared.device_told.notify_all();
    }

    /// What the window draws video with; `None` until it has a renderer, so a decoder that wants the same GPU asks
    /// again later.
    pub fn render_device(&self) -> Option<RenderDevice> {
        self.lock().device.clone()
    }

    /// Blocks until a window has a renderer, at most `timeout`, and returns what it draws with: for a decoder made
    /// before the window that wants to open on the same GPU. A test harness tells it at its first rendered frame.
    pub fn wait_render_device(&self, timeout: Duration) -> Option<RenderDevice> {
        self.wait_until(&self.shared.device_told, timeout, |inner| inner.device.is_some())
            .device
            .clone()
    }

    pub fn showing(&self, source: &str) -> Showing {
        self.lock().showing(source)
    }

    /// Blocks while `source` is hidden, at most `timeout`; returns how it is shown then. A decoder that stops
    /// decoding a hidden stream waits here instead of polling.
    pub fn wait_while_hidden(&self, source: &str, timeout: Duration) -> Showing {
        self.wait_until(&self.shared.showing_changed, timeout, |inner| {
            inner.showing(source).wanted()
        })
        .showing(source)
    }

    /// Blocks while `source` is shown as `shown`, at most `timeout`; returns how it is shown then. For a decoder told
    /// that the window is about to draw the stream otherwise (an application zoomed it in), which waits here for the
    /// window to say at what size.
    pub fn wait_while_showing(&self, source: &str, shown: Showing, timeout: Duration) -> Showing {
        self.wait_until(&self.shared.showing_changed, timeout, |inner| {
            inner.showing(source) != shown
        })
        .showing(source)
    }

    /// The last frame of `source` a window presented; `None` before the first.
    pub fn presented(&self, source: &str) -> Option<Presented> {
        self.lock().presented.get(source).copied()
    }

    /// Blocks until a frame of `source` numbered `sequence` or later is presented, at most `timeout`; returns the last
    /// presented one then. For measuring how long a frame takes from its push to the screen.
    pub fn wait_presented(&self, source: &str, sequence: u64, timeout: Duration) -> Option<Presented> {
        self.wait_until(&self.shared.presented, timeout, |inner| {
            inner
                .presented
                .get(source)
                .is_some_and(|shown| shown.sequence >= sequence)
        })
        .presented
        .get(source)
        .copied()
    }

    /// Keeps what the producer of `source` says about its work; the stream is listed in [`Self::stats`] from now on,
    /// also before its first frame (a decoder that fails every input).
    pub fn report(&self, source: &str, report: ProducerReport) {
        let mut inner = self.lock();
        inner.stats.entry(source.to_owned()).or_default();
        inner.producers.insert(source.to_owned(), report);
    }

    /// The last [`Self::report`] of `source`'s producer.
    pub fn producer(&self, source: &str) -> Option<ProducerReport> {
        self.lock().producers.get(source).cloned()
    }

    pub fn stats(&self) -> BTreeMap<String, StreamStats> {
        self.lock().stats.clone()
    }

    /// A window's end of the hub; every window that draws the streams has its own (see [`Viewer`]).
    pub fn viewer(&self) -> Viewer {
        let id = {
            let mut inner = self.lock();
            let id = inner.next_viewer;
            inner.next_viewer += 1;
            let changed = inner.frames.keys().cloned().collect();
            inner.viewers.insert(
                id,
                Viewing {
                    changed,
                    ..Viewing::default()
                },
            );
            id
        };
        Viewer::new(self.clone(), id)
    }

    /// Called from a producer's thread when a change arrives while the windows have taken everything before; at once
    /// when changes already wait, since no later one would call it.
    pub fn set_waker(&self, waker: impl Fn() + Send + Sync + 'static) {
        let waker: Waker = Arc::new(waker);
        let waiting = {
            let mut inner = self.lock();
            inner.waker = Some(Arc::clone(&waker));
            !inner.quiet()
        };
        if waiting {
            waker();
        }
    }
}

impl std::fmt::Debug for Videos {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = self.lock();
        f.debug_struct("Videos")
            .field("streams", &inner.frames.keys().collect::<Vec<_>>())
            .field("viewers", &inner.viewers.len())
            .finish_non_exhaustive()
    }
}

/// The producer's end of one stream: a decoder or camera thread pushes frames into it.
#[derive(Clone, Debug)]
pub struct FrameSource {
    videos: Videos,
    source: String,
}

impl FrameSource {
    pub fn name(&self) -> &str {
        &self.source
    }

    pub fn push(&self, frame: VideoFrame) -> u64 {
        self.videos.publish(&self.source, frame)
    }

    pub fn showing(&self) -> Showing {
        self.videos.showing(&self.source)
    }

    /// The frame the stream shows now, for a producer that pushes it again changed (turned, with another matrix)
    /// while no new one comes.
    pub fn latest(&self) -> Option<Arc<VideoFrame>> {
        self.videos.latest(&self.source)
    }

    pub fn unseen(&self) -> bool {
        self.videos.unseen(&self.source)
    }

    pub fn wait_while_hidden(&self, timeout: Duration) -> Showing {
        self.videos.wait_while_hidden(&self.source, timeout)
    }

    pub fn wait_while_unseen(&self, timeout: Duration) -> bool {
        self.videos.wait_while_unseen(&self.source, timeout)
    }

    pub fn wait_while_showing(&self, shown: Showing, timeout: Duration) -> Showing {
        self.videos.wait_while_showing(&self.source, shown, timeout)
    }

    pub fn presented(&self) -> Option<Presented> {
        self.videos.presented(&self.source)
    }

    pub fn wait_presented(&self, sequence: u64, timeout: Duration) -> Option<Presented> {
        self.videos.wait_presented(&self.source, sequence, timeout)
    }

    /// What the window draws this stream with, for a decoder choosing its GPU; `None` before the window has a renderer.
    pub fn render_device(&self) -> Option<RenderDevice> {
        self.videos.render_device()
    }

    /// Tells whoever reads the window's `stats` what the producer did so far; cheap enough for every frame.
    pub fn report(&self, report: ProducerReport) {
        self.videos.report(&self.source, report);
    }

    pub fn wait_render_device(&self, timeout: Duration) -> Option<RenderDevice> {
        self.videos.wait_render_device(timeout)
    }
}
