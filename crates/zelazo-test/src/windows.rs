//! Windows besides the main one in the harness: every window has its own size, scale, raster mode, frames, memory of the last frame,
//! pointer, drags and animations; the runtime, text engine, assets and policy are shared. Like the runtime, the
//! harness works on the active window, and a `Pane` keeps each of the others until it is selected.

use zelazo_ir::{NodeKey, WindowId};
use zelazo_layout::{Point, Rect};
use zelazo_raster_cpu::CpuRenderer;

use crate::{
    cause::{Owed, Reason},
    harness::HarnessCore,
    tree::DamageKind,
    window_stats::WindowStats,
};

macro_rules! pane {
    ($($field:ident: $type:ty),* $(,)?) => {
        /// What the harness keeps of a window that is not the active one.
        pub(crate) struct Pane {
            id: WindowId,
            $($field: $type,)*
        }

        impl HarnessCore {
            fn trade_pane(&mut self, pane: &mut Pane) {
                std::mem::swap(&mut self.pane_id, &mut pane.id);
                $(std::mem::swap(&mut self.$field, &mut pane.$field);)*
            }
        }
    };
}

pane! {
    width: u32,
    height: u32,
    scale: f32,
    raster: crate::Raster,
    renderer: CpuRenderer,
    tracker: zelazo_behavior::PressTracker,
    pointer: Option<Point>,
    dragged: bool,
    held_button: Option<crate::held_button::HeldButton>,
    bar_grab: Option<crate::scroll_bar::BarGrab>,
    drag_scroll: bool,
    pan: Option<crate::pan::Panning>,
    wheel_hold: Option<crate::wheel::WheelHold>,
    flight: Option<crate::pan::Flight>,
    edge_scroll: Option<crate::edge_scroll::EdgeScroll>,
    middle_scroll: Option<crate::middle_scroll::MiddleScroll>,
    crossing: Option<crate::crossing::Crossing>,
    press_chain: Vec<NodeKey>,
    carry: Option<crate::carry::Carry>,
    calm: Option<crate::pan::Calm>,
    overshoot: Option<crate::overshoot::Overshoot>,
    rendered: Option<crate::render::Rendered>,
    dirty: Owed,
    causes: crate::cause::Causes,
    kept_frames: Option<crate::kept_frames::KeptFrames>,
    animation: (zelazo_scene::Animator, Option<u64>),
    frames: usize,
    caret_hidden: bool,
    unshown: (DamageKind, Vec<Rect>),
    window_stats: Option<WindowStats>,
    memory: crate::memory::FrameMemory,
    glyphs: zelazo_raster_cpu::GlyphCheck,
    differ: zelazo_scene::Differ,
    media: zelazo_raster_cpu::AssetCheck,
    viewer: Option<zelazo_video::Viewer>,
    occluded: bool,
}

fn still_animator(still: bool) -> zelazo_scene::Animator {
    let mut animator = zelazo_scene::Animator::default();
    animator.set_still(still);
    animator
}

impl Pane {
    pub(crate) fn set_still(&mut self, still: bool) {
        self.animation.0.set_still(still);
        self.dirty.add(Reason::Settings);
    }

    /// The fonts behind `text` are others: the next frame is painted from scratch.
    pub(crate) fn take_fonts(&mut self, text: &zelazo_text::SharedText) {
        self.renderer = self.renderer.renewed(text.clone());
        if let Some(rendered) = self.rendered.take() {
            self.memory.dropped_list = Some(rendered.list);
        }
        self.dirty.add(Reason::Settings);
    }

    pub(crate) fn watch(&mut self, videos: &zelazo_video::Videos) {
        self.viewer = Some(videos.viewer());
    }

    /// A window opened like the active one: the same scale, raster mode and counters.
    fn fresh(id: WindowId, (width, height): (u32, u32), like: &HarnessCore) -> Self {
        Self {
            id,
            width,
            height,
            scale: like.scale,
            raster: like.raster,
            renderer: CpuRenderer::new(like.text.clone()),
            tracker: zelazo_behavior::PressTracker::default(),
            pointer: None,
            dragged: false,
            held_button: None,
            bar_grab: None,
            drag_scroll: false,
            pan: None,
            wheel_hold: None,
            flight: None,
            edge_scroll: None,
            middle_scroll: None,
            crossing: None,
            press_chain: Vec::new(),
            carry: None,
            calm: None,
            overshoot: None,
            rendered: None,
            dirty: Owed::new(Reason::Window),
            causes: crate::cause::Causes::default(),
            kept_frames: like.kept_frames.as_ref().map(crate::kept_frames::KeptFrames::fresh),
            animation: (still_animator(like.runtime.is_still()), None),
            frames: 0,
            caret_hidden: false,
            unshown: (DamageKind::None, Vec::new()),
            window_stats: like.window_stats.is_some().then(WindowStats::default),
            memory: crate::memory::FrameMemory::default(),
            glyphs: zelazo_raster_cpu::GlyphCheck::default(),
            differ: zelazo_scene::Differ::default(),
            media: zelazo_raster_cpu::AssetCheck::default(),
            viewer: like.assets.videos.as_ref().map(zelazo_video::Videos::viewer),
            occluded: false,
        }
    }
}

impl HarnessCore {
    /// The open windows, the main one first (see `App::windows`).
    pub fn windows(&mut self) -> Vec<WindowId> {
        self.follow_runtime();
        self.runtime.windows()
    }

    /// The window the harness works on: input, frames, screenshots, the tree and the size are this window's.
    pub fn active_window(&mut self) -> WindowId {
        self.follow_runtime();
        self.pane_id
    }

    /// Makes `id` the active window; false, and nothing changes, when it is not open.
    pub fn select_window(&mut self, id: WindowId) -> bool {
        self.follow_runtime();
        if id == self.pane_id {
            return true;
        }
        if !self.runtime.select_window(id) {
            return false;
        }
        self.follow_runtime();
        true
    }

    /// The user closes a window besides the main one (the button of its title bar); see `App::window_closed`.
    pub fn close_window(&mut self, id: WindowId) -> bool {
        let answered = self.runtime.close_window(id);
        self.follow_runtime();
        answered
    }

    /// Makes the harness work on the window the runtime works on, opens panes for windows the application opened
    /// and forgets the ones it closed.
    pub(crate) fn follow_runtime(&mut self) {
        let open = self.runtime.windows();
        self.panes.retain(|pane| open.contains(&pane.id));
        let wanted = self.runtime.active_window();
        if wanted == self.pane_id {
            return;
        }
        let index = if let Some(index) = self.panes.iter().position(|pane| pane.id == wanted) {
            index
        } else {
            let size = self
                .runtime
                .window_spec(wanted)
                .map_or((self.width, self.height), |spec| (spec.width, spec.height));
            let pane = Pane::fresh(wanted, size, self);
            self.panes.push(pane);
            self.panes.len() - 1
        };
        let mut pane = self.panes.swap_remove(index);
        self.trade_pane(&mut pane);
        // Messages from other windows built this one's view again meanwhile.
        self.dirty.add(Reason::View);
        if open.contains(&pane.id) {
            self.panes.push(pane);
        }
    }
}
