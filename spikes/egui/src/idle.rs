use crate::{Cx, Scene};
use eframe::egui;

pub struct Idle {
    check: bool,
    radio: u8,
    slider: f32,
    text: String,
    combo: usize,
}

impl Default for Idle {
    fn default() -> Self {
        Self { check: true, radio: 0, slider: 30.0, text: "hello".into(), combo: 0 }
    }
}

impl Scene for Idle {
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Cx) {
        #[cfg(feature = "hot")]
        subsecond::call(|| self.draw(ui, cx));
        #[cfg(not(feature = "hot"))]
        self.draw(ui, cx);
    }
}

impl Idle {
    fn draw(&mut self, ui: &mut egui::Ui, cx: &mut Cx) {
        cx.done = cx.t >= cx.args.duration.as_secs_f64();
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Idle screen");
            for row in 0..2 {
                ui.horizontal(|ui| {
                    for i in 0..3 {
                        let _ = ui.button(format!("Button {row}-{i}"));
                    }
                });
            }
            ui.checkbox(&mut self.check, "A checkbox");
            ui.checkbox(&mut self.check, "Another checkbox");
            ui.horizontal(|ui| {
                for (i, name) in ["One", "Two", "Three"].into_iter().enumerate() {
                    ui.radio_value(&mut self.radio, i as u8, name);
                }
            });
            ui.add(egui::Slider::new(&mut self.slider, 0.0..=100.0).text("slider"));
            ui.add(egui::Slider::new(&mut self.slider, 0.0..=100.0).text("slider 2"));
            ui.add(egui::TextEdit::singleline(&mut self.text).hint_text("text input"));
            ui.add(egui::TextEdit::singleline(&mut self.text).hint_text("text input 2"));
            ui.add(egui::ProgressBar::new(0.4).text("40%"));
            egui::ComboBox::from_label("combo").selected_text(format!("Choice {}", self.combo)).show_ui(ui, |ui| {
                for i in 0..4 {
                    ui.selectable_value(&mut self.combo, i, format!("Choice {i}"));
                }
            });
            for i in 0..6 {
                ui.label(format!("Static label number {i}"));
            }
        });
    }
}
