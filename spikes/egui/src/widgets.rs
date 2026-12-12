use crate::{Cx, Scene};
use eframe::egui::{self, Color32, CollapsingHeader, ComboBox, Id, Key, Modal, Popup, RichText, ScrollArea, Sense, Vec2, pos2, vec2};
use egui_extras::{Column, DatePickerButton, TableBuilder};

const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><circle cx="32" cy="32" r="28" fill="#2a6" stroke="#063" stroke-width="4"/><path d="M16 34l10 10 22-24" fill="none" stroke="#fff" stroke-width="6"/></svg>"##;

pub struct Widgets {
    check: bool,
    radio: u8,
    slider: f32,
    low: f32,
    high: f32,
    drag: f64,
    text: String,
    password: String,
    area: String,
    combo: usize,
    tab: usize,
    date: jiff::civil::Date,
    color: Color32,
    modal: bool,
    split: f32,
    list_sel: usize,
    dnd: Vec<String>,
    kb_text: String,
    scene_rect: egui::Rect,
    texture: Option<egui::TextureHandle>,
    #[cfg(feature = "extra")]
    extra: crate::widgets_extra::Extra,
}

impl Default for Widgets {
    fn default() -> Self {
        Self {
            check: true,
            radio: 0,
            slider: 40.0,
            low: 20.0,
            high: 70.0,
            drag: 1.5,
            text: "text".into(),
            password: "secret".into(),
            area: "multi\nline".into(),
            combo: 1,
            tab: 0,
            date: jiff::civil::date(2026, 11, 11),
            color: Color32::from_rgb(200, 100, 50),
            modal: false,
            split: 200.0,
            list_sel: 0,
            dnd: ["alpha", "beta", "gamma"].map(String::from).to_vec(),
            kb_text: String::new(),
            scene_rect: egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 150.0)),
            texture: None,
            #[cfg(feature = "extra")]
            extra: Default::default(),
        }
    }
}

fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.separator();
    ui.label(RichText::new(title).strong());
    add(ui);
}

impl Scene for Widgets {
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Cx) {
        cx.done = cx.t >= cx.args.duration.as_secs_f64();
        let ctx = ui.ctx().clone();
        egui_extras::install_image_loaders(&ctx);
        let texture = self.texture.get_or_insert_with(|| {
            let img = egui::ColorImage::from_rgba_unmultiplied([2, 2], &[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255]);
            ctx.load_texture("img", img, egui::TextureOptions::NEAREST)
        });
        let tex_id = texture.id();
        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    let _ = ui.button("Open");
                    ui.menu_button("Recent", |ui| {
                        let _ = ui.button("a.txt");
                    });
                    if ui.button("Quit").clicked() {
                        ui.close();
                    }
                });
                ui.menu_button("Edit", |ui| {
                    let _ = ui.button("Copy");
                });
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let mut area = ScrollArea::vertical().auto_shrink(false);
            if std::env::var_os("SPIKE_EGUI_WIDGETS_BOTTOM").is_some() {
                area = area.vertical_scroll_offset(1100.0);
            }
            area.show(ui, |ui| {
                section(ui, "Button / toggle / checkbox / radio", |ui| {
                    ui.horizontal(|ui| {
                        let _ = ui.button("Button");
                        let _ = ui.add(egui::Button::new("Small").small());
                        ui.toggle_value(&mut self.check, "toggle");
                        ui.checkbox(&mut self.check, "checkbox");
                        for (i, n) in ["a", "b", "c"].into_iter().enumerate() {
                            ui.radio_value(&mut self.radio, i as u8, n);
                        }
                    });
                });
                section(ui, "Slider / range slider / drag value", |ui| {
                    ui.add(egui::Slider::new(&mut self.slider, 0.0..=100.0));
                    ui.add(egui::RangeSlider::new(&mut self.low, &mut self.high, 0.0..=100.0));
                    ui.add(egui::DragValue::new(&mut self.drag).speed(0.1).prefix("n = "));
                });
                section(ui, "Text input / password / text area", |ui| {
                    ui.text_edit_singleline(&mut self.text);
                    ui.add(egui::TextEdit::singleline(&mut self.password).password(true));
                    ui.add(egui::TextEdit::multiline(&mut self.area).desired_rows(3));
                });
                section(ui, "Combo / tabs", |ui| {
                    ComboBox::from_id_salt("combo").selected_text(format!("item {}", self.combo)).show_ui(ui, |ui| {
                        for i in 0..5 {
                            ui.selectable_value(&mut self.combo, i, format!("item {i}"));
                        }
                    });
                    ui.horizontal(|ui| {
                        for (i, n) in ["Tab A", "Tab B", "Tab C"].into_iter().enumerate() {
                            ui.selectable_value(&mut self.tab, i, n);
                        }
                    });
                });
                section(ui, "Context menu / tooltip / popup", |ui| {
                    let r = ui.button("right-click me, hover me").on_hover_text("a tooltip");
                    r.context_menu(|ui| {
                        let _ = ui.button("Ctx 1");
                        let _ = ui.button("Ctx 2");
                    });
                    let b = ui.button("open popup");
                    Popup::menu(&b).show(|ui| {
                        ui.label("popup content");
                    });
                });
                section(ui, "Tree (CollapsingHeader) / list", |ui| {
                    CollapsingHeader::new("root").default_open(true).show(ui, |ui| {
                        CollapsingHeader::new("child 1").show(ui, |ui| {
                            ui.label("leaf");
                        });
                        ui.label("child 2");
                    });
                    ScrollArea::vertical().max_height(80.0).id_salt("list").show_rows(ui, 18.0, 1000, |ui, range| {
                        for i in range {
                            if ui.selectable_label(self.list_sel == i, format!("row {i}")).clicked() {
                                self.list_sel = i;
                            }
                        }
                    });
                });
                section(ui, "Table (resizable columns)", |ui| {
                    TableBuilder::new(ui).resizable(true).id_salt("t").column(Column::auto().resizable(true)).column(Column::remainder()).max_scroll_height(90.0).header(18.0, |mut h| {
                        h.col(|ui| {
                            ui.strong("a");
                        });
                        h.col(|ui| {
                            ui.strong("b");
                        });
                    }).body(|body| {
                        body.rows(18.0, 100, |mut r| {
                            let i = r.index();
                            r.col(|ui| {
                                ui.label(i.to_string());
                            });
                            r.col(|ui| {
                                ui.label("cell");
                            });
                        });
                    });
                });
                section(ui, "Split pane / scene (pan+zoom)", |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::hover());
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    egui::Panel::left("split").resizable(true).default_size(self.split).show(&mut child, |ui| {
                        ui.label("left pane (drag the edge)");
                    });
                    egui::CentralPanel::default().show(&mut child, |ui| {
                        ui.label("right pane");
                    });
                    egui::Scene::new().max_inner_size([350.0, 1000.0]).show(ui, &mut self.scene_rect, |ui| {
                        ui.label("scene content");
                        let _ = ui.button("in scene");
                    });
                });
                section(ui, "Dialog / date / color", |ui| {
                    if ui.button("open modal").clicked() {
                        self.modal = true;
                    }
                    ui.add(DatePickerButton::new(&mut self.date));
                    ui.color_edit_button_srgba(&mut self.color);
                });
                section(ui, "Progress / spinner / image / svg", |ui| {
                    ui.add(egui::ProgressBar::new(0.6).show_percentage());
                    ui.add(egui::Image::new((tex_id, Vec2::splat(32.0))));
                    ui.add(egui::Image::from_bytes("bytes://icon.svg", SVG).fit_to_exact_size(Vec2::splat(48.0)));
                    ui.label("spinner omitted from the idle path because it forces repaints: ");
                    if cx.args.debug_overlay {
                        ui.add(egui::Spinner::new());
                    }
                });
                section(ui, "Painter canvas / drag and drop", |ui| {
                    let (resp, painter) = ui.allocate_painter(vec2(200.0, 60.0), Sense::hover());
                    painter.rect_filled(resp.rect, 4.0, Color32::DARK_BLUE);
                    painter.line_segment([resp.rect.left_top(), resp.rect.right_bottom()], egui::Stroke::new(2.0, Color32::YELLOW));
                    painter.circle_filled(resp.rect.center(), 12.0, Color32::LIGHT_RED);
                    let mut from_to = None;
                    ui.horizontal(|ui| {
                        for (i, s) in self.dnd.clone().iter().enumerate() {
                            let src = ui.dnd_drag_source(Id::unique(("dnd", i)), i, |ui| {
                                ui.label(s);
                            });
                            if src.response.hovered()
                                && ui.input(|i| i.pointer.any_released())
                                && let Some(p) = egui::DragAndDrop::take_payload::<usize>(ui.ctx())
                            {
                                from_to = Some((*p, i));
                            }
                        }
                    });
                    if let Some((a, b)) = from_to {
                        self.dnd.swap(a, b);
                    }
                });
                section(ui, "Rich text / selectable label / hyperlink", |ui| {
                    ui.label(RichText::new("bold").strong());
                    ui.label(RichText::new("italic colored").italics().color(Color32::LIGHT_BLUE));
                    ui.add(egui::Label::new("select and copy this text with the mouse").selectable(true));
                    ui.hyperlink_to("link", "https://egui.rs");
                });
                section(ui, "Virtual keyboard (hand written)", |ui| {
                    ui.text_edit_singleline(&mut self.kb_text);
                    ui.horizontal(|ui| {
                        for k in "qwertyuiop".chars() {
                            if ui.button(k.to_string()).clicked() {
                                self.kb_text.push(k);
                            }
                        }
                    });
                });
                #[cfg(feature = "extra")]
                {
                    ui.separator();
                    self.extra.show(ui);
                }
                let _ = Key::A;
            });
        });
        if self.modal {
            let m = Modal::new(Id::unique("modal")).show(&ctx, |ui| {
                ui.heading("Modal");
                if ui.button("Close").clicked() {
                    ui.close();
                }
            });
            if m.should_close() {
                self.modal = false;
            }
        }
    }
}
