use crate::{Cx, Scene};
use eframe::egui::{self, Color32};
use spike_common::{UiKind, UiMode, page_at, widget_text};

/// The `ui` scenario: a page of `--count` widgets of one kind with something changing every frame, see `UiMode`.
pub struct UiScene {
    checks: Vec<bool>,
    values: Vec<f32>,
    texts: Vec<String>,
    choices: Vec<usize>,
    frame: u64,
    last_page: usize,
}

impl UiScene {
    pub fn new(count: usize) -> Self {
        Self {
            checks: (0..count).map(|index| index % 2 == 0).collect(),
            values: vec![30.0; count],
            texts: vec!["text".into(); count],
            choices: vec![0; count],
            frame: 0,
            last_page: 0,
        }
    }

    fn widget(&mut self, ui: &mut egui::Ui, kind: UiKind, index: usize, text: &str) {
        match kind {
            UiKind::Label => {
                ui.label(text);
            }
            UiKind::Button => {
                let _ = ui.button(text);
            }
            UiKind::Checkbox => {
                ui.checkbox(&mut self.checks[index], text);
            }
            UiKind::TextEdit => {
                ui.add(egui::TextEdit::singleline(&mut self.texts[index]).desired_width(120.0).hint_text(text));
            }
            UiKind::Slider => {
                ui.add(egui::Slider::new(&mut self.values[index], 0.0..=100.0).text(text));
            }
            UiKind::Progress => {
                ui.add(egui::ProgressBar::new((index % 10) as f32 / 10.0).desired_width(100.0));
            }
            UiKind::Switch => {
                ui.toggle_value(&mut self.checks[index], text);
            }
            UiKind::Card => {
                egui::Frame::group(ui.style()).fill(Color32::from_gray(36 + (index % 8) as u8 * 3)).show(ui, |ui| {
                    ui.set_width(200.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, 2.0, Color32::from_rgb((index * 37 % 255) as u8, (index * 91 % 255) as u8, 160));
                            ui.label(text);
                        });
                        ui.label("a short description of the card");
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.checks[index], "on");
                            let _ = ui.button("open");
                        });
                        ui.add(egui::ProgressBar::new((index % 10) as f32 / 10.0).desired_width(190.0));
                    });
                });
            }
            UiKind::Combo => {
                egui::ComboBox::from_id_salt(index).selected_text(text).width(100.0).show_ui(ui, |ui| {
                    for choice in 0..3 {
                        ui.selectable_value(&mut self.choices[index], choice, format!("choice {choice}"));
                    }
                });
            }
        }
    }
}

impl Scene for UiScene {
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Cx) {
        cx.done = cx.t >= cx.args.duration.as_secs_f64();
        let (mode, kind, count) = (cx.args.ui_mode, cx.args.ui_kind, cx.args.count);
        self.frame += 1;
        let page = page_at(mode, cx.t);
        cx.rec.set_phase(if mode == UiMode::Switch && page != self.last_page { "after_switch" } else { "steady" });
        self.last_page = page;
        let ctx = ui.ctx().clone();
        let mut frame_fill = ctx.global_style().visuals.panel_fill;
        if mode == UiMode::Full {
            let shade = (self.frame * 5 % 60) as u8;
            frame_fill = Color32::from_rgb(20 + shade, 24, 30);
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(frame_fill).inner_margin(8.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("frame {}", self.frame));
                let progress = if mode == UiMode::Progress { (cx.t * 0.5 % 1.0) as f32 } else { 0.4 };
                ui.add(egui::ProgressBar::new(progress).desired_width(200.0));
            });
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let kind = if mode == UiMode::Switch && page == 1 { UiKind::Label } else { kind };
                let cell_width = match kind {
                    UiKind::Card => 224.0,
                    UiKind::Slider => 190.0,
                    _ => 130.0,
                };
                let per_row = ((ui.available_width() / cell_width).floor() as usize).max(1);
                ui.spacing_mut().slider_width = 60.0;
                egui::Grid::new("ui_grid").num_columns(per_row).min_col_width(cell_width - 8.0).show(ui, |ui| {
                    for index in 0..count {
                        let text = widget_text(mode, kind, index, self.frame);
                        self.widget(ui, kind, index, &text);
                        if (index + 1) % per_row == 0 {
                            ui.end_row();
                        }
                    }
                });
            });
        });
        ctx.request_repaint();
    }
}
