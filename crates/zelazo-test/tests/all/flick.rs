//! Kinetic scrolling: a box that asks for it (`Element::drag_scrolls`) follows a dragging mouse, a release at speed
//! glides on with deceleration on the application's clock, and a value (`Element::on_slide`) does the same.
use zelazo_app::{App, Element, Slide, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, PanAxis, PanValue, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::button;

const ROW: f32 = 40.0;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Row(usize),
    Wheel(Slide),
    WheelTapped,
}

struct Lists {
    rows: Option<Option<f32>>,
    pressed: Vec<usize>,
    wheel: f64,
    slides: Vec<Slide>,
    taps: usize,
}

impl Lists {
    fn new(rows: Option<Option<f32>>) -> Self {
        Self {
            rows,
            pressed: Vec::new(),
            wheel: 3.0,
            slides: Vec::new(),
            taps: 0,
        }
    }
}

fn px(width: f32, height: f32) -> Size<Dimension> {
    Size {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
    }
}

impl App for Lists {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Row(row) => self.pressed.push(row),
            Msg::Wheel(slide) => {
                self.wheel = slide.value;
                self.slides.push(slide);
            }
            Msg::WheelTapped => self.taps += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let row = |index: usize| {
            button(cx, format!("row_{index}"), format!("Row {index}"))
                .on_press(Msg::Row(index))
                .layout(LayoutStyle {
                    size: px(200.0, ROW),
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
        };
        let list = Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: px(200.0, 120.0),
                overflow_y: Overflow::ScrollHidden,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children((0..100).map(row));
        let list = match self.rows {
            Some(rows) => list.drag_scrolls(rows),
            None => list,
        };
        let wheel = button(cx, "wheel", format!("{:.0}", self.wheel))
            .on_press(Msg::WheelTapped)
            .layout(LayoutStyle {
                size: px(80.0, ROW),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .on_slide(
                PanValue {
                    value: self.wheel,
                    min: 0.0,
                    max: 59.0,
                    axis: PanAxis::Vertical,
                    unit: -ROW,
                    whole: true,
                    elastic: false,
                    max_speed: None,
                },
                Msg::Wheel,
            );
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                ..LayoutStyle::default()
            })
            .with_children([list, wheel])
    }
}

fn offset(ui: &Harness<Lists>) -> f64 {
    ui.runtime()
        .ui()
        .scroll
        .get(&"list".into())
        .map_or(0.0, |offset| offset.y)
}

fn harness(rows: Option<Option<f32>>) -> Harness<Lists> {
    Harness::new(Lists::new(rows)).size(320, 160)
}

#[test]
fn a_mouse_drags_only_a_box_that_asks_for_it_and_clicks_nothing_under_it() {
    let mut desktop = harness(None);
    desktop
        .drag(Selector::Point(100.0, 100.0), Selector::Point(100.0, 40.0))
        .unwrap();
    assert_eq!(offset(&desktop), 0.0, "a desktop list scrolls by the wheel");

    let mut touch = harness(Some(None));
    touch
        .drag(Selector::Point(100.0, 100.0), Selector::Point(100.0, 40.0))
        .unwrap();
    assert_eq!(offset(&touch), 60.0);
    assert_eq!(
        touch.app().pressed,
        Vec::<usize>::new(),
        "the drag was not a click on row 2"
    );
    assert!(!touch.gliding(), "a drag without time has no speed");
    touch.advance(100);
    touch.click(Selector::Point(100.0, 20.0)).unwrap();
    assert_eq!(touch.app().pressed, [2], "a tap still clicks: (20 + 60) / 40");
    touch.assert_clean();
}

#[test]
fn a_tap_just_after_the_list_stopped_only_lands_on_it() {
    let mut ui = harness(Some(None));
    ui.drag(Selector::Point(100.0, 100.0), Selector::Point(100.0, 40.0))
        .unwrap();
    ui.advance(99);
    ui.click(Selector::Point(100.0, 20.0)).unwrap();
    assert_eq!(ui.app().pressed, Vec::<usize>::new(), "within 100 ms of letting go");

    let mut ui = harness(Some(None));
    ui.flick(Selector::Point(100.0, 110.0), Selector::Point(100.0, 30.0), 80)
        .unwrap();
    let mut glided = 0;
    while ui.gliding() {
        ui.advance(1);
        glided += 1;
    }
    ui.advance(50);
    ui.click(Selector::Point(100.0, 20.0)).unwrap();
    assert_eq!(ui.app().pressed, Vec::<usize>::new(), "50 ms after the glide ended");
    assert!(!ui.gliding(), "and the tap moved nothing");
    ui.advance(100);
    ui.click(Selector::Point(100.0, 20.0)).unwrap();
    assert_eq!(
        ui.app().pressed.len(),
        1,
        "a tap later clicks, after {glided} ms of glide"
    );
}

#[test]
fn a_flick_glides_on_slowing_down_and_wakes_the_window_only_while_it_moves() {
    let mut ui = harness(Some(None));
    ui.flick(Selector::Point(100.0, 110.0), Selector::Point(100.0, 30.0), 80)
        .unwrap();
    let released = offset(&ui);
    assert_eq!(released, 80.0, "the content followed the finger");
    assert!(ui.gliding());
    assert!(ui.next_animation_ms().is_some(), "a window is woken for the next step");
    let mut seen = vec![released];
    let mut steps = Vec::new();
    while ui.gliding() {
        ui.advance(16);
        ui.frame().unwrap();
        let now = offset(&ui);
        steps.push(now - seen.last().copied().unwrap_or_default());
        seen.push(now);
        assert!(seen.len() < 500, "the glide ends");
    }
    assert!(steps.iter().all(|step| *step >= 0.0), "it never turns back: {steps:?}");
    assert!(steps.first() > steps.get(steps.len() / 2), "it slows down: {steps:?}");
    // 1000 units a second, at 1500 a second squared: two thirds of a second and 333 units further.
    let end = offset(&ui);
    assert!(
        (end - released - 1000.0 * 1000.0 / 3000.0).abs() < 1.0,
        "ended at {end}"
    );
    assert_eq!(ui.next_animation_ms(), None, "at rest nothing wakes the window");
    assert_eq!(ui.app().pressed, Vec::<usize>::new());

    let mut again = harness(Some(None));
    again
        .flick(Selector::Point(100.0, 110.0), Selector::Point(100.0, 30.0), 80)
        .unwrap();
    again.advance(1000);
    assert_eq!(
        offset(&again),
        end,
        "the same flick ends at the same place, whatever the frames"
    );
    ui.assert_clean();
}

#[test]
fn a_finger_that_rests_before_lifting_does_not_glide() {
    let mut ui = harness(Some(None));
    ui.press_down(Selector::Point(100.0, 110.0)).unwrap();
    ui.advance(16);
    ui.drag_to(100.0, 50.0).unwrap();
    ui.advance(200);
    ui.release(Selector::Point(100.0, 50.0)).unwrap();
    assert!(!ui.gliding());
    assert_eq!(offset(&ui), 60.0);
}

#[test]
fn a_press_on_a_gliding_list_stops_it_and_clicks_nothing() {
    let mut ui = harness(Some(None));
    ui.flick(Selector::Point(100.0, 110.0), Selector::Point(100.0, 10.0), 50)
        .unwrap();
    ui.advance(100);
    let caught = offset(&ui);
    ui.click(Selector::Point(100.0, 60.0)).unwrap();
    assert!(!ui.gliding());
    ui.advance(1000);
    assert_eq!(offset(&ui), caught, "it stays where the finger caught it");
    assert_eq!(ui.app().pressed, Vec::<usize>::new(), "catching a list is not a click");
    ui.click(Selector::Point(100.0, 60.0)).unwrap();
    assert_eq!(ui.app().pressed.len(), 1, "the next tap clicks");
}

#[test]
fn a_drag_that_catches_a_glide_moves_the_list_by_the_travel_of_the_finger_only() {
    let mut ui = harness(Some(None));
    ui.flick(Selector::Point(100.0, 110.0), Selector::Point(100.0, 10.0), 50)
        .unwrap();
    ui.advance(100);
    ui.press_down(Selector::Point(100.0, 120.0)).unwrap();
    let caught = offset(&ui);
    ui.drag_to(100.0, 105.0).unwrap();
    ui.drag_to(100.0, 100.0).unwrap();
    let moved = offset(&ui) - caught;
    assert!(
        (0.0..=20.5).contains(&moved),
        "the finger travelled 20 px, not the gap to where the last one lifted: {moved}"
    );
    ui.release(Selector::Point(100.0, 100.0)).unwrap();
}

#[test]
fn a_box_of_rows_comes_to_rest_on_a_row() {
    for (ms, to) in [(40, 30.0), (90, 22.0), (300, 70.0), (16, 95.0)] {
        let mut ui = harness(Some(Some(ROW)));
        ui.flick(Selector::Point(100.0, 110.0), Selector::Point(100.0, to), ms)
            .unwrap();
        ui.advance(5000);
        let end = offset(&ui);
        assert_eq!(end % f64::from(ROW), 0.0, "{ms} ms to {to}: rests at {end}");
        assert!(end > 0.0);
    }
}

#[test]
fn every_flick_stays_in_the_list_and_ends() {
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = |below: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % below
    };
    for _ in 0..40 {
        let mut ui = harness(Some(None));
        let from = 10.0 + next(100) as f32;
        let to = from + next(400) as f32 - 200.0;
        ui.flick(Selector::Point(100.0, from), Selector::Point(100.0, to), 16 + next(300))
            .unwrap();
        ui.advance(4000);
        let end = offset(&ui);
        assert!((0.0..=3880.0).contains(&end), "from {from} to {to}: {end}");
        assert!(!ui.gliding(), "from {from} to {to} still glides");
        ui.assert_clean();
    }
}

#[test]
fn a_value_follows_the_drag_glides_and_settles_on_a_whole_number() {
    let mut ui = harness(None);
    let wheel = ui.rect("wheel").unwrap();
    let (x, y) = (wheel.x + wheel.width / 2.0, wheel.y + wheel.height / 2.0);
    ui.click("wheel").unwrap();
    assert_eq!(ui.app().taps, 1, "a tap is a press");
    assert!(ui.app().slides.is_empty());

    ui.press_down(Selector::Point(x, y)).unwrap();
    ui.drag_to(x, y - 20.0).unwrap();
    ui.drag_to(x, y - 70.0).unwrap();
    assert_eq!(
        ui.app().wheel,
        3.0 + 50.0 / f64::from(ROW),
        "up by 50 from where the slop ended"
    );
    ui.release(Selector::Point(x, y - 70.0)).unwrap();
    assert_eq!(ui.app().taps, 1, "a drag is not a tap");
    assert!(ui.gliding(), "it settles on a row");
    ui.advance(500);
    assert_eq!(ui.app().wheel, 4.0);
    assert_eq!(
        ui.app().slides.iter().filter(|slide| slide.settled).count(),
        1,
        "settled once"
    );

    ui.flick(Selector::Point(x, y), Selector::Point(x, y - 100.0), 60)
        .unwrap();
    ui.advance(3000);
    let value = ui.app().wheel;
    assert!(value > 8.0 && value.fract() == 0.0 && value <= 59.0, "{value}");
    assert!(ui.app().slides.last().is_some_and(|slide| slide.settled));
    ui.flick(Selector::Point(x, y), Selector::Point(x, y + 140.0), 30)
        .unwrap();
    ui.advance(3000);
    assert_eq!(ui.app().wheel, 0.0, "a flick down stops at the first row");
    ui.assert_clean();
}

#[test]
fn a_flick_or_drag_from_a_node_named_by_key_moves_what_pans_under_it() {
    let mut ui = harness(None);
    let wheel = ui.rect("wheel").unwrap();
    let above = Selector::Point(wheel.x + wheel.width / 2.0, wheel.y + wheel.height / 2.0 - 100.0);
    ui.flick("wheel", above, 60).unwrap();
    ui.advance(3000);
    assert!(ui.app().wheel > 3.0, "the wheel turned: {}", ui.app().wheel);
    assert_eq!(ui.app().taps, 0, "a flick is not a tap");

    let mut touch = harness(Some(None));
    touch.drag("row_2", Selector::Point(100.0, 10.0)).unwrap();
    assert!(offset(&touch) > 0.0, "the list follows the finger");
    assert!(touch.app().pressed.is_empty(), "a pan clicks nothing");
    touch.assert_clean();
}
