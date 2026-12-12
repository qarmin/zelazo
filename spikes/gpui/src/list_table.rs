use crate::harness::Harness;
use gpui::{AnyView, App, AppContext as _, Context, Entity, IntoElement, Render, Window, div, point, prelude::*, px, relative, rgb};
use gpui_component::table::{Column, ColumnSort, DataTable, TableDelegate, TableState};
use spike_common::data::{self, scroll_fraction};

const IDLE_AFTER: f64 = 3.0;
const ROW_H: f32 = 32.0;

struct Rows {
    count: usize,
    order: Option<Vec<u32>>,
}

impl Rows {
    fn source(&self, ix: usize) -> usize {
        self.order.as_ref().map_or(ix, |o| o[ix] as usize)
    }
}

impl TableDelegate for Rows {
    fn columns_count(&self, _: &App) -> usize {
        5
    }
    fn rows_count(&self, _: &App) -> usize {
        self.count
    }
    fn column(&self, ix: usize, _: &App) -> Column {
        match ix {
            0 => Column::new("id", "#").width(px(100.0)).sortable(),
            1 => Column::new("name", "Name").width(px(260.0)).sortable(),
            2 => Column::new("value", "Value").width(px(140.0)).text_right().sortable(),
            3 => Column::new("status", "Status").width(px(120.0)),
            _ => Column::new("progress", "Progress").width(px(300.0)),
        }
    }
    fn perform_sort(&mut self, col: usize, sort: ColumnSort, _: &mut Window, _: &mut Context<TableState<Self>>) {
        if sort == ColumnSort::Default {
            self.order = None;
            return;
        }
        let keys: Vec<f64> = (0..self.count).map(|i| if col == 2 { data::row(i).value } else { i as f64 }).collect();
        let mut order: Vec<u32> = (0..self.count as u32).collect();
        order.sort_by(|a, b| keys[*a as usize].total_cmp(&keys[*b as usize]));
        if sort == ColumnSort::Descending {
            order.reverse();
        }
        self.order = Some(order);
    }
    fn render_td(&mut self, row: usize, col: usize, _: &mut Window, _: &mut Context<TableState<Self>>) -> impl IntoElement {
        let r = data::row(self.source(row));
        match col {
            0 => div().child(r.id.to_string()).into_any_element(),
            1 => div().child(r.name).into_any_element(),
            2 => div().child(format!("{:.2}", r.value)).into_any_element(),
            3 => {
                let [cr, cg, cb] = r.status.rgb();
                div().flex().child(div().px_2().rounded_md().text_color(rgb(0xffffff)).bg(rgb(u32::from_be_bytes([0, cr, cg, cb]))).child(r.status.label())).into_any_element()
            }
            _ => div().w_full().h(px(10.0)).rounded_sm().bg(rgb(0x3a3d45)).child(div().h_full().w(relative(r.progress)).rounded_sm().bg(rgb(0x3b82f6))).into_any_element(),
        }
    }
}

pub struct TableList {
    h: Harness,
    state: Entity<TableState<Rows>>,
}

pub fn build(h: &Harness, w: &mut Window, cx: &mut App) -> AnyView {
    let rows = h.args.rows;
    let state = cx.new(|cx| TableState::new(Rows { count: rows, order: None }, w, cx));
    let h = h.clone();
    cx.new(|_| TableList { h, state }).into()
}

impl Render for TableList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.h.elapsed();
        let scrolling = t < self.h.duration_secs() - IDLE_AFTER;
        self.h.begin(if scrolling { "scroll" } else { "idle_after" });
        if scrolling {
            let handle = self.state.read(cx).vertical_scroll_handle.clone();
            let base = handle.0.borrow().base_handle.clone();
            let max = (self.h.args.rows as f32 * ROW_H - f32::from(base.bounds().size.height)).max(0.0);
            base.set_offset(point(px(0.0), px(-(scroll_fraction(t) as f32) * max)));
            window.request_animation_frame();
        }
        div().size_full().child(DataTable::new(&self.state).stripe(true)).children(self.h.debug_overlay(window)).child(self.h.end_marker())
    }
}
