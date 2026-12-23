use std::{
    marker::PhantomData,
    sync::{Arc, LazyLock},
};

use zelazo_app::{App, Driven, EventData, Modifiers, TextMetrics};
use zelazo_ir::{Code, NodeKey, Severity};
use zelazo_layout::{Layout, Point, Rect};
use zelazo_raster_cpu::{CpuRenderer, Frame};
use zelazo_scene::{Assets, DisplayList, NoAssets};
use zelazo_text::SharedText;
use zelazo_theme::{Color, Typography};
use zelazo_video::RenderDevice;

use crate::{
    error::HarnessError, selector::Selector, tree::DamageKind, video::HarnessAssets, window_stats::WindowStats,
};

/// One text engine for every harness of the process: the embedded fonts are registered once and shaped text is cached
/// across tests. Shaping does not depend on what is cached, so sharing cannot change a pixel.
pub(crate) static SHARED_TEXT: LazyLock<SharedText> = LazyLock::new(SharedText::new);

/// The harness's text engine as the view sees it, so carets are placed with the shaping that paints the text.
pub(crate) struct EngineMetrics(pub(crate) SharedText);

impl TextMetrics for EngineMetrics {
    fn caret_offsets(&self, text: &str, typography: &Typography) -> Arc<[f32]> {
        self.0.with(|engine| engine.caret_offsets(text, typography))
    }

    fn wrapped_carets(
        &self,
        text: &str,
        typography: &Typography,
        width: f32,
        align: zelazo_ir::TextAlign,
    ) -> Option<Arc<[(f32, u32)]>> {
        let places = self
            .0
            .with(|engine| engine.wrapped_carets(text, typography, width, align));
        Some(places.into_iter().map(|place| (place.x, place.line)).collect())
    }
}

/// A window that fell this far behind repaints everything instead of a long list of small pieces.
const MAX_UNSHOWN_REGIONS: usize = 64;

/// When the reference CPU renderer paints a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Raster {
    /// Tests: every frame is rendered whole and the repaint of its damaged regions is checked against it.
    #[default]
    Checked,
    /// A window that shows the CPU frame: only the damaged regions of the previous frame are painted again.
    Incremental,
    /// A window that draws on the GPU: a frame is laid out and turned into a display list, and painted on the CPU
    /// only when somebody asks for the pixels (a screenshot).
    OnDemand,
}

/// Which diagnostics make a test fail. By default every warning and error does; a screen that knowingly triggers one
/// lists its code with `allow`, so the exception is written down next to the test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    pub minimum: Severity,
    pub allowed: Vec<Code>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            minimum: Severity::Warning,
            allowed: Vec::new(),
        }
    }
}

/// How many times one `advance` stops the clock for what comes due on the way.
pub(crate) const MAX_STOPS: usize = 100_000;

/// Runs an application headless: real layout, real text shaping, the reference CPU renderer, and input you script.
/// Nothing needs a window, a GPU or a display, and a given script always produces the same pixels. Everything but
/// the application's type is in [`HarnessCore`], which it dereferences to: one copy of that code serves every
/// application, so a test binary with many applications builds fast; the methods here only give messages and the
/// application their types.
pub struct Harness<A: App> {
    pub(crate) core: HarnessCore,
    pub(crate) typed: PhantomData<fn() -> A>,
}

impl<A: App> std::ops::Deref for Harness<A> {
    type Target = HarnessCore;

    fn deref(&self) -> &HarnessCore {
        &self.core
    }
}

impl<A: App> std::ops::DerefMut for Harness<A> {
    fn deref_mut(&mut self) -> &mut HarnessCore {
        &mut self.core
    }
}

/// The harness of [`Harness`] without the application's type: its messages are [`zelazo_app::AnyMsg`], holding `App::Msg`.
pub struct HarnessCore {
    pub(crate) runtime: Box<dyn Driven>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Physical pixels per unit of layout.
    pub(crate) scale: f32,
    /// What the system covers at the edges of the window, in physical pixels (`set_safe_area`).
    pub(crate) safe_area: zelazo_ir::Edges<f32>,
    pub(crate) text: SharedText,
    pub(crate) renderer: CpuRenderer,
    pub(crate) assets: HarnessAssets,
    pub(crate) tracker: zelazo_behavior::PressTracker,
    /// Where the pointer was last put, when a point was needed; the start of the next drag step.
    pub(crate) pointer: Option<Point>,
    /// The topmost node under the pointer, interactive or not: whose ancestors hear `Hover`.
    pub(crate) under: Option<NodeKey>,
    /// The listeners told the pointer came onto them and not yet that it left, kept apart from `under`: that node
    /// may be gone from the tree while they stay.
    pub(crate) hovering: Vec<NodeKey>,
    /// The node files from another application are dragged over (`Element::on_files`).
    pub(crate) files_over: Option<NodeKey>,
    /// The pressed node got a `Drag` since the button went down, so the release is a drop.
    pub(crate) dragged: bool,
    /// The ancestors of the pressed node, nearest first: one of them takes the press over when the node leaves the
    /// tree before the button goes up.
    pub(crate) press_chain: Vec<NodeKey>,
    /// The modifiers held when the button went down, which every step of its drag carries.
    pub(crate) press_modifiers: Modifiers,
    /// The modifiers held now, as the last press, key or `set_modifiers` reported them.
    pub(crate) held_modifiers: Modifiers,
    /// The word or line a double or triple click selected in a text field: a drag extends by that unit.
    pub(crate) text_drag: Option<crate::text_press::TextDrag>,
    /// A scroll bar held down with the pointer.
    pub(crate) bar_grab: Option<crate::scroll_bar::BarGrab>,
    /// A drag of the pointer scrolls (see `Harness::drag_scrolls`), and the press that may be doing so.
    pub(crate) drag_scroll: bool,
    pub(crate) pan: Option<crate::pan::Panning>,
    /// The `PointerDown` of a finger that may still pan: told to its node only when the finger lifts as a tap.
    pub(crate) late_down: Option<(NodeKey, EventData)>,
    /// The caret and the focus a finger's press would give: they wait until the finger lifts as a tap, so that a swipe
    /// that starts on a text field scrolls the page instead of focusing the field and raising the keyboard.
    pub(crate) late_focus: Option<crate::pointer::LateFocus>,
    /// What glides on after a release at speed.
    pub(crate) flight: Option<crate::pan::Flight>,
    pub(crate) edge_scroll: Option<crate::edge_scroll::EdgeScroll>,
    /// A box that just stopped moving under the pointer, and until when a tap on it only lands on it.
    pub(crate) calm: Option<crate::pan::Calm>,
    /// Content of an elastic box pulled past its end, or springing back.
    pub(crate) overshoot: Option<crate::overshoot::Overshoot>,
    pub(crate) policy: Policy,
    pub(crate) rendered: Option<crate::render::Rendered>,
    pub(crate) dirty: bool,
    /// Color transitions, and when the next frame of the running ones is due on the clock.
    pub(crate) animation: (zelazo_scene::Animator, Option<u64>),
    pub(crate) frames: usize,
    pub(crate) raster: Raster,
    /// Each frame is compared with one from scratch (`E-APP-005`) even when the raster is not `Checked`.
    pub(crate) memory_checked: bool,
    /// The off half of a blinking caret: the view still has it, the frame does not draw it.
    pub(crate) caret_hidden: bool,
    pub(crate) unshown: (DamageKind, Vec<Rect>),
    pub(crate) window_stats: Option<WindowStats>,
    pub(crate) stages: crate::window_stats::Stages,
    pub(crate) views_reported_us: u64,
    /// What the last frame left for the next one, and the count of font changes it must not survive.
    pub(crate) memory: crate::memory::FrameMemory,
    pub(crate) fonts_revision: u64,
    /// The system's fonts are loaded into the engine when a frame first has a text the others lack a character of.
    pub(crate) system_fonts_when_missing: bool,
    pub(crate) loaded_system_fonts: bool,
    pub(crate) glyphs: zelazo_raster_cpu::GlyphCheck,
    pub(crate) differ: zelazo_scene::Differ,
    pub(crate) media: zelazo_raster_cpu::AssetCheck,
    pub(crate) viewer: Option<zelazo_video::Viewer>,
    /// The window is minimized or covered whole: its decoders are told no stream is shown in it.
    pub(crate) occluded: bool,
    /// The window the fields above belong to, and what is kept of the other open windows.
    pub(crate) pane_id: zelazo_ir::WindowId,
    pub(crate) panes: Vec<crate::windows::Pane>,
    pub(crate) key_presses: crate::key_up::KeyPresses,
    pub(crate) text_history: crate::undo::TextHistory,
    pub(crate) opener: Option<crate::modal_focus::Opener>,
}

impl HarnessCore {
    pub fn with_driven(mut runtime: Box<dyn Driven>) -> Self {
        let text = SHARED_TEXT.clone();
        runtime.set_text_metrics(Arc::new(EngineMetrics(text.clone())));
        Self {
            runtime,
            width: 800,
            height: 600,
            scale: 1.0,
            safe_area: zelazo_ir::Edges::all(0.0),
            renderer: CpuRenderer::new(text.clone()),
            text,
            assets: HarnessAssets {
                assets: Box::new(NoAssets),
                videos: None,
            },
            viewer: None,
            occluded: false,
            tracker: zelazo_behavior::PressTracker::default(),
            pointer: None,
            files_over: None,
            under: None,
            hovering: Vec::new(),
            dragged: false,
            press_chain: Vec::new(),
            press_modifiers: Modifiers::NONE,
            held_modifiers: Modifiers::NONE,
            text_drag: None,
            bar_grab: None,
            drag_scroll: false,
            pan: None,
            late_down: None,
            late_focus: None,
            flight: None,
            edge_scroll: None,
            calm: None,
            overshoot: None,
            policy: Policy::default(),
            rendered: None,
            dirty: true,
            animation: Default::default(),
            frames: 0,
            raster: Raster::Checked,
            memory_checked: false,
            caret_hidden: false,
            unshown: (DamageKind::None, Vec::new()),
            window_stats: None,
            stages: crate::window_stats::Stages::default(),
            views_reported_us: 0,
            memory: crate::memory::FrameMemory::default(),
            fonts_revision: 0,
            system_fonts_when_missing: false,
            loaded_system_fonts: false,
            glyphs: zelazo_raster_cpu::GlyphCheck::default(),
            differ: zelazo_scene::Differ::default(),
            media: zelazo_raster_cpu::AssetCheck::default(),
            pane_id: zelazo_ir::WindowId::MAIN,
            panes: Vec::new(),
            key_presses: crate::key_up::KeyPresses::default(),
            text_history: crate::undo::TextHistory::default(),
            opener: None,
        }
    }

    #[must_use]
    pub fn size(mut self, width: u32, height: u32) -> Self {
        (self.width, self.height) = (width, height);
        self.dirty = true;
        self
    }

    /// Changes the window size of a running application; the next frame is painted from scratch.
    pub fn resize(&mut self, width: u32, height: u32) {
        if (self.width, self.height) != (width, height) {
            (self.width, self.height) = (width, height);
            self.rendered = None;
            self.dirty = true;
        }
    }

    /// Tells the application that its window gained or lost the keyboard focus (`App::window_focused`).
    pub fn set_window_focused(&mut self, focused: bool) {
        self.dirty |= self.runtime.set_window_focused(focused);
    }

    /// Tells the view how the window is framed (`ViewCx::window_frame`), as the shell does when the application has to
    /// draw its own title bar and borders.
    pub fn set_window_frame(&mut self, frame: zelazo_app::WindowFrame) {
        self.dirty |= self.runtime.set_window_frame(frame);
    }

    /// Tells the application what the system covers at the edges of the window, in physical pixels (`ViewCx::safe_area`
    /// gets it in units of layout).
    pub fn set_safe_area(&mut self, area: zelazo_ir::Edges<f32>) {
        self.safe_area = area;
    }

    /// The window as on a display with `scale` physical pixels per unit of layout: the frame keeps its size in
    /// pixels and shows less, larger. Rects, the tree and points given to input stay in units of layout.
    #[must_use]
    pub fn scale(mut self, scale: f32) -> Self {
        self.set_scale(scale);
        self
    }

    pub fn set_scale(&mut self, scale: f32) {
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        if self.scale.to_bits() != scale.to_bits() {
            self.scale = scale;
            self.rendered = None;
            self.dirty = true;
        }
    }

    /// Draws or leaves out the text caret, for a window that blinks it; headless the caret is always drawn.
    pub fn set_caret_visible(&mut self, visible: bool) {
        if self.caret_hidden == visible {
            self.caret_hidden = !visible;
            self.dirty = true;
        }
    }

    /// Makes the screen stand (`ViewCx::still`): views read it, and spinning lines stay at the angle they were drawn
    /// with. Off by default, so a test sees what animates by itself; a picture (`--png`) turns it on.
    pub fn set_still(&mut self, still: bool) {
        self.runtime.set_still(still);
        self.animation.0.set_still(still);
        for pane in &mut self.panes {
            pane.set_still(still);
        }
        self.dirty = true;
    }

    #[must_use]
    pub fn still(mut self) -> Self {
        self.set_still(true);
        self
    }

    /// Whether the last frame's view had a text caret (drawn or not).
    pub fn has_caret(&self) -> bool {
        self.rendered.as_ref().is_some_and(|rendered| rendered.has_caret)
    }

    pub fn scale_factor(&self) -> f32 {
        self.scale
    }

    /// For a window: every frame repaints only the damaged regions of the previous one, instead of rendering the
    /// whole window and checking the repaint against it as tests do.
    #[must_use]
    pub fn incremental(mut self) -> Self {
        self.set_raster(Raster::Incremental);
        self
    }

    /// How the CPU renderer scales video frames: a window on a CPU too slow for bilinear sampling picks nearest.
    pub fn set_video_scaling(&mut self, scaling: zelazo_raster_cpu::VideoScaling) {
        self.renderer.set_video_scaling(scaling);
        self.rendered = None;
        self.dirty = true;
    }

    /// The SIMD level the CPU renderer rasterizes with; the reference level unless a window opts into the fastest.
    pub fn set_simd(&mut self, simd: zelazo_raster_cpu::SimdLevel) {
        self.renderer.set_simd(simd);
        self.rendered = None;
        self.dirty = true;
    }

    /// Changes when the CPU renderer paints; the window picks the mode that fits how it shows frames.
    pub fn set_raster(&mut self, raster: Raster) {
        if self.raster != raster {
            self.raster = raster;
            self.rendered = None;
            self.dirty = true;
        }
    }

    /// Compares every frame with one laid out and built from scratch, as `Raster::Checked` does, in any raster mode:
    /// how a window looks for a stale frame memory (`E-APP-005` in the frame's diagnostics).
    pub fn check_memory(&mut self, on: bool) {
        self.memory_checked = on;
    }

    /// Whether something happened since the last frame that may have changed the picture.
    /// The view changed, or something changed in the frame that a window has not shown yet.
    pub fn needs_frame(&self) -> bool {
        self.dirty || self.rendered.is_none() || self.unshown.0 != DamageKind::None || self.animation_due()
    }

    /// Everything that changed in the frame since this was last called, however many frames were rendered in
    /// between (a `tree` request or a hit test renders one too). A window uploads exactly this.
    pub fn take_damage(&mut self) -> Result<(DamageKind, Vec<Rect>), HarnessError> {
        self.ensure_frame()?;
        Ok(std::mem::replace(&mut self.unshown, (DamageKind::None, Vec::new())))
    }

    pub(crate) fn note_damage(&mut self, (kind, regions): (DamageKind, Vec<Rect>)) {
        match (self.unshown.0, kind) {
            (DamageKind::Initial | DamageKind::Full, _) | (_, DamageKind::None) => {}
            (_, DamageKind::Initial | DamageKind::Full) => self.unshown = (kind, Vec::new()),
            (_, DamageKind::Regions) => {
                self.unshown.0 = DamageKind::Regions;
                self.unshown.1.extend(regions);
                if self.unshown.1.len() > MAX_UNSHOWN_REGIONS {
                    self.unshown = (DamageKind::Full, Vec::new());
                }
            }
        }
    }

    #[must_use]
    pub fn assets(mut self, assets: impl Assets + 'static) -> Self {
        self.assets.assets = Box::new(assets);
        self.dirty = true;
        self
    }

    #[must_use]
    pub fn allow(mut self, code: Code) -> Self {
        self.policy.allowed.push(code);
        self
    }

    #[must_use]
    pub fn fail_from(mut self, minimum: Severity) -> Self {
        self.policy.minimum = minimum;
        self
    }

    /// Holds timers back or lets them go; unlike `runtime_mut` it leaves the frame as it is, so a window that holds
    /// timers for the frame it owes does not owe one more because of it.
    pub fn hold_timers(&mut self, hold: bool) {
        self.runtime.hold_timers(hold);
    }

    /// Like `hold_timers` for any open window.
    pub fn hold_timers_of(&mut self, id: zelazo_ir::WindowId, hold: bool) {
        self.runtime.hold_timers_of(id, hold);
    }

    /// The text engine that measures and shapes for this harness; a GPU renderer must shape with the same one.
    pub fn text_engine(&self) -> SharedText {
        self.text.clone()
    }

    pub fn frames_rendered(&self) -> usize {
        self.frames
    }

    pub fn window(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The frame for the current state, rendered on demand and only when something changed since the last one.
    /// In tests (`Raster::Checked`) this frame is what reaches the screen, so the video streams it took count as
    /// presented and the hub learns that the CPU reference renderer draws them; a window tells both itself.
    pub fn frame(&mut self) -> Result<&Frame, HarnessError> {
        self.ensure_frame()?;
        self.paint_if_missing()?;
        if let (Raster::Checked, Some(videos)) = (self.raster, &self.assets.videos) {
            if videos.render_device().is_none() {
                videos.set_render_device(Some(RenderDevice {
                    description: "the CPU reference renderer of a test harness".to_owned(),
                    ..RenderDevice::default()
                }));
            }
            if let Some(viewer) = &self.viewer {
                viewer.mark_presented();
            }
        }
        self.rendered
            .as_ref()
            .and_then(|rendered| rendered.frame.as_ref())
            .ok_or_else(|| HarnessError::NoSuchNode("a rendered frame".to_owned()))
    }

    pub fn layout(&mut self) -> Result<&Layout, HarnessError> {
        self.ensure_frame()?;
        self.hit_layout()
            .ok_or_else(|| HarnessError::NoSuchNode("a layout".to_owned()))
    }

    /// The layout of the last frame, where the pointer finds a node drawn away from its box (`Style::translate`,
    /// `Style::scale`) where it is drawn.
    pub(crate) fn hit_layout(&self) -> Option<&Layout> {
        let rendered = self.rendered.as_ref()?;
        Some(rendered.layout.find_drawn(|layout| {
            let mut drawn = if self.memory.moves == Some(false) {
                Vec::new()
            } else {
                zelazo_scene::drawn_nodes(self.runtime.node(), layout)
            };
            self.drawn_with_overshoot(layout, &mut drawn);
            drawn
        }))
    }

    /// What the current frame draws and the color under it: the input of every renderer, CPU or GPU.
    pub fn display_list(&mut self) -> Result<(&DisplayList, Color), HarnessError> {
        self.paint_input().map(|(list, background, _)| (list, background))
    }

    /// The display list, the color under it and where images come from: all a renderer needs for the frame.
    pub fn paint_input(&mut self) -> Result<(&DisplayList, Color, &dyn Assets), HarnessError> {
        self.ensure_frame()?;
        self.rendered
            .as_ref()
            .map(|rendered| (&*rendered.list, rendered.background, &self.assets as &dyn Assets))
            .ok_or_else(|| HarnessError::NoSuchNode("a display list".to_owned()))
    }

    /// The display list of the current frame to keep or to send to another thread.
    pub fn shared_display_list(&mut self) -> Result<Arc<DisplayList>, HarnessError> {
        self.ensure_frame()?;
        self.rendered
            .as_ref()
            .map(|rendered| Arc::clone(&rendered.list))
            .ok_or_else(|| HarnessError::NoSuchNode("a display list".to_owned()))
    }

    /// Where the list `shared_display_list` returns shows an image, a video, a canvas or a turned layer, rising: a
    /// window takes the pixels of only those when it hands a frame to another thread.
    pub fn media_places(&self) -> &[usize] {
        self.media.places()
    }

    pub(crate) fn ensure_frame(&mut self) -> Result<(), HarnessError> {
        self.follow_runtime();
        if self.pane_id == zelazo_ir::WindowId::MAIN {
            let scale = self.scale;
            self.dirty |= self
                .runtime
                .set_window_size(self.width as f32 / scale, self.height as f32 / scale);
            let area = self.safe_area;
            self.dirty |= self.runtime.set_safe_area(zelazo_ir::Edges {
                top: area.top / scale,
                right: area.right / scale,
                bottom: area.bottom / scale,
                left: area.left / scale,
            });
        }
        if self.flight.is_some() {
            self.fly()?;
        }
        self.scroll_at_edge()?;
        if self.dirty || self.rendered.is_none() || self.animation_due() {
            self.render_frame()?;
            self.dirty = false;
        }
        if self.runtime.wants_window_picture() {
            self.give_window_picture()?;
            self.render_frame()?;
            self.dirty = self.runtime.wants_window_picture();
        }
        Ok(())
    }

    pub fn focus(&mut self, selector: impl Into<Selector>) -> Result<(), HarnessError> {
        let key = self.resolve(selector)?;
        self.runtime.focus(&key)?;
        self.dirty = true;
        Ok(())
    }
}
