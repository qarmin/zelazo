use rune::tok::{motion, space};
use rune::{Cx, Drag, El, Phase, TextEdit, col, el, row, text};
use rune_kit::{Badge, Button, ButtonVariant, Checkbox, Kit, Progress, RadioGroup, RadioItem, SegmentedControl, Select, Switch, TextInput};

pub const MODES: [&str; 4] = ["Fast", "Balanced", "Slow", "Custom"];

pub struct Form {
    pub name: TextEdit,
    pub agree: bool,
    pub wifi: bool,
    pub dark: bool,
    pub clicks: u32,
    pub volume: f32,
    pub mode: Option<String>,
    pub select_open: bool,
    pub radio: usize,
    pub segment: usize,
}

impl Default for Form {
    fn default() -> Self {
        Form { name: TextEdit::new("Ada"), agree: false, wifi: true, dark: true, clicks: 0, volume: 0.4, mode: Some("Balanced".into()), select_open: false, radio: 1, segment: 0 }
    }
}

pub fn slider<S: 'static>(key: &'static str, v: f32, k: &Kit, value: fn(&mut S) -> &mut f32) -> El {
    let (w, h, knob, bar) = (220.0, 22.0, 18.0, 4.0);
    let travel = w - knob;
    let to_value = move |x: f32| ((x - knob / 2.0) / travel).clamp(0.0, 1.0);
    el().key(key)
        .role("slider")
        .label(key)
        .range_value(f64::from(v), 0.0, 1.0)
        .range_step(0.05)
        .size(w, h)
        .motion(motion::SNAPPY)
        .on_step(move |s: &mut S, steps, _| {
            let v = value(s);
            *v = (*v + steps as f32 * 0.05).clamp(0.0, 1.0);
        })
        .on_drag(move |s: &mut S, d: &mut Drag, tx| {
            if matches!(d.phase, Phase::Down | Phase::Move) {
                *value(s) = to_value(d.x);
                tx.instant();
            }
        })
        .child(el().key("track").size(w, bar).absolute(0.0, (h - bar) / 2.0).radius(bar / 2.0).fill(k.c.border_weak).a11y_hidden())
        .child(el().key("fill").size(knob / 2.0 + v * travel, bar).absolute(0.0, (h - bar) / 2.0).radius(bar / 2.0).fill(k.c.border_focus).a11y_hidden())
        .child(el().key("knob").size(knob, knob).radius(knob / 2.0).fill(rune::Color::WHITE).absolute(v * travel, (h - knob) / 2.0).a11y_hidden())
}

pub fn labeled(label: &str, k: &Kit, body: El) -> El {
    row().gap(space::S3).center_y().child(text(label).font(k.ty.text_small).color(k.c.text_muted).w(110.0)).child(body)
}

pub fn view(s: &Form, cx: &mut Cx<Form>) -> El {
    let k = &Kit::neutral(cx.system_dark());
    let mut layer = Vec::new();
    let buttons = row()
        .gap(space::S2)
        .child(Button::new("Save").variant(ButtonVariant::Contrast).on_press(|s: &mut Form| s.clicks += 1).build(k).key("save"))
        .child(Button::new("Cancel").on_press(|s: &mut Form| s.clicks = 0).build(k).key("cancel"))
        .child(Button::new("Help").build(k).key("help"))
        .child(Badge::new(format!("clicks: {}", s.clicks)).build(k).key("clicks"));
    let radios = RadioGroup::new()
        .item(RadioItem::new("Low", s.radio == 0).on_select(|s: &mut Form| s.radio = 0))
        .item(RadioItem::new("Medium", s.radio == 1).on_select(|s: &mut Form| s.radio = 1))
        .item(RadioItem::new("High", s.radio == 2).on_select(|s: &mut Form| s.radio = 2))
        .build(k);
    let select = Select::new("mode", &MODES)
        .current(s.mode.as_deref())
        .open(s.select_open)
        .on_toggle(|s: &mut Form| s.select_open = !s.select_open)
        .on_close(|s: &mut Form| s.select_open = false)
        .on_choose(|s: &mut Form, v: &str, _| s.mode = Some(v.into()))
        .build(k, &mut layer);
    let body = col()
        .gap(space::S3)
        .padding(24.0)
        .fill(k.c.bg_base)
        .child(text("Settings form").font(k.ty.body_medium).color(k.c.text_base))
        .child(labeled("Name", k, TextInput::new(&s.name).placeholder("Your name").label("Name").on_edit(|s: &mut Form| &mut s.name).width(Some(260.0)).build(k).key("name")))
        .child(labeled("Actions", k, buttons))
        .child(labeled("Agree", k, Checkbox::new(s.agree).label("I agree to the terms").on_toggle(|s: &mut Form| s.agree = !s.agree).build(k).key("agree")))
        .child(labeled("Wifi", k, Switch::new(s.wifi).label("Wifi").on_toggle(|s: &mut Form| s.wifi = !s.wifi).build(k).key("wifi")))
        .child(labeled("Dark", k, Switch::new(s.dark).label("Dark").on_toggle(|s: &mut Form| s.dark = !s.dark).build(k).key("dark")))
        .child(labeled("Volume", k, slider("volume", s.volume, k, |s: &mut Form| &mut s.volume)))
        .child(labeled("Level", k, radios))
        .child(labeled("Mode", k, select))
        .child(labeled("View", k, SegmentedControl::new(&["List", "Grid", "Tree"], Some(s.segment)).on_pick(|s: &mut Form, i, _| s.segment = i).build(k)))
        .child(labeled("Progress", k, el().w(260.0).child(Progress::new(Some(s.volume)).show_value().build(k))))
        .child(labeled("Busy", k, el().w(260.0).child(Progress::new(Some(0.7)).label("Upload").build(k))))
        .child(text(format!("volume {:.2}, mode {}", s.volume, s.mode.as_deref().unwrap_or("-"))).key("summary").color(k.c.text_muted));
    rune_kit::root(crate::debug::wrap(body), layer)
}
