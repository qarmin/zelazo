use crate::harness::Harness;
use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, Keystroke, Render, Task, Window, div, point, prelude::*, px,
};
use gpui_component::input::{Editor, EditorState, Position, RopeExt as _};
use spike_common::data::{self, TYPING_CPS, TYPING_TEXT, scroll_fraction};
use std::time::{Duration, Instant};

const IDLE_AFTER: f64 = 3.0;

pub struct EditorView {
    h: Harness,
    state: Entity<EditorState>,
    created: Instant,
    first_frame_seen: bool,
    scroll_started: Option<f64>,
    typing: Option<Task<()>>,
    initial_len: usize,
}

pub fn build(h: &Harness, w: &mut Window, cx: &mut App) -> AnyView {
    let gen_start = Instant::now();
    let text = data::text(h.args.text_bytes);
    h.rec.borrow_mut().note("text_gen_ms", format!("{:.0}", gen_start.elapsed().as_secs_f64() * 1e3));
    let created = Instant::now();
    let initial_len = text.len();
    let state = cx.new(|cx| EditorState::new(w, cx).line_number(true).soft_wrap(false).default_value(text));
    h.rec.borrow_mut().note("state_create_ms", format!("{:.0}", created.elapsed().as_secs_f64() * 1e3));
    let h = h.clone();
    cx.new(|_| EditorView { h, state, created, first_frame_seen: false, scroll_started: None, typing: None, initial_len }).into()
}

impl EditorView {
    fn start_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state.clone();
        state.update(cx, |s, cx| {
            let mid = s.text().lines_len() / 2;
            s.set_cursor_position(Position::new(mid as u32, 0), window, cx);
            s.focus(window, cx);
        });
        self.typing = Some(cx.spawn_in(window, async move |_this, cx| {
            for ch in TYPING_TEXT.chars().cycle() {
                cx.background_executor().timer(Duration::from_secs_f64(1.0 / TYPING_CPS)).await;
                let s = ch.to_string();
                let ks = Keystroke { modifiers: Default::default(), key: s.clone(), key_char: Some(s) };
                if cx.update(|window, cx| window.dispatch_keystroke(ks, cx)).is_err() {
                    break;
                }
            }
        }));
    }
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.h.elapsed();
        let d = self.h.duration_secs();
        let phase = if !self.first_frame_seen {
            "load"
        } else if t < d * 0.4 {
            "scroll"
        } else if t < d - IDLE_AFTER {
            "typing"
        } else {
            "idle_after"
        };
        self.h.begin(phase);
        if !self.first_frame_seen {
            self.first_frame_seen = true;
            self.h.rec.borrow_mut().note("load_ms", format!("{:.0}", self.created.elapsed().as_secs_f64() * 1e3));
            self.scroll_started = Some(t);
        }
        match phase {
            "scroll" => {
                let (lines, lh) = {
                    let s = self.state.read(cx);
                    (s.text().lines_len(), s.line_height())
                };
                if let Some(lh) = lh {
                    let viewport = 900.0 - 40.0;
                    let max = (lines as f32 * f32::from(lh) - viewport).max(0.0);
                    let frac = scroll_fraction(t - self.scroll_started.unwrap_or(0.0));
                    self.state.update(cx, |s, cx| s.set_scroll_offset(point(px(0.0), px(-(frac as f32) * max)), cx));
                }
                window.request_animation_frame();
            }
            "typing" => {
                if self.typing.is_none() {
                    self.start_typing(window, cx);
                }
            }
            "idle_after" => {
                if self.typing.take().is_some() {
                    let inserted = self.state.read(cx).text().len() as i64 - self.initial_len as i64;
                    self.h.rec.borrow_mut().note("typed_bytes_inserted", inserted);
                }
            }
            _ => window.request_animation_frame(),
        }
        div()
            .size_full()
            .p_2()
            .child(Editor::new(&self.state).h(gpui::relative(1.0)).font_family("Fira Mono"))
            .children(self.h.debug_overlay(window))
            .child(self.h.end_marker())
    }
}
