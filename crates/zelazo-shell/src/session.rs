use std::sync::Arc;

use serde_json::Value;
use zelazo_app::{App, Key, Modifiers, PointerButton};
use zelazo_gpu::PixelRect;
use zelazo_protocol::{Server, WINDOW_METHOD, answer_requests, parse_line};
use zelazo_scene::{Assets, DisplayList};
use zelazo_test::{DamageKind, Harness, HarnessError, Raster, WindowStats};
use zelazo_theme::Color;
use zelazo_video::Viewer;

use crate::{blink::Blink, clicks::ClickCounter, frame_log::FrameLog, session_file::SessionFile};

mod away;
mod faults;
mod files;
mod ime;
mod overlay_list;
mod pick;
mod pointer;
mod preferred;
mod slow;
mod touchpad;
mod typing;
mod window_method;
mod zoom;

/// A frame to show: the pixels and what changed in them since the last paint.
pub struct Paint<'a> {
    pub size: (u32, u32),
    pub rgba: &'a [u8],
    /// `None` when everything may have changed, an empty list when nothing did.
    pub damage: Option<Vec<PixelRect>>,
    /// The debug overlay to draw over the frame, when it is on.
    pub overlay: Option<DisplayList>,
}

/// What a GPU renderer draws for the current state.
pub struct Scene<'a> {
    pub size: (u32, u32),
    pub list: Arc<DisplayList>,
    /// Where `list` shows an image, a video, a canvas or a turned layer (`HarnessCore::media_places`).
    pub media: Vec<usize>,
    pub background: Color,
    pub assets: &'a dyn Assets,
    /// What changed since the last call: `None` when everything may have, an empty list when nothing did.
    pub damage: Option<Vec<PixelRect>>,
    /// The debug overlay to draw after the list, when it is on.
    pub overlay: Option<DisplayList>,
}

/// One window's worth of input state on top of the application: where the pointer is, which keys are held, which
/// click in a row this is. It knows nothing about winit, so a test can drive it exactly as a window would.
pub struct Session<A: App> {
    server: Server<A>,
    pub(crate) pointer: Option<(f32, f32)>,
    /// The button that went down first and is still held.
    held: Option<PointerButton>,
    /// It was held when the window lost the keyboard, and no release or press came since.
    held_at_blur: bool,
    /// The user typed since the pointer moved.
    pub(crate) hidden_by_typing: bool,
    typing_hides_pointer: bool,
    modifiers: Modifiers,
    pub(crate) clicks: ClickCounter,
    /// What the window did so far; copied into the harness before each request, so `stats` reports it.
    pub counters: WindowStats,
    pub(crate) frames: FrameLog,
    debug_overlay: bool,
    pub(crate) trace_input: bool,
    clock_frozen: bool,
    pub(crate) blink: Blink,
    /// How long the caret stays on, and then off, in every window.
    pub(crate) blink_ms: u64,
    /// The caret of no window blinks: the user or the application asked for that.
    pub(crate) caret_steady: bool,
    /// The blinking is that of the system (`CaretBlink::System`).
    pub(crate) caret_follows_system: bool,
    double_click_ms: u64,
    pub(crate) now_ms: u64,
    /// Wheel movement not applied yet, where the pointer was: a fast wheel sends many events a frame, and each would
    /// build the view, lay it out and hit-test it again, so they are summed and applied once.
    pending_wheel: Option<(f32, f32, f32, f32)>,
    /// Where the pointer dragged to with the button down, not applied yet: summed per frame as the wheel is.
    pending_drag: Option<(f32, f32)>,
    /// Where the pointer moved to over a node that hears it, not applied yet: once a frame too.
    pending_move: Option<(f32, f32)>,
    /// A control client spoke since the pointer last moved: what it hovered is not taken back by the resting pointer.
    client_spoke: bool,
    /// A control client asked the window to close (`window` with `close: true`).
    pub close_requested: bool,
    /// A control client pressed the close button (`window` with `ask_close: true`): the application may refuse.
    pub(crate) close_asked: bool,
    /// A control client asked for this size of the window, in layout units (`window` with `resize`).
    pub(crate) resize_requested: Option<(u32, u32)>,
    /// A control client asked the window to minimize or restore (`window` with `minimized`).
    pub(crate) minimize_requested: Option<bool>,
    /// A control client asked the window to fill its monitor or leave it (`window` with `fullscreen`).
    pub(crate) fullscreen_requested: Option<bool>,
    pub(crate) fingers: crate::touch::Fingers,
    touchpad: touchpad::Touchpad,
    zoom: zoom::Zoom,
    files: files::DraggedFiles,
    pick: pick::Pick,
    faults: faults::Faults,
    /// Where the session is written while somebody wants it (`begin_file`).
    file: Option<SessionFile>,
}

/// The input state of a window that is not the one the session works on now.
#[derive(Default)]
pub(crate) struct SessionPane {
    pointer: Option<(f32, f32)>,
    held: Option<PointerButton>,
    held_at_blur: bool,
    hidden_by_typing: bool,
    clicks: ClickCounter,
    counters: WindowStats,
    frames: FrameLog,
    blink: Blink,
    pending_wheel: Option<(f32, f32, f32, f32)>,
    pending_drag: Option<(f32, f32)>,
    pending_move: Option<(f32, f32)>,
    fingers: crate::touch::Fingers,
    touchpad: touchpad::Touchpad,
    zoom: zoom::Zoom,
    faults: faults::Faults,
}

impl<A: App> Session<A> {
    /// Swaps the input state of the window the session works on with another window's.
    pub(crate) fn trade(&mut self, pane: &mut SessionPane) {
        std::mem::swap(&mut self.pointer, &mut pane.pointer);
        std::mem::swap(&mut self.held, &mut pane.held);
        std::mem::swap(&mut self.held_at_blur, &mut pane.held_at_blur);
        std::mem::swap(&mut self.hidden_by_typing, &mut pane.hidden_by_typing);
        std::mem::swap(&mut self.clicks, &mut pane.clicks);
        std::mem::swap(&mut self.counters, &mut pane.counters);
        std::mem::swap(&mut self.frames, &mut pane.frames);
        std::mem::swap(&mut self.blink, &mut pane.blink);
        std::mem::swap(&mut self.pending_wheel, &mut pane.pending_wheel);
        std::mem::swap(&mut self.pending_drag, &mut pane.pending_drag);
        std::mem::swap(&mut self.pending_move, &mut pane.pending_move);
        std::mem::swap(&mut self.fingers, &mut pane.fingers);
        std::mem::swap(&mut self.touchpad, &mut pane.touchpad);
        std::mem::swap(&mut self.zoom, &mut pane.zoom);
        std::mem::swap(&mut self.faults, &mut pane.faults);
    }

    pub fn new(mut server: Server<A>) -> Self {
        server.set_in_window();
        server.harness_mut().count_frames_by_window();
        Self {
            server,
            pointer: None,
            held: None,
            held_at_blur: false,
            hidden_by_typing: false,
            typing_hides_pointer: true,
            modifiers: Modifiers::NONE,
            clicks: ClickCounter::default(),
            counters: WindowStats::default(),
            frames: FrameLog::default(),
            debug_overlay: false,
            trace_input: false,
            clock_frozen: false,
            blink: Blink::default(),
            blink_ms: crate::blink::BLINK_MS,
            caret_steady: false,
            caret_follows_system: false,
            double_click_ms: crate::clicks::INTERVAL_MS,
            now_ms: 0,
            pending_wheel: None,
            pending_drag: None,
            pending_move: None,
            client_spoke: false,
            close_requested: false,
            close_asked: false,
            resize_requested: None,
            minimize_requested: None,
            fullscreen_requested: None,
            fingers: crate::touch::Fingers::default(),
            touchpad: touchpad::Touchpad::default(),
            zoom: zoom::Zoom::default(),
            files: files::DraggedFiles::default(),
            pick: pick::Pick::default(),
            faults: faults::Faults::default(),
            file: None,
        }
    }

    pub fn harness(&self) -> &Harness<A> {
        self.server.harness()
    }

    /// The harness, with the movement of the pointer and the wheel summed so far applied first: every input and every frame goes through
    /// here, so they all see the content where the wheel left it.
    pub fn harness_mut(&mut self) -> &mut Harness<A> {
        if let Some((x, y)) = self.pending_move.take() {
            self.hover_at(x, y);
        }
        if let Some((x, y)) = self.pending_drag.take() {
            let result = self.server.harness_mut().drag_to(x, y).map(|_| ());
            self.settle(result);
        }
        if let Some((x, y, dx, dy)) = self.pending_wheel.take() {
            let result = self.server.harness_mut().scroll_at(x, y, dx, dy);
            self.settle(result);
        }
        if let Some(step) = self.fingers.take_pinch() {
            let result = self.server.harness_mut().pinch_turn(
                zelazo_test::Selector::Point(step.at.0, step.at.1),
                step.scale,
                step.rotation,
            );
            self.settle(result);
        }
        self.server.harness_mut()
    }

    pub(crate) fn lift_button(&mut self) {
        self.held = None;
    }

    /// What the window's renderer drew, for the request that asks for it; see `Server::set_window_frame`.
    pub fn set_window_frame(&mut self, frame: Option<Result<zelazo_protocol::WindowFrame, String>>) {
        self.server.set_window_frame(frame);
    }

    pub fn into_server(mut self) -> Server<A> {
        self.end_file();
        self.server
    }

    /// Keeps an input the window could not deliver in its counters (`stats.window`, the debug overlay).
    pub(crate) fn refuse(&mut self, error: &HarnessError) {
        log::debug!(target: "zelazo", "input refused: {error}");
        self.counters.last_refusal = Some(error.to_string());
    }

    fn settle<T>(&mut self, result: Result<T, HarnessError>) {
        if let Err(error) = result {
            self.refuse(&error);
        }
        self.restart_blink();
        self.deliver_tasks();
    }

    /// Holds the application's timers while the active window owes a frame (`Runtime::hold_timers`). Not through
    /// `harness_mut`: that would apply the wheel summed so far, and a frame owed would be laid out (and on the CPU
    /// paths painted) once for every request or redraw that toggles the hold instead of once.
    pub fn hold_timers(&mut self, hold: bool) {
        self.server.harness_mut().hold_timers(hold);
    }

    /// Lets the timers go whichever windows hold them; returns those windows for `hold_timers_again`.
    pub fn release_timer_holds(&mut self) -> Vec<zelazo_ir::WindowId> {
        let held = self.server.harness().runtime().timer_holds().to_vec();
        for id in &held {
            self.server.harness_mut().hold_timers_of(*id, false);
        }
        held
    }

    pub fn hold_timers_again(&mut self, held: &[zelazo_ir::WindowId]) {
        for id in held {
            self.server.harness_mut().hold_timers_of(*id, true);
        }
    }

    pub fn timers_held(&self) -> bool {
        !self.server.harness().runtime().timer_holds().is_empty()
    }

    /// Delivers the tasks and the timers that are due even while windows owe frames: a window that has just shown
    /// its frame gives them their turn, so windows that owe frames one after another (videos playing) do not starve
    /// them.
    pub fn deliver_due_timers(&mut self) {
        let held = self.release_timer_holds();
        self.deliver_tasks();
        self.hold_timers_again(&held);
    }

    /// Applies the results of tasks other threads finished; their wakers lead here. New video frames only ask for a
    /// frame and are taken when it is built, so a window slower than its streams still gets to show frames.
    pub fn deliver_tasks(&mut self) {
        // Always: a job leaves the pending count before its waker runs, so the count is 0 by the time we get here.
        self.server.harness_mut().pump_tasks();
    }

    /// The application's clock follows the wall clock of the window.
    pub fn set_time(&mut self, milliseconds: u64) {
        self.now_ms = milliseconds;
        self.harness().clock().set(milliseconds);
    }

    /// When the application's next timer or the next frame of a running transition is due, on the clock
    /// `set_time` keeps.
    pub fn next_timer_ms(&self) -> Option<u64> {
        let harness = self.harness();
        [harness.runtime().next_timer_ms(), harness.next_animation_ms()]
            .into_iter()
            .flatten()
            .min()
    }

    pub fn set_modifiers(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.harness_mut().set_modifiers(modifiers);
    }

    pub fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    pub fn key(&mut self, key: Key) {
        self.key_with(key, self.modifiers);
    }

    /// A key with other modifiers than the ones held: those that only chose the character it types are left out.
    pub fn key_with(&mut self, key: Key, modifiers: Modifiers) {
        if key == Key::Escape && self.picking() {
            self.set_picking(false);
            return;
        }
        self.key_typed(key, modifiers);
        let result = self.harness_mut().press_key(key, modifiers);
        self.settle(result);
    }

    /// Alt was pressed and let go alone. One tapped while a button is held belongs to the drag, which it changes.
    pub fn alt_tapped(&mut self) {
        if self.held.is_none() {
            self.key_with(Key::Alt, Modifiers::NONE);
            self.key_up(Key::Alt);
        }
    }

    /// A key let go: only the node that got its press hears it.
    pub fn key_up(&mut self, key: Key) {
        let modifiers = self.modifiers;
        let result = self.harness_mut().release_key(key, modifiers);
        self.settle(result);
    }

    pub fn resized(&mut self, width: u32, height: u32) {
        self.harness_mut().resize(width, height);
    }

    pub fn needs_frame(&self) -> bool {
        self.pending_wheel.is_some()
            || self.pending_drag.is_some()
            || self.pending_move.is_some()
            || self.fingers.pinch_pending()
            || self.harness().needs_frame()
            || self.harness().video_viewer().is_some_and(Viewer::has_changes)
    }

    pub fn debug_overlay(&self) -> bool {
        self.debug_overlay
    }

    /// The window's clock stands still and only requests move it, so two screenshots of a moving screen are one
    /// picture.
    pub fn clock_frozen(&self) -> bool {
        self.clock_frozen
    }

    pub fn set_clock_frozen(&mut self, frozen: bool) {
        self.clock_frozen = frozen;
    }

    pub fn set_trace_input(&mut self, on: bool) {
        self.trace_input = on;
    }

    /// Shows or hides the debug overlay; returns whether that changed what the window has to show.
    pub fn set_debug_overlay(&mut self, on: bool) -> bool {
        let changed = self.debug_overlay != on;
        self.debug_overlay = on;
        changed
    }

    /// One line of the control protocol. `window` is answered here, because only a window has these numbers;
    /// everything else is the same server a headless run has.
    pub fn request(&mut self, line: &str) -> Option<String> {
        let answer = match parse_line(line) {
            Ok(message) => answer_requests(&message, |request| self.answer(request)),
            Err(refused) => Some(refused),
        };
        answer.map(|answer| answer.to_string())
    }

    /// Answers one request of a line.
    pub(crate) fn answer(&mut self, request: &Value) -> Option<Value> {
        self.publish_stats();
        let answer = if request.get("method").and_then(Value::as_str) == Some(WINDOW_METHOD) {
            self.window_request(request)
        } else {
            // Before the request, so that a screenshot never catches the caret in its off half.
            self.restart_blink();
            self.client_spoke = true;
            self.harness_mut();
            self.server.handle_request(request)
        };
        self.deliver_tasks();
        answer
    }

    /// How the window shows frames; decides when the CPU renderer paints.
    pub fn set_raster(&mut self, raster: Raster) {
        self.harness_mut().set_raster(raster);
    }

    /// Takes what changed since the last call, as pixels for the presenter and with the overlay that shows it.
    fn take_changes(&mut self) -> Result<(Option<Vec<PixelRect>>, Option<DisplayList>), HarnessError> {
        self.harness_mut().take_video_frames()?;
        let (kind, regions) = self.harness_mut().take_damage()?;
        self.hover_under_resting_pointer();
        let size = self.harness().window();
        Ok(match kind {
            DamageKind::None => (Some(Vec::new()), self.overlay_for(Some(&[]))),
            DamageKind::Regions => (
                Some(
                    regions
                        .iter()
                        .filter_map(|r| PixelRect::covering(r.x, r.y, r.width, r.height, size))
                        .collect(),
                ),
                self.overlay_for(Some(&regions)),
            ),
            DamageKind::Initial | DamageKind::Full => (None, self.overlay_for(None)),
        })
    }

    /// Brings the display list up to date and says what changed since the last call; the caller must show it.
    /// For a window that draws on the GPU.
    pub fn scene(&mut self) -> Result<Scene<'_>, HarnessError> {
        let (damage, overlay) = self.take_changes()?;
        let harness = self.harness_mut();
        let size = harness.window();
        let list = harness.shared_display_list()?;
        let media = harness.media_places().to_vec();
        let (_, background, assets) = harness.paint_input()?;
        Ok(Scene {
            size,
            list,
            media,
            background,
            assets,
            damage,
            overlay,
        })
    }

    /// Brings the frame up to date and says what changed since the last call; the caller must show it.
    pub fn paint(&mut self) -> Result<Paint<'_>, HarnessError> {
        let (damage, overlay) = self.take_changes()?;
        Ok(Paint {
            size: self.harness().window(),
            rgba: self.harness_mut().frame()?.data(),
            damage,
            overlay,
        })
    }
}
