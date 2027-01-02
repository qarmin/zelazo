//! The `window` method of the control protocol: only a window has these numbers and this input.

use serde_json::{Value, json};
use zelazo_app::{App, PointerButton};
use zelazo_ir::WindowId;
use zelazo_protocol::failure;

use super::Session;

impl<A: App> Session<A> {
    /// The window of `params.window` is the active one while it is answered, the main one without it.
    pub(super) fn window_request(&mut self, request: &Value) -> Option<Value> {
        // Not `self.harness_mut`, which would turn the wheel summed for the next frame now.
        let before = self.server.harness_mut().active_window();
        let asked = request
            .pointer("/params/window")
            .map(|id| self.server.select_window(id));
        let id = match asked.transpose() {
            Ok(id) => id.unwrap_or(WindowId::MAIN),
            Err(error) => return request.get("id").map(|id| failure(id, &error)),
        };
        let answer = self.answer_window(request);
        self.close_as_requested(id, request);
        self.server.harness_mut().select_window(before);
        answer
    }

    /// Closing a window besides the main one is the application's call, however it is asked.
    fn close_as_requested(&mut self, id: WindowId, request: &Value) {
        let is_set = |name: &str| request.pointer(name).and_then(Value::as_bool) == Some(true);
        let (close, ask) = (is_set("/params/close"), is_set("/params/ask_close"));
        if id == WindowId::MAIN {
            self.close_requested |= close;
            self.close_asked |= ask;
        } else if close || ask {
            self.harness_mut().close_window(id);
        }
    }

    fn answer_window(&mut self, request: &Value) -> Option<Value> {
        let wanted = request.pointer("/params/debug_overlay").and_then(Value::as_bool);
        if let Some(on) = wanted {
            self.set_debug_overlay(on);
        }
        if let Some(on) = request.pointer("/params/caret_blink").and_then(Value::as_bool) {
            self.set_caret_blink(on);
        }
        if let Some(frozen) = request.pointer("/params/clock_frozen").and_then(Value::as_bool) {
            self.set_clock_frozen(frozen);
        }
        if let Some(still) = request.pointer("/params/still").and_then(Value::as_bool) {
            self.harness_mut().set_still(still);
        }
        if let Some(zoom) = request.pointer("/params/zoom").and_then(Value::as_f64) {
            self.set_zoom(zoom as f32);
        }
        if let Some(on) = request.pointer("/params/high_contrast").and_then(Value::as_bool) {
            self.harness_mut().set_high_contrast(on);
        }
        if let Some(reduced) = request.pointer("/params/reduced_motion").and_then(Value::as_bool) {
            self.harness_mut().set_reduced_motion(reduced);
        }
        if let Some(scale) = request.pointer("/params/text_scale").and_then(Value::as_f64) {
            match zelazo_theme::TextScale::new(scale as f32) {
                Some(scale) => self.harness_mut().set_text_scale(scale),
                None => log::warn!("window text_scale must be a number: {scale}"),
            }
        }
        if let Some(direction) = request.pointer("/params/direction") {
            match serde_json::from_value(direction.clone()) {
                Ok(direction) => self.harness_mut().set_direction(direction),
                Err(error) => log::warn!("window direction: {error}"),
            }
        }
        // The desktop's dark mode setting as the window would hear it: "light", "dark" or null for none.
        if let Some(scheme) = request.pointer("/params/system_scheme") {
            match serde_json::from_value::<Option<zelazo_theme::Scheme>>(scheme.clone()) {
                Ok(scheme) => self.harness_mut().set_system_scheme(scheme),
                Err(error) => log::warn!("window system_scheme: {error}"),
            }
        }
        // The desktop's accent color as the window would hear it: "#rrggbb" or null for none.
        if let Some(accent) = request.pointer("/params/system_accent") {
            match accent.as_str().map(zelazo_theme::Color::parse).transpose() {
                Ok(color) => self.harness_mut().set_system_accent(color),
                Err(error) => log::warn!("window system_accent: {error}"),
            }
        }
        // A path begins a new file, null ends the one being written.
        match request.pointer("/params/session") {
            Some(Value::String(path)) => self.begin_file(path.as_ref(), "asked for over the protocol"),
            Some(Value::Null) => self.end_file(),
            Some(other) => log::warn!("window session must be a path or null: {other}"),
            None => {}
        }
        if let Some(size) = request.pointer("/params/resize") {
            let side = |name: &str| {
                size.get(name)
                    .and_then(Value::as_u64)
                    .and_then(|side| u32::try_from(side).ok())
            };
            match (side("width"), side("height")) {
                (Some(width), Some(height)) if width > 0 && height > 0 => self.resize_requested = Some((width, height)),
                _ => log::warn!("window resize needs a positive whole width and height: {size}"),
            }
        }
        if let Some(minimized) = request.pointer("/params/minimized").and_then(Value::as_bool) {
            self.minimize_requested = Some(minimized);
        }
        if let Some(fullscreen) = request.pointer("/params/fullscreen").and_then(Value::as_bool) {
            self.fullscreen_requested = Some(fullscreen);
        }
        // A turn of the wheel as the window gets one, summed with the others until the next frame: what a
        // fast mouse wheel does, which the protocol's `scroll` (one view per call) does not show.
        if let Some(wheel) = request.pointer("/params/wheel") {
            let number = |name: &str| wheel.get(name).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            self.pointer_moved(number("x"), number("y"));
            self.wheel(number("dx"), number("dy"));
        }
        // The pointer as the window gets it, a finger on a touch screen too: a move, and the main button
        // pressed or let go there when `down` changes.
        if let Some(pointer) = request.pointer("/params/pointer") {
            let number = |name: &str| pointer.get(name).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            self.pointer_moved(number("x"), number("y"));
            if let Some(down) = pointer.get("down").and_then(Value::as_bool)
                && down != (self.held == Some(PointerButton::Primary))
            {
                self.button(down, self.now_ms);
            }
        }
        if let Some(pick) = request.pointer("/params/pick").and_then(Value::as_bool) {
            self.set_picking(pick);
        }
        let frames = request.pointer("/params/frames").and_then(Value::as_bool) == Some(true);
        request.get("id").map(|id| self.window_answer(id, frames))
    }

    /// The window's counters; with `frames` also every frame shown since the last such answer.
    fn window_answer(&mut self, id: &Value, frames: bool) -> Value {
        self.publish_stats();
        let (picking, picked) = (self.picking(), self.picked().cloned());
        let harness = self.harness();
        let (width, height) = harness.window();
        let mut result = serde_json::to_value(harness.window_stats()).unwrap_or(Value::Null);
        if let Some(fields) = result.as_object_mut() {
            fields.insert("width".to_owned(), width.into());
            fields.insert("height".to_owned(), height.into());
            fields.insert("scale".to_owned(), harness.scale_factor().into());
            let scheme = serde_json::to_value(harness.runtime().system_scheme()).unwrap_or(Value::Null);
            fields.insert("system_scheme".to_owned(), scheme);
            let accent = harness.runtime().system_accent().map(|color| color.to_string());
            fields.insert("system_accent".to_owned(), accent.into());
            fields.insert("high_contrast".to_owned(), harness.runtime().high_contrast().into());
            fields.insert("reduced_motion".to_owned(), harness.runtime().reduced_motion().into());
            fields.insert("text_scale".to_owned(), harness.runtime().text_scale().get().into());
            fields.insert("direction".to_owned(), serde_json::json!(harness.runtime().direction()));
            fields.insert("zoom".to_owned(), self.zoom().into());
            let clipboard = serde_json::to_value(harness.runtime().clipboard_route()).unwrap_or(Value::Null);
            fields.insert("clipboard".to_owned(), clipboard);
            fields.insert("picking".to_owned(), picking.into());
            if let Some(picked) = picked {
                fields.insert("picked".to_owned(), picked);
            }
            if frames {
                fields.insert(
                    "frames".to_owned(),
                    serde_json::to_value(self.frames.take()).unwrap_or(Value::Null),
                );
            }
        }
        json!({"jsonrpc": "2.0", "id": id, "result": result})
    }

    /// Copies the window's counters into the harness, so `stats` reports them.
    pub(super) fn publish_stats(&mut self) {
        let mut stats = self.counters.clone();
        stats.debug_overlay = self.debug_overlay;
        stats.caret_blink = self.caret_blink();
        stats.clock_frozen = self.clock_frozen;
        stats.still = self.server.harness().runtime().is_still();
        stats.system_fonts |= self.server.harness().loaded_system_fonts();
        *self.server.harness_mut().window_stats_mut() = stats;
    }
}
