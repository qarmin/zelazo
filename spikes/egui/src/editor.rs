mod custom;

use crate::{Cx, Scene};
use custom::Custom;
use eframe::egui::{self, Event, Id, RawInput, ScrollArea, TextEdit, text::{CCursor, CCursorRange}, text_edit::TextEditState};
use spike_common::Args;
use spike_common::data::{self, TYPING_CPS, TYPING_TEXT, scroll_fraction};
use std::time::{Duration, Instant};

enum Mode {
    Stock { text: String, id: Id, viewport_h: f32, content_h: f32 },
    Custom(Box<Custom>),
}

pub struct EditorScene {
    mode: Mode,
    frame_no: u32,
    script_start: Option<Instant>,
    typed: usize,
    typing_started: bool,
    initial_chars: usize,
}

fn text_len(mode: &Mode) -> usize {
    match mode {
        Mode::Stock { text, .. } => text.chars().count(),
        Mode::Custom(c) => c.len_chars(),
    }
}

impl EditorScene {
    pub fn new(args: &Args) -> Self {
        let text = data::text(args.text_bytes);
        let mode = match std::env::var("SPIKE_EGUI_EDITOR").as_deref() {
            Ok("stock") => Mode::Stock { text, id: Id::unique("stock-editor"), viewport_h: 700.0, content_h: 1.0e6 },
            _ => Mode::Custom(Box::new(Custom::new(&text))),
        };
        let initial_chars = text_len(&mode);
        Self { mode, frame_no: 0, script_start: None, typed: 0, typing_started: false, initial_chars }
    }

    fn phase(&self, dur: f64) -> (&'static str, f64) {
        let Some(start) = self.script_start else { return ("load", 0.0) };
        let t = start.elapsed().as_secs_f64();
        let scroll_end = dur * 0.4;
        let typing_end = scroll_end + TYPING_TEXT.chars().count() as f64 / TYPING_CPS + 0.2;
        let name = if t < scroll_end { "scroll" } else if t < typing_end { "typing" } else { "idle_after" };
        (name, t)
    }
}

impl Scene for EditorScene {
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Cx) {
        self.frame_no += 1;
        let dur = cx.args.duration.as_secs_f64();
        if self.frame_no == 1 {
            cx.rec.set_phase("load");
            cx.rec.note("first_frame_begin_ms", format!("{:.0}", cx.rec.elapsed_secs() * 1e3));
            ui.ctx().request_repaint();
        } else if self.script_start.is_none() {
            cx.rec.note("load_ms", format!("{:.0}", cx.rec.elapsed_secs() * 1e3));
            self.script_start = Some(Instant::now());
        }
        let (phase, t) = self.phase(dur);
        if self.script_start.is_some() {
            cx.rec.set_phase(phase);
        }
        cx.done = t >= dur;
        if cx.done {
            cx.rec.note("chars_added_by_typing", text_len(&self.mode) as isize - self.initial_chars as isize);
        }
        let scroll_f = (phase == "scroll").then(|| scroll_fraction(t) as f32);
        let want_typing = phase == "typing";
        let focus_now = want_typing && !self.typing_started;
        if focus_now {
            self.typing_started = true;
            match &mut self.mode {
                Mode::Stock { text, id, .. } => {
                    let mid = text.chars().count() / 2;
                    let mut st = TextEditState::load(ui.ctx(), *id).unwrap_or_default();
                    st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(mid))));
                    st.store(ui.ctx(), *id);
                    ui.memory_mut(|m| m.request_focus(*id));
                }
                Mode::Custom(c) => c.place_cursor_middle(),
            }
        }
        egui::CentralPanel::default().show(ui, |ui| match &mut self.mode {
            Mode::Stock { text, id, viewport_h, content_h } => {
                let mut area = ScrollArea::both().auto_shrink(false);
                if let Some(f) = scroll_f {
                    area = area.vertical_scroll_offset(f * (*content_h - *viewport_h).max(0.0));
                }
                let out = area.show(ui, |ui| {
                    ui.add(TextEdit::multiline(text).id(*id).code_editor().desired_width(f32::INFINITY).lock_focus(true).desired_rows(10));
                });
                *viewport_h = out.inner_rect.height();
                *content_h = out.content_size.y;
            }
            Mode::Custom(c) => c.show(ui, scroll_f, focus_now),
        });
        if phase == "scroll" || phase == "typing" || self.frame_no < 3 {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
    }

    fn inject(&mut self, raw: &mut RawInput, cx_args: &Args) {
        let (phase, t) = self.phase(cx_args.duration.as_secs_f64());
        if phase != "typing" || !self.typing_started {
            return;
        }
        let typing_t = t - cx_args.duration.as_secs_f64() * 0.4;
        let due = ((typing_t * TYPING_CPS) as usize + 1).min(TYPING_TEXT.chars().count());
        for ch in TYPING_TEXT.chars().skip(self.typed).take(due.saturating_sub(self.typed)) {
            raw.events.push(Event::Text(ch.to_string()));
            self.typed += 1;
        }
    }
}
