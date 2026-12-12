//! GPU time of a frame from a `TIME_ELAPSED` query around its commands, read frames later without waiting for the
//! GPU.

use glow::HasContext;

use super::GlLevel;

/// Frames whose queries may be pending at once; a frame finding none free is not measured.
const SLOTS: usize = 3;
const GPU_DISJOINT_EXT: u32 = 0x8FBB;

#[derive(Clone, Copy)]
enum Slot {
    Free,
    Running,
    Pending {
        frame: u64,
    },
    /// Waits for the GPU like the others, its time unused: the first query of a context, or one ended by the next
    /// frame after its own failed half way.
    Abandoned,
}

/// What gives a context its time queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlTimeSource {
    /// OpenGL 3.3.
    Core,
    /// OpenGL ES with `GL_EXT_disjoint_timer_query`, which reports when its clock jumped (power states, another
    /// context) and so spoiled the pending results.
    Disjoint,
    /// `GL_EXT_timer_query`, which Vivante's OpenGL ES driver offers instead (GC2000+, 6.4.11).
    TimerQuery,
}

impl GlTimeSource {
    fn of(gl: &glow::Context, level: GlLevel) -> Option<Self> {
        if level == GlLevel::Desktop {
            return Some(Self::Core);
        }
        let extensions = gl.supported_extensions();
        if extensions.contains("GL_EXT_disjoint_timer_query") {
            Some(Self::Disjoint)
        } else if extensions.contains("GL_EXT_timer_query") {
            Some(Self::TimerQuery)
        } else {
            None
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Core => "OpenGL 3.3 time queries",
            Self::Disjoint => "GL_EXT_disjoint_timer_query",
            Self::TimerQuery => "GL_EXT_timer_query",
        }
    }
}

/// The frame whose query runs; `GlTimer::end` takes it.
#[must_use]
pub struct GlTiming(usize);

/// Measures how long the GPU spends on the commands of a frame.
pub struct GlTimer {
    queries: Vec<(glow::Query, Slot)>,
    source: GlTimeSource,
    frames: u64,
    newest: Option<(u64, u64)>,
}

impl GlTimer {
    /// `None` when the context cannot time its commands.
    pub fn new(gl: &glow::Context, level: GlLevel) -> Option<Self> {
        let source = GlTimeSource::of(gl, level)?;
        // SAFETY: the context is current (the module's contract).
        let queries = (0..SLOTS)
            .map(|_| unsafe { gl.create_query() }.map(|query| (query, Slot::Free)))
            .collect::<Result<_, _>>()
            .ok()?;
        Some(Self {
            queries,
            source,
            frames: 0,
            newest: None,
        })
    }

    pub const fn source(&self) -> GlTimeSource {
        self.source
    }

    /// Starts timing the commands that follow; `None` while every query waits for the GPU.
    pub fn begin(&mut self, gl: &glow::Context) -> Option<GlTiming> {
        if let Some(running) = self.queries.iter_mut().find(|(_, slot)| matches!(slot, Slot::Running)) {
            // SAFETY: the context is current and the query is the active one.
            unsafe { gl.end_query(glow::TIME_ELAPSED) };
            running.1 = Slot::Abandoned;
        }
        let (index, (query, slot)) = self
            .queries
            .iter_mut()
            .enumerate()
            .find(|(_, (_, slot))| matches!(slot, Slot::Free))?;
        // SAFETY: the context is current and no other time query is active.
        unsafe { gl.begin_query(glow::TIME_ELAPSED, *query) };
        *slot = Slot::Running;
        Some(GlTiming(index))
    }

    pub fn end(&mut self, gl: &glow::Context, GlTiming(index): GlTiming) {
        // SAFETY: the context is current and the query of `index` is the active one.
        unsafe { gl.end_query(glow::TIME_ELAPSED) };
        self.frames += 1;
        // Mesa's llvmpipe answers the first time query of a context with its clock instead of the time elapsed.
        if let Some((_, slot)) = self.queries.get_mut(index) {
            *slot = if self.frames == 1 {
                Slot::Abandoned
            } else {
                Slot::Pending { frame: self.frames }
            };
        }
    }

    /// Microseconds the GPU spent on the newest frame whose query finished so far, without waiting.
    pub fn latest_us(&mut self, gl: &glow::Context) -> Option<u64> {
        // SAFETY: the context is current (the module's contract).
        let spoiled = self.source == GlTimeSource::Disjoint && unsafe { gl.get_parameter_i32(GPU_DISJOINT_EXT) } != 0;
        for (query, slot) in &mut self.queries {
            let frame = match *slot {
                Slot::Pending { frame } => Some(frame),
                Slot::Abandoned => None,
                Slot::Free | Slot::Running => continue,
            };
            // SAFETY: the context is current and the query has ended.
            let ready = unsafe { gl.get_query_parameter_u32(*query, glow::QUERY_RESULT_AVAILABLE) } != 0;
            if !ready {
                continue;
            }
            // SAFETY: as above, and its result is available.
            let nanoseconds = unsafe { gl.get_query_parameter_u64(*query, glow::QUERY_RESULT) };
            *slot = Slot::Free;
            if let Some(frame) = frame.filter(|_| !spoiled)
                && self.newest.is_none_or(|(newest, _)| newest < frame)
            {
                self.newest = Some((frame, nanoseconds.saturating_add(500) / 1000));
            }
        }
        self.newest.map(|(_, micros)| micros)
    }
}
