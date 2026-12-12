use crate::harness::Harness;
use gpui::{AnyView, App, Context, Entity, IntoElement, Render, Window, div, prelude::*, px};
use gpui_component::{
    h_flex,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{Input, InputState},
    label::Label,
    progress::Progress,
    radio::Radio,
    select::{Select, SelectState, SearchableVec},
    slider::{Slider, SliderState},
    switch::Switch,
    v_flex,
};

pub struct Idle {
    h: Harness,
    input: Entity<InputState>,
    slider: Entity<SliderState>,
    select: Entity<SelectState<SearchableVec<&'static str>>>,
    checks: [bool; 4],
}

pub fn build(h: &Harness, w: &mut Window, cx: &mut App) -> AnyView {
    let h = h.clone();
    cx.new(|cx| Idle {
        h,
        input: cx.new(|cx| InputState::new(w, cx).placeholder("type here")),
        slider: cx.new(|_| SliderState::new().min(0.0).max(100.0).default_value(40.0)),
        select: cx.new(|cx| SelectState::new(SearchableVec::new(vec!["Rust", "Go", "C++", "Zig"]), None, w, cx)),
        checks: [true, false, true, false],
    })
    .into()
}

impl Render for Idle {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.h.begin("idle");
        let mut checks = v_flex().gap_2();
        for (i, on) in self.checks.into_iter().enumerate() {
            checks = checks.child(Checkbox::new(("chk", i)).label(format!("Option {i}")).checked(on).on_click(
                cx.listener(move |this, v: &bool, _, cx| {
                    this.checks[i] = *v;
                    cx.notify();
                }),
            ));
        }
        let mut buttons = h_flex().gap_2();
        for i in 0..4usize {
            buttons = buttons.child(Button::new(("btn", i)).label(format!("Button {i}")));
        }
        v_flex()
            .size_full()
            .p_4()
            .gap_4()
            .child(Label::new("Idle scenario: ~20 static widgets"))
            .child(buttons.child(Button::new("primary").primary().label("Primary")))
            .child(checks)
            .child(h_flex().gap_4().child(Radio::new("r1").label("Radio A").checked(true)).child(Radio::new("r2").label("Radio B")))
            .child(Switch::new("sw").label("Switch").checked(true))
            .child(div().w(px(400.0)).child(Slider::new(&self.slider)))
            .child(div().w(px(400.0)).child(Input::new(&self.input)))
            .child(div().w(px(300.0)).child(Select::new(&self.select).placeholder("Choose language")))
            .child(div().w(px(400.0)).child(Progress::new("p").value(60.0)))
            .child(div().w(px(100.0)).h(px(20.0)).child(Label::new("end")))
            .children(self.h.debug_overlay(window))
            .child(self.h.end_marker())
    }
}
