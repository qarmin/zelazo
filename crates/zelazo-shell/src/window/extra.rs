//! Windows besides the main one (`App::windows`): each has its own winit window, painter, render thread and adapter
//! for assistive technologies, and its own frame and input state. The handler works on the main window; an event of
//! another window trades that window's state in, makes it the harness's active window, is handled as the main
//! window's would be, and trades back.

use web_time::Instant;
use winit::{event::WindowEvent, event_loop::ActiveEventLoop};
use zelazo_app::App;
use zelazo_ir::{Cursor, WindowId};
use zelazo_layout::Rect;

use super::{Handler, pacing};
use crate::{
    gfx::{Gfx, Opening},
    options::WindowMode,
    render::Reporter,
    session::SessionPane,
};

/// What the handler keeps of a window while it works on another.
pub(super) struct Place {
    id: WindowId,
    gfx: Option<Gfx>,
    stale: bool,
    redraw_pending: bool,
    cursor: Cursor,
    spare: Option<Vec<u8>>,
    last_shown: Option<Instant>,
    ime: Option<Rect>,
    pacing: pacing::Pacing,
    visibility: super::visibility::Visibility,
    input: SessionPane,
    #[cfg(feature = "accessibility")]
    access: Option<crate::access::Accessibility>,
}

impl<A: App> Handler<A> {
    fn trade_place(&mut self, place: &mut Place) {
        std::mem::swap(&mut self.place_id, &mut place.id);
        std::mem::swap(&mut self.gfx, &mut place.gfx);
        std::mem::swap(&mut self.stale, &mut place.stale);
        std::mem::swap(&mut self.redraw_pending, &mut place.redraw_pending);
        std::mem::swap(&mut self.cursor, &mut place.cursor);
        std::mem::swap(&mut self.spare, &mut place.spare);
        std::mem::swap(&mut self.last_shown, &mut place.last_shown);
        std::mem::swap(&mut self.ime, &mut place.ime);
        std::mem::swap(&mut self.pacing, &mut place.pacing);
        std::mem::swap(&mut self.visibility, &mut place.visibility);
        #[cfg(feature = "accessibility")]
        std::mem::swap(&mut self.access, &mut place.access);
        self.session.trade(&mut place.input);
    }

    /// Runs `work` with `id` as the window the handler and the harness work on; `None` when it is not open.
    pub(super) fn in_window<R>(&mut self, id: WindowId, work: impl FnOnce(&mut Self) -> R) -> Option<R> {
        if id == self.place_id {
            return Some(work(self));
        }
        let index = self.places.iter().position(|place| place.id == id)?;
        let mut place = self.places.swap_remove(index);
        self.trade_place(&mut place);
        self.session.harness_mut().select_window(id);
        let result = work(self);
        self.session.harness_mut().select_window(place.id);
        self.trade_place(&mut place);
        self.places.push(place);
        Some(result)
    }

    /// Answers a control request in the window it is about (`params.window`, the main one without it), whichever
    /// window the handler works on when it comes: its counters, painter, pointer and pixels are that window's. A
    /// batch is about the main window; the server picks the window of each of its requests.
    pub(super) fn answer_in_its_window(&mut self, line: &str, answer: &super::Answer) {
        let id = window_asked(line).unwrap_or(WindowId::MAIN);
        if self.in_window(id, |handler| handler.answer(line, answer)).is_none() {
            // Not open here: the server answers with the windows that are.
            self.answer(line, answer);
        }
    }

    /// The requests that came while the main window's frame was with its render thread, once it is back; answered
    /// here, with the main window's state in the handler, so each can trade in the window it is about.
    pub(super) fn answer_waiting(&mut self) {
        if self.gfx.as_ref().is_some_and(|gfx| gfx.link.busy()) {
            return;
        }
        while let Some((line, answer)) = self.waiting.pop_front() {
            self.answer_in_its_window(&line, &answer);
        }
    }

    /// Which open window a winit window is.
    pub(super) fn window_of(&self, winit: winit::window::WindowId) -> Option<WindowId> {
        let own = |gfx: &Option<Gfx>| gfx.as_ref().is_some_and(|gfx| gfx.window.id() == winit);
        if own(&self.gfx) {
            return Some(self.place_id);
        }
        self.places.iter().find(|place| own(&place.gfx)).map(|place| place.id)
    }

    /// An event of a window besides the main one; closing it is the application's call.
    pub(super) fn other_window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            self.in_window(id, |handler| handler.session.harness_mut().close_window(id));
        } else {
            self.in_window(id, |handler| handler.this_window_event(event_loop, event));
        }
        self.sync_windows(event_loop);
    }

    /// Asks for a frame in every window besides the main one that needs one.
    pub(super) fn request_frames_of_other_windows(&mut self) {
        let ids: Vec<WindowId> = self.places.iter().map(|place| place.id).collect();
        for id in ids {
            self.in_window(id, Self::request_frame_if_needed);
        }
    }

    /// Opens the windows the application lists and closes the ones it dropped.
    pub(super) fn sync_windows(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_none() || self.place_id != WindowId::MAIN {
            return;
        }
        // Not `harness_mut`: it applies the wheel summed so far, so every wheel step would scroll instead of every frame.
        let open = self.session.harness().runtime().windows();
        self.places.retain(|place| open.contains(&place.id));
        for id in open.into_iter().filter(|id| *id != WindowId::MAIN) {
            if !self.places.iter().any(|place| place.id == id) {
                self.open_window(event_loop, id);
            }
        }
    }

    fn open_window(&mut self, event_loop: &ActiveEventLoop, id: WindowId) {
        let Some(spec) = self.session.harness().runtime().window_spec(id).cloned() else {
            return;
        };
        let opening = Opening {
            title: &spec.title,
            size: (spec.width, spec.height),
            mode: WindowMode::Resizable,
            own_decorations: false,
            unscaled: self.options.unscaled,
            renderer: self.options.renderer,
            text: self.session.harness().text_engine(),
            threaded: self.gfx.as_ref().is_some_and(|gfx| gfx.link.threaded()),
            proxy: Reporter {
                proxy: self.proxy.clone(),
                window: id,
            },
            identity: crate::identity::Identity {
                icon: self.options.icon.as_ref(),
                app_id: self.options.app_id.as_deref(),
                min_size: None,
                position: None,
                monitor: None,
                unscaled: self.options.unscaled,
            },
        };
        let mut gfx = match Gfx::new(event_loop, opening) {
            Ok(gfx) => gfx,
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };
        if let Some(made) = gfx.made.take().and_then(|made| made.recv().ok()) {
            if let Some(backend) = made.backend {
                gfx.attempts = made.attempts;
                gfx.backend = backend;
                gfx.device = made.device;
                gfx.ready = true;
            } else {
                self.fail(
                    event_loop,
                    zelazo_gpu::GpuError::NoAdapter(format!("window {}", id.0)).into(),
                );
                return;
            }
        }
        let size = gfx.size;
        #[cfg(feature = "accessibility")]
        let access = self.accessibility(event_loop, &gfx, &spec.title);
        gfx.window.set_visible(true);
        self.places.push(Place {
            id,
            gfx: Some(gfx),
            stale: true,
            redraw_pending: false,
            cursor: Cursor::Arrow,
            spare: None,
            last_shown: None,
            ime: None,
            pacing: pacing::Pacing::new(self.options.max_frame_rate()),
            visibility: super::visibility::Visibility::default(),
            input: SessionPane::default(),
            #[cfg(feature = "accessibility")]
            access,
        });
        self.in_window(id, |handler| {
            if let Some(gfx) = handler.gfx.take() {
                handler.take_on(&gfx);
                handler.gfx = Some(gfx);
            }
            handler.session.resized(size.0, size.1);
            handler.request_frame_if_needed();
        });
    }
}

fn window_asked(line: &str) -> Option<WindowId> {
    if !line.contains("\"window\"") {
        return None;
    }
    let request = serde_json::from_str::<serde_json::Value>(line).ok()?;
    let id = request.pointer("/params/window")?.as_u64()?;
    u32::try_from(id).ok().map(WindowId)
}
