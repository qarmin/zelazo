use crate::{Cx, Scene};
use eframe::egui::{self, Align, Color32, Layout, ProgressBar, Sense, Vec2};
use egui_extras::{Column, TableBuilder};
use spike_common::data::{self, Row, scroll_fraction};
use spike_common::Args;
use std::time::{Duration, Instant};

const ROW_H: f32 = 22.0;
const IDLE_AFTER: f64 = 3.0;
const TITLES: [&str; 5] = ["#", "name", "value", "status", "progress"];

pub struct List {
    rows: usize,
    view: Option<Vec<u32>>,
    filter: String,
    applied_filter: String,
    sort: Option<(usize, bool)>,
    selected: Option<usize>,
    viewport_h: f32,
    content_h: f32,
    phase_idle: bool,
}

impl List {
    pub fn new(args: &Args) -> Self {
        let mut s = Self {
            rows: args.rows,
            view: None,
            filter: std::env::var("SPIKE_EGUI_LIST_FILTER").unwrap_or_default(),
            applied_filter: String::new(),
            sort: None,
            selected: None,
            viewport_h: 700.0,
            content_h: args.rows as f32 * ROW_H,
            phase_idle: false,
        };
        if let Ok(col) = std::env::var("SPIKE_EGUI_LIST_SORT") {
            s.sort = Some((col.parse().unwrap_or(2), true));
        }
        s
    }

    fn rebuild(&mut self) -> Duration {
        let t = Instant::now();
        let mut idx: Vec<u32> = if self.filter.is_empty() {
            (0..self.rows as u32).collect()
        } else {
            (0..self.rows as u32).filter(|&i| data::row(i as usize).name.contains(&self.filter)).collect()
        };
        if let Some((col, asc)) = self.sort {
            let key = |i: u32| sort_key(&data::row(i as usize), col);
            let mut keyed: Vec<(f64, u32)> = idx.iter().map(|&i| (key(i), i)).collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            if !asc {
                keyed.reverse();
            }
            idx = keyed.into_iter().map(|(_, i)| i).collect();
        }
        self.view = (!self.filter.is_empty() || self.sort.is_some()).then_some(idx);
        self.applied_filter = self.filter.clone();
        t.elapsed()
    }
}

fn sort_key(r: &Row, col: usize) -> f64 {
    match col {
        2 => r.value,
        3 => r.status as u8 as f64,
        4 => r.progress as f64,
        _ => r.id as f64,
    }
}

impl Scene for List {
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Cx) {
        let dur = cx.args.duration.as_secs_f64();
        let scroll_end = (dur - IDLE_AFTER).max(0.0);
        let scrolling = cx.t < scroll_end;
        cx.rec.set_phase(if scrolling { "scroll" } else { "idle_after" });
        self.phase_idle = !scrolling;
        cx.done = cx.t >= dur;

        let mut resort = self.view.is_none() && (self.sort.is_some() || !self.filter.is_empty());
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("filter:");
                let r = ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("name contains"));
                if r.changed() && self.filter != self.applied_filter {
                    resort = true;
                }
                let len = self.view.as_ref().map_or(self.rows, Vec::len);
                ui.label(format!("{len} rows, selected {:?}", self.selected));
            });
            if resort {
                let took = self.rebuild();
                cx.rec.note("last_rebuild_ms", format!("{:.1}", took.as_secs_f64() * 1e3));
            }
            let len = self.view.as_ref().map_or(self.rows, Vec::len);
            let mut table = TableBuilder::new(ui)
                .striped(true)
                .sense(Sense::click())
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(90.0))
                .column(Column::exact(220.0))
                .column(Column::exact(120.0))
                .column(Column::exact(100.0))
                .column(Column::remainder().at_least(100.0))
                .animate_scrolling(false);
            if scrolling {
                let max = (self.content_h - self.viewport_h).max(0.0);
                table = table.vertical_scroll_offset(scroll_fraction(cx.t) as f32 * max);
            }
            let mut sort_click = None;
            let out = table
                .header(24.0, |mut h| {
                    for (c, title) in TITLES.iter().enumerate() {
                        h.col(|ui| {
                            let arrow = match self.sort {
                                Some((sc, asc)) if sc == c => if asc { " ^" } else { " v" },
                                _ => "",
                            };
                            if ui.add(egui::Label::new(egui::RichText::new(format!("{title}{arrow}")).strong()).sense(Sense::click())).clicked() {
                                sort_click = Some(c);
                            }
                        });
                    }
                })
                .body(|body| {
                    body.rows(ROW_H, len, |mut row| {
                        let pos = row.index();
                        let i = self.view.as_ref().map_or(pos, |v| v[pos] as usize);
                        let r = data::row(i);
                        row.set_selected(self.selected == Some(i));
                        row.col(|ui| {
                            ui.monospace(r.id.to_string());
                        });
                        row.col(|ui| {
                            ui.label(&r.name);
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.monospace(format!("{:.2}", r.value)));
                        });
                        row.col(|ui| chip(ui, &r));
                        row.col(|ui| {
                            ui.add(ProgressBar::new(r.progress).desired_height(12.0));
                        });
                        if row.response().clicked() {
                            self.selected = Some(i);
                        }
                    });
                });
            self.viewport_h = out.inner_rect.height();
            self.content_h = out.content_size.y;
            if let Some(c) = sort_click {
                self.sort = match self.sort {
                    Some((sc, true)) if sc == c => Some((c, false)),
                    _ => Some((c, true)),
                };
                self.view = None;
                let took = self.rebuild();
                cx.rec.note("last_rebuild_ms", format!("{:.1}", took.as_secs_f64() * 1e3));
            }
            cx.rec.note("scroll_offset_px_end", format!("{:.0}", out.state.clamped_offset().y));
        });
        if scrolling {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
    }
}

fn chip(ui: &mut egui::Ui, r: &Row) {
    let [cr, cg, cb] = r.status.rgb();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 16.0), Sense::hover());
    ui.painter().rect_filled(rect, 8.0, Color32::from_rgb(cr, cg, cb));
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, r.status.label(), egui::FontId::proportional(11.0), Color32::WHITE);
}
