//! A dragged value with elastic ends (`PanValue::elastic`) goes past them at half the finger's speed and springs back
//! with the critically damped spring of lists, and `PanValue::max_speed` caps how far a flick carries it.
use zelazo_app::{App, Element, Slide, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, PanAxis, PanValue, Size};
use zelazo_test::{Harness, Selector};

const ROW: f32 = 40.0;

struct Wheel {
    value: f64,
    max_speed: Option<f32>,
    slides: Vec<Slide>,
}

impl App for Wheel {
    type Msg = Slide;

    fn update(&mut self, slide: Slide) -> Task<Slide> {
        self.value = slide.value;
        self.slides.push(slide);
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Slide> {
        let turn = PanValue {
            value: self.value,
            min: 0.0,
            max: 99.0,
            axis: PanAxis::Vertical,
            unit: -ROW,
            whole: true,
            elastic: true,
            max_speed: self.max_speed,
        };
        Element::container("wheel")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(100.0),
                    height: Dimension::Px(ROW),
                },
                ..LayoutStyle::default()
            })
            .on_slide(turn, |slide| slide)
    }
}

fn harness(value: f64, max_speed: Option<f32>) -> Harness<Wheel> {
    Harness::new(Wheel {
        value,
        max_speed,
        slides: Vec::new(),
    })
    .size(200, 400)
}

fn middle(ui: &mut Harness<Wheel>) -> (f32, f32) {
    ui.rect("wheel").map_or((0.0, 0.0), |rect| {
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    })
}

#[test]
fn a_drag_past_an_end_goes_half_as_far_and_springs_back() {
    let mut ui = harness(0.0, None);
    let (x, y) = middle(&mut ui);
    ui.press_down(Selector::Point(x, y)).unwrap();
    ui.drag_to(x, y + 20.0).unwrap();
    ui.drag_to(x, y + 100.0).unwrap();
    assert_eq!(
        ui.app().value,
        -1.0,
        "80 down is two rows before the first, half of it shown"
    );
    ui.advance(500);
    ui.release(Selector::Point(x, y + 100.0)).unwrap();
    assert!(ui.gliding(), "it springs back");
    ui.advance(50);
    let halfway = ui.app().value;
    assert!(-1.0 < halfway && halfway < 0.0, "{halfway}");
    ui.advance(250);
    assert!(
        ui.gliding() && ui.app().value > -0.1,
        "a spring takes the rest slowly: {}",
        ui.app().value
    );
    ui.advance(300);
    assert!(!ui.gliding());
    assert_eq!(ui.app().value, 0.0);
    let settled: Vec<_> = ui.app().slides.iter().filter(|slide| slide.settled).collect();
    assert_eq!(settled.len(), 1);
    assert_eq!(settled[0].value, 0.0);

    let mut last = harness(99.0, None);
    let (x, y) = middle(&mut last);
    last.flick(Selector::Point(x, y), Selector::Point(x, y - 120.0), 40)
        .unwrap();
    assert!(last.app().value > 99.0, "past the last row: {}", last.app().value);
    last.advance(1000);
    assert_eq!(
        last.app().value,
        99.0,
        "a flick past the end does not glide on, it springs back"
    );
    last.assert_clean();
}

#[test]
fn a_slower_cap_carries_a_flick_less_far() {
    let reach = |max_speed| {
        let mut ui = harness(0.0, max_speed);
        let (x, y) = middle(&mut ui);
        ui.flick(Selector::Point(x, y), Selector::Point(x, y - 120.0), 32)
            .unwrap();
        ui.advance(5000);
        ui.assert_clean();
        ui.app().value
    };
    let free = reach(None);
    let capped = reach(Some(1000.0));
    assert!(free > capped, "{free} {capped}");
    assert!(
        capped <= 3.0 + 1000.0 * 1000.0 / 3000.0 / f64::from(ROW) + 1.0,
        "{capped}"
    );
}
