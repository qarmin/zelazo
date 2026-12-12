use gpui::{AnyView, App, AppContext as _, Context, Entity, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use gpui_component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    h_flex,
    input::{Input, InputEvent, InputState},
    label::Label,
    v_flex,
};

pub struct Form {
    pub name: Entity<InputState>,
    pub subscribe: bool,
    pub status: SharedString,
    _sub: gpui::Subscription,
}

impl Form {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Your name"));
        let sub = cx.subscribe(&name, |_, _, _: &InputEvent, cx| cx.notify());
        Self { name, subscribe: false, status: "waiting".into(), _sub: sub }
    }

    pub fn view(window: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|cx| Form::new(window, cx)).into()
    }
}

impl Render for Form {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .p_4()
            .gap_3()
            .bg(gpui::white())
            .child(Label::new("Sign up"))
            .child(Input::new(&self.name))
            .child(Checkbox::new("subscribe").label("Subscribe").checked(self.subscribe).on_click(cx.listener(|this, v: &bool, _, cx| {
                this.subscribe = *v;
                cx.notify();
            })))
            .child(h_flex().gap_2().child(
                Button::new("submit").primary().label("Submit").on_click(cx.listener(|this, _, _, cx| {
                    let name = this.name.read(cx).value();
                    this.status = format!("Hello {name} (subscribe={})", this.subscribe).into();
                    cx.notify();
                })),
            ))
            .child(div().w(px(300.0)).child(Label::new(self.status.clone())))
    }
}
