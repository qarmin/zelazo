use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Role, TextAlign};
use zelazo_test::Harness;
use zelazo_widgets::{button, column};

struct Panel;

impl App for Panel {
    type Msg = u8;

    fn update(&mut self, _: u8) -> Task<u8> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<u8> {
        column(
            cx,
            "root",
            Space::Md,
            [
                button(cx, "centered", "Centered").on_press(1),
                button(cx, "entry", "Entry").align(TextAlign::Start).on_press(1),
                button(cx, "iconic", "Iconic")
                    .align(TextAlign::Start)
                    .with_icon(Element::new("iconic-icon", Role::Image).layout(zelazo_ir::LayoutStyle {
                        size: zelazo_ir::Size {
                            width: zelazo_ir::Dimension::Px(16.0),
                            height: zelazo_ir::Dimension::Px(16.0),
                        },
                        ..zelazo_ir::LayoutStyle::default()
                    }))
                    .on_press(1),
            ],
        )
    }
}

#[test]
fn a_start_aligned_button_puts_its_label_at_the_left_edge_and_an_icon_before_it() {
    let mut ui = Harness::new(Panel).size(300, 200);
    let button = ui.rect("entry").unwrap();
    let label = ui.rect("entry-label").unwrap();
    assert!(
        label.x - button.x < 20.0,
        "label at {} in a button at {}",
        label.x,
        button.x
    );
    let centered = ui.rect("centered-label").unwrap();
    assert!(centered.x > 100.0, "the default stays centered: {}", centered.x);
    let icon = ui.rect("iconic-icon").unwrap();
    let text = ui.rect("iconic-label").unwrap();
    assert!(icon.x + icon.width <= text.x, "{icon:?} {text:?}");
    ui.assert_clean();
}

struct Narrow;

impl App for Narrow {
    type Msg = u8;

    fn update(&mut self, _: u8) -> Task<u8> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<u8> {
        column(
            cx,
            "root",
            Space::Md,
            [button(cx, "long", "A label much too long for the width of this button")
                .ellipsis()
                .on_press(1)],
        )
    }
}

struct Whole;

impl App for Whole {
    type Msg = u8;

    fn update(&mut self, _: u8) -> Task<u8> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<u8> {
        column(
            cx,
            "root",
            Space::Md,
            [button(cx, "whole", "A label much too long for the width of this button").on_press(2)],
        )
    }
}

#[test]
fn an_ellipsis_button_cuts_a_label_that_does_not_fit_inside_itself() {
    let mut ui = Harness::new(Narrow).size(120, 100);
    let button = ui.rect("long").unwrap();
    let label = ui.rect("long-label").unwrap();
    assert!(
        label.x + label.width <= button.x + button.width + 0.5,
        "{label:?} in {button:?}"
    );
    assert!(label.height < 40.0, "one line, not wrapped: {label:?}");
    ui.assert_clean();
}

#[test]
fn a_button_keeps_its_whole_label_by_default_and_never_shrinks_below_it() {
    let mut ui = Harness::new(Whole).size(120, 100);
    let button = ui.rect("whole").unwrap();
    let label = ui.rect("whole-label").unwrap();
    assert!(label.width > 120.0, "the label is drawn whole: {label:?}");
    assert!(
        label.x >= button.x - 0.5,
        "it does not spill to the left: {label:?} in {button:?}"
    );
    assert!(
        label.x + label.width <= button.x + button.width + 0.5,
        "the button is as wide as its label: {label:?} in {button:?}"
    );
}
