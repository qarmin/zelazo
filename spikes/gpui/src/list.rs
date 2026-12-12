use crate::harness::Harness;
use gpui::{
    AnyView, App, Context, IntoElement, Render, UniformListScrollHandle, Window, div, point, prelude::*, px, rgb, uniform_list,
};
use spike_common::data::{self, scroll_fraction};

const ROW_H: f32 = 28.0;
const IDLE_AFTER: f64 = 3.0;

pub struct List {
    h: Harness,
    scroll: UniformListScrollHandle,
}

pub fn build(h: &Harness, _w: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| List { h: h.clone(), scroll: UniformListScrollHandle::new() }).into()
}

fn cell(w: f32) -> gpui::Div {
    div().w(px(w)).flex_none().px_2()
}

fn row_element(i: usize) -> impl IntoElement {
    let r = data::row(i);
    let [cr, cg, cb] = r.status.rgb();
    div()
        .id(i)
        .h(px(ROW_H))
        .flex()
        .flex_row()
        .items_center()
        .border_b_1()
        .border_color(rgb(0x2c2f36))
        .child(cell(100.0).child(r.id.to_string()))
        .child(cell(260.0).child(r.name))
        .child(cell(140.0).text_right().child(format!("{:.2}", r.value)))
        .child(
            cell(120.0).flex().child(
                div()
                    .flex_none()
                    .px_2()
                    .rounded_md()
                    .bg(rgb(u32::from_be_bytes([0, cr, cg, cb])))
                    .text_color(rgb(0xffffff))
                    .text_sm()
                    .child(r.status.label()),
            ),
        )
        .child(
            cell(300.0).child(
                div()
                    .w_full()
                    .h(px(10.0))
                    .rounded_sm()
                    .bg(rgb(0x3a3d45))
                    .child(div().h_full().w(gpui::relative(r.progress)).rounded_sm().bg(rgb(0x3b82f6))),
            ),
        )
}

impl Render for List {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.h.elapsed();
        let scrolling = t < self.h.duration_secs() - IDLE_AFTER;
        self.h.begin(if scrolling { "scroll" } else { "idle_after" });
        let rows = self.h.args.rows;
        if scrolling {
            let state = self.scroll.0.borrow();
            let viewport = state.base_handle.bounds().size.height;
            let max = (rows as f32 * ROW_H - f32::from(viewport)).max(0.0);
            let y = scroll_fraction(t) as f32 * max;
            state.base_handle.set_offset(point(px(0.0), px(-y)));
            drop(state);
            window.request_animation_frame();
        }
        let header = div()
            .h(px(ROW_H))
            .flex()
            .flex_row()
            .items_center()
            .bg(rgb(0x26282e))
            .font_weight(gpui::FontWeight::BOLD)
            .border_b_1()
            .border_color(rgb(0x4a4d55))
            .child(cell(100.0).child("#"))
            .child(cell(260.0).child("Name"))
            .child(cell(140.0).text_right().child("Value"))
            .child(cell(120.0).child("Status"))
            .child(cell(300.0).child("Progress"));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x1a1c22))
            .text_color(rgb(0xe6e6e6))
            .child(header)
            .child(
                uniform_list("rows", rows, cx.processor(|_this, range: std::ops::Range<usize>, _w, _cx| {
                    range.map(row_element).collect::<Vec<_>>()
                }))
                .track_scroll(&self.scroll)
                .flex_1(),
            )
            .children(self.h.debug_overlay(window))
            .child(self.h.end_marker())
    }
}
