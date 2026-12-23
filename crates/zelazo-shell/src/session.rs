use std::sync::Arc;

use serde_json::Value;
use zelazo_app::{App, Key, Modifiers};
use zelazo_gpu::PixelRect;
use zelazo_protocol::{Server, WINDOW_METHOD};
use zelazo_scene::{Assets, DisplayList};
use zelazo_test::{DamageKind, Harness, HarnessError, Raster, WindowStats};
use zelazo_theme::Color;
use zelazo_video::Viewer;

use crate::{blink::Blink, clicks::ClickCounter, frame_log::FrameLog};

mod files;
mod ime;
mod overlay_list;
mod pick;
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
    button_down: bool,
    modifiers: Modifiers,
    clicks: ClickCounter,
    press_number: u8,
    /// What the window did so far; copied into the harness before each request, so `stats` reports it.
    pub counters: WindowStats,
    pub(crate) frames: FrameLog,
    debug_overlay: bool,
    pub(crate) trace_input: bool,
    clock_frozen: bool,
    pub(crate) blink: Blink,
    /// How long the caret stays on, and then off, in every window.
    pub(crate) blink_ms: u64,
    pub(crate) now_ms: u64,
    /// Wheel movement not applied yet, where the pointer was: a fast wheel sends many events a frame, and each would
    /// build the view, lay it out and hit-test it again, so they are summed and applied once.
    pending_wheel: Option<(f32, f32, f32, f32)>,
    /// Where the pointer dragged to with the button down, not applied yet: summed per frame as the wheel is.
    pending_drag: Option<(f32, f32)>,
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
    zoom: zoom::Zoom,
    files: files::DraggedFiles,
    pick: pick::Pick,
}

/// The input state of a window that is not the one the session works on now.
#[derive(Default)]
pub(crate) struct SessionPane {
    pointer: Option<(f32, f32)>,
    button_down: bool,
    clicks: ClickCounter,
    press_number: u8,
    counters: WindowStats,
    frames: FrameLog,
    blink: Blink,
    pending_wheel: Option<(f32, f32, f32, f32)>,
    pending_drag: Option<(f32, f32)>,
    fingers: crate::touch::Fingers,
    zoom: zoom::Zoom,
}

impl SessionPane {
    pub(crate) fn fresh() -> Self {
        Self {
            press_number: 1,
            ..Self::default()
        }
    }
}

impl<A: App> Session<A> {
    /// Swaps the input state of the window the session works on with another window's.
    pub(crate) fn trade(&mut self, pane: &mut SessionPane) {
        std::mem::swap(&mut self.pointer, &mut pane.pointer);
        std::mem::swap(&mut self.button_down, &mut pane.button_down);
        std::mem::swap(&mut self.clicks, &mut pane.clicks);
        std::mem::swap(&mut self.press_number, &mut pane.press_number);
        std::mem::swap(&mut self.counters, &mut pane.counters);
        std::mem::swap(&mut self.frames, &mut pane.frames);
        std::mem::swap(&mut self.blink, &mut pane.blink);
        std::mem::swap(&mut self.pending_wheel, &mut pane.pending_wheel);
        std::mem::swap(&mut self.pending_drag, &mut pane.pending_drag);
        std::mem::swap(&mut self.fingers, &mut pane.fingers);
        std::mem::swap(&mut self.zoom, &mut pane.zoom);
    }

    pub fn new(mut server: Server<A>) -> Self {
        server.set_in_window();
        Self {
            server,
            pointer: None,
            button_down: false,
            modifiers: Modifiers::NONE,
            clicks: ClickCounter::default(),
            press_number: 1,
            counters: WindowStats::default(),
            frames: FrameLog::default(),
            debug_overlay: false,
            trace_input: false,
            clock_frozen: false,
            blink: Blink::default(),
            blink_ms: crate::blink::BLINK_MS,
            now_ms: 0,
            pending_wheel: None,
            pending_drag: None,
            client_spoke: false,
            close_requested: false,
            close_asked: false,
            resize_requested: None,
            minimize_requested: None,
            fullscreen_requested: None,
            fingers: crate::touch::Fingers::default(),
            zoom: zoom::Zoom::default(),
            files: files::DraggedFiles::default(),
            pick: pick::Pick::default(),
        }
    }

    pub fn harness(&self) -> &Harness<A> {
        self.server.harness()
    }

    /// The harness, with any wheel movement summed so far applied first: every input and every frame goes through
    /// here, so they all see the content where the wheel left it.
    pub fn harness_mut(&mut self) -> &mut Harness<A> {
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
        self.button_down = false;
    }

    /// What the window's renderer drew, for the request that asks for it; see `Server::set_window_frame`.
    pub fn set_window_frame(&mut self, frame: Option<Result<zelazo_protocol::WindowFrame, String>>) {
        self.server.set_window_frame(frame);
    }

    pub fn into_server(self) -> Server<A> {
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

    /// The display's physical pixels per unit of layout; the window keeps its size in pixels and is laid out again.
    /// The pointer is at this physical pixel of the window.
    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        let scale = self.harness().scale_factor();
        let (x, y) = (x / scale, y / scale);
        // A wheel request repeats the position; applying the summed wheel here would rebuild the view per turn.
        if self.pointer == Some((x, y)) && !self.button_down && self.pending_wheel.is_some() {
            return;
        }
        self.pointer = Some((x, y));
        self.client_spoke = false;
        if self.button_down {
            self.pending_drag = Some((x, y));
            return;
        }
        // Most moves stay over the same node; only a change of the hovered node is worth a frame.
        let over = self.harness_mut().hovered_at(x, y).ok().flatten();
        let runtime = self.harness().runtime();
        let reads_pointer = over.as_ref().is_some_and(|key| runtime.view_reads_pointer_over(key));
        let result = if over.as_ref() == self.harness().runtime().ui().hover.as_ref() && !reads_pointer {
            Ok(())
        } else {
            self.harness_mut().hover((x, y))
        };
        self.settle(result);
        self.follow_pick();
    }

    /// The content moved under a pointer that did not (a wheel turn, a glide, a node that appeared there): what is
    /// under it now is hovered as if it had moved, in the next frame.
    fn hover_under_resting_pointer(&mut self) {
        let (Some((x, y)), false, false) = (self.pointer, self.button_down, self.client_spoke) else {
            return;
        };
        let over = self.server.harness_mut().resolve((x, y)).ok();
        if over.as_ref() != self.harness().runtime().ui().hover.as_ref() {
            let result = self.server.harness_mut().hover((x, y));
            self.settle(result);
        }
    }

    pub fn pointer_left(&mut self) {
        self.pointer = None;
        self.follow_pick();
        if !self.button_down && self.harness().runtime().ui().hover.is_some() {
            self.harness_mut().pointer_leave();
        }
    }

    /// The main button went down or up where the pointer is; `at_ms` tells double clicks from slow ones.
    pub fn button(&mut self, down: bool, at_ms: u64) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        if down && self.pick_here(x, y) {
            return;
        }
        let result = if down {
            self.button_down = true;
            self.press_number = self.clicks.press(at_ms, x, y);
            let (modifiers, number) = (self.modifiers, self.press_number);
            self.harness_mut().press_at((x, y), modifiers, number)
        } else if self.button_down {
            self.button_down = false;
            let number = self.press_number;
            self.harness_mut().release_at((x, y), number).map(|_| ())
        } else {
            Ok(())
        };
        self.settle(result);
    }

    /// The secondary button went down where the pointer is.
    pub fn context_click(&mut self) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        let result = self
            .harness_mut()
            .context_click(zelazo_test::Selector::Point(x, y))
            .map(drop);
        self.settle(result);
    }

    /// The middle button went down where the pointer is.
    pub fn middle_click(&mut self) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        let result = self
            .harness_mut()
            .middle_click(zelazo_test::Selector::Point(x, y))
            .map(drop);
        self.settle(result);
    }

    /// The back or forward side button went down where the pointer is.
    pub fn nav_click(&mut self, button: zelazo_app::PointerButton) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        let result = self
            .harness_mut()
            .nav_click(zelazo_test::Selector::Point(x, y), button)
            .map(drop);
        self.settle(result);
    }

    /// A wheel or touchpad delta in units of layout of content movement.
    pub fn wheel(&mut self, dx: f32, dy: f32) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        let ctrl = self.modifiers.ctrl;
        // Not through `harness_mut`: that would apply the wheel summed so far and defeat the summing.
        // A zoom view that asked for it zooms with the plain wheel and scrolls with Ctrl.
        if ctrl != self.server.harness_mut().wheel_zooms_at(x, y) && self.zoom_by_wheel((x, y), dy) {
            return;
        }
        self.pending_wheel = match self.pending_wheel {
            Some((at_x, at_y, sum_x, sum_y)) if (at_x, at_y) == (x, y) => Some((x, y, sum_x + dx, sum_y + dy)),
            _ => {
                // The pointer moved since: what was summed belongs where it was.
                if self.pending_wheel.is_some() {
                    self.harness_mut();
                }
                Some((x, y, dx, dy))
            }
        };
    }

    pub fn key(&mut self, key: Key) {
        if key == Key::Escape && self.picking() {
            self.set_picking(false);
            return;
        }
        let modifiers = self.modifiers;
        let result = self.harness_mut().press_key(key, modifiers);
        self.settle(result);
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
        self.publish_stats();
        let answer = match serde_json::from_str::<Value>(line) {
            Ok(request) if request.get("method").and_then(Value::as_str) == Some(WINDOW_METHOD) => {
                self.window_request(&request)
            }
            _ => {
                // Before the request, so that a screenshot never catches the caret in its off half.
                self.restart_blink();
                self.client_spoke = true;
                self.harness_mut();
                self.server.handle_line(line)
            }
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
