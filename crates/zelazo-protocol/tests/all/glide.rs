//! A glide after a flick seen through the protocol: `sample` records every frame of it and `wait` with `still`
//! lets it end.

use serde_json::{Value, json};
use zelazo_app::{App, Element, Slide, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, PanAxis, PanValue, Size};
use zelazo_protocol::{Server, TIMEOUT};
use zelazo_test::Harness;

const ROW: f32 = 20.0;

/// A wheel of 100 rows, its row shown as text, and every step of it the application heard.
#[derive(Default)]
struct Wheel {
    row: f64,
    heard: Vec<Slide>,
}

impl App for Wheel {
    type Msg = Slide;

    fn update(&mut self, slide: Slide) -> Task<Slide> {
        self.row = slide.value;
        self.heard.push(slide);
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Slide> {
        let turn = PanValue {
            value: self.row,
            min: 0.0,
            max: 99.0,
            axis: PanAxis::Vertical,
            unit: -ROW,
            whole: true,
            elastic: false,
            max_speed: None,
        };
        Element::container("wheel")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(100.0),
                    height: Dimension::Px(100.0),
                },
                ..LayoutStyle::default()
            })
            .on_slide(turn, |slide| slide)
            .child(Element::text("row", format!("row {:.1}", self.row)))
    }
}

fn call(server: &mut Server<Wheel>, method: &str, params: &Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
    serde_json::from_str(&server.handle_line(&line).expect("an answer")).expect("JSON")
}

fn flick() -> Value {
    json!({"action": "drag", "from": {"point": {"x": 50, "y": 90}}, "to": {"point": {"x": 50, "y": 10}}, "ms": 64})
}

#[test]
fn a_tape_of_a_flick_shows_the_wheel_turning_between_its_moments_and_when_it_stops() {
    let mut server = Server::new(Harness::new(Wheel::default()).size(200, 200));
    let at_ms: Vec<u64> = (0..=30).map(|step| step * 100).collect();
    let answer = call(&mut server, "sample", &json!({"input": flick(), "at_ms": at_ms}));
    let steps = answer
        .pointer("/result/steps")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("a tape: {answer}"));
    assert_eq!(steps[0]["gliding"], json!(true), "{steps:?}");
    assert!(
        steps[1..4]
            .iter()
            .all(|step| step["lines"].to_string().contains("(row)")),
        "the row changes at every early moment: {steps:?}"
    );
    let stopped = steps
        .iter()
        .position(|step| step.get("gliding").is_none())
        .expect("the glide ends");
    assert!(steps[stopped..].iter().all(|step| step["animating"] == json!(false)));
    assert!(
        steps[stopped + 1..]
            .iter()
            .all(|step| step["lines"].as_array().is_some_and(Vec::is_empty)),
        "nothing moves after it: {steps:?}"
    );

    let heard = &server.harness().app().heard;
    let settled: Vec<&Slide> = heard.iter().filter(|slide| slide.settled).collect();
    assert_eq!(settled.len(), 1, "it settles once");
    assert_eq!(settled[0].value.fract(), 0.0, "on a whole row");
    let gliding = heard.iter().filter(|slide| !slide.settled).count();
    assert!(
        gliding as u64 >= stopped as u64 * 100 / 16 - 4,
        "every frame of the glide is a step the application hears, not only the moments of the tape: {gliding}"
    );
    let values: Vec<f64> = heard.iter().map(|slide| slide.value).collect();
    assert!(values.windows(2).all(|pair| pair[1] >= pair[0]), "{values:?}");
}

#[test]
fn wait_still_lets_a_glide_end_on_the_application_clock() {
    let mut server = Server::new(Harness::new(Wheel::default()).size(200, 200));
    let answer = call(&mut server, "input", &flick());
    assert!(answer.get("error").is_none(), "{answer}");
    assert!(server.harness().gliding());
    let answer = call(&mut server, "wait", &json!({"still": true}));
    let elapsed = answer.pointer("/result/elapsed_ms").and_then(Value::as_u64);
    assert!(elapsed.is_some_and(|ms| ms > 100 && ms < 3000), "{answer}");
    assert!(!server.harness().gliding());
    assert!(server.harness().app().heard.last().is_some_and(|slide| slide.settled));
    let idle = call(&mut server, "wait", &json!({"still": true}));
    assert_eq!(idle.pointer("/result/elapsed_ms"), Some(&json!(0)), "{idle}");

    call(&mut server, "input", &flick());
    let short = call(&mut server, "wait", &json!({"still": true, "timeout_ms": 32}));
    assert_eq!(short.pointer("/error/code"), Some(&json!(TIMEOUT)), "{short}");
    let neither = call(&mut server, "wait", &json!({}));
    assert_eq!(neither.pointer("/error/code"), Some(&json!(-32602)), "{neither}");
}
