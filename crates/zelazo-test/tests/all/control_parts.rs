//! The stock controls under the pointer: the parts of a control that paint it (the box of a checkbox, the track of a
//! switch, the thumb of a slider) take the hover and pressed colors of the theme with the control, and a ghost button
//! lies on the theme's veil.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_scene::{Op, Part};
use zelazo_test::Harness;
use zelazo_theme::Color;
use zelazo_widgets::{button, checkbox, column, slider, switch};

#[derive(Default)]
struct Controls {
    disabled: bool,
}

impl App for Controls {
    type Msg = bool;

    fn update(&mut self, disabled: bool) -> Task<bool> {
        self.disabled = disabled;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<bool> {
        column(
            cx,
            "root",
            Space::Md,
            [
                checkbox(cx, "check", "Check", true)
                    .disabled(self.disabled)
                    .on_toggle(|_| false),
                switch(cx, "switch", "Switch", false)
                    .disabled(self.disabled)
                    .on_toggle(|_| false),
                slider("slider", "Slider", 0.5, 0.0..=1.0)
                    .disabled(self.disabled)
                    .on_change(|_| false),
                button(cx, "ghost", "Ghost")
                    .ghost()
                    .disabled(self.disabled)
                    .on_press(false),
            ],
        )
    }
}

fn fill(h: &mut Harness<Controls>, key: &str) -> Option<Color> {
    let (list, _) = h.display_list().expect("a display list");
    list.commands.iter().find_map(|command| match command.op {
        Op::Fill { color, .. } if command.key.as_str() == key && command.part == Part::Fill => Some(color),
        _ => None,
    })
}

const PARTS: [&str; 5] = ["check-box", "switch-track", "slider-fill", "slider-thumb", "ghost"];

fn fills(h: &mut Harness<Controls>) -> [Option<Color>; 5] {
    PARTS.map(|key| fill(h, key))
}

#[test]
fn every_stock_control_looks_different_under_the_pointer_and_held_down_and_the_same_when_disabled() {
    let mut h = Harness::new(Controls::default()).size(320, 240);
    let rest = fills(&mut h);
    assert!(rest.iter().all(Option::is_some), "{rest:?}");
    for (index, control) in ["check", "switch", "slider", "slider", "ghost"].into_iter().enumerate() {
        h.hover(control).unwrap();
        let hovered = fills(&mut h);
        h.press_down(control).unwrap();
        let pressed = fills(&mut h);
        h.pointer_leave();
        assert_eq!(fills(&mut h), rest, "{control} back at rest");
        for (other, part) in PARTS.into_iter().enumerate() {
            let moved = other == index || (control == "slider" && part.starts_with("slider"));
            assert_eq!(hovered[other] != rest[other], moved, "{part} with {control} hovered");
            assert_eq!(pressed[other] != rest[other], moved, "{part} with {control} held down");
            if moved {
                assert_ne!(
                    hovered[other], pressed[other],
                    "{part}: hovered and held down look the same"
                );
            }
        }
    }
    h.assert_clean();

    h.send(true);
    let disabled = fills(&mut h);
    assert_eq!(
        disabled[4], rest[4],
        "a disabled ghost button keeps the clear veil it has at rest"
    );
    for control in ["check", "switch", "slider", "ghost"] {
        h.hover(control).unwrap();
        assert_eq!(fills(&mut h), disabled, "{control} is disabled");
    }
    h.assert_clean();
}
