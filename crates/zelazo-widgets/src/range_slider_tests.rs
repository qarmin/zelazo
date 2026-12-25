use zelazo_app::Built;

use super::*;

fn thumbs(low: f64, high: f64, least_gap: f64) -> Thumbs {
    Thumbs {
        low,
        high,
        least_gap,
        steps: Steps {
            min: 0.0,
            max: 10.0,
            step: 1.0,
            scale: SliderScale::Linear,
        },
    }
}

#[test]
fn a_press_takes_the_nearer_thumb_and_the_one_that_can_move_when_they_meet() {
    assert_eq!(thumbs(2.0, 6.0, 0.0).nearest(0.3), RangeEnd::Low);
    assert_eq!(thumbs(2.0, 6.0, 0.0).nearest(0.5), RangeEnd::High);
    let together = thumbs(5.0, 5.0, 0.0);
    assert_eq!(
        (together.nearest(0.4), together.nearest(0.6)),
        (RangeEnd::Low, RangeEnd::High)
    );
    assert_eq!(thumbs(0.0, 0.0, 0.0).nearest(0.0), RangeEnd::High);
    assert_eq!(thumbs(10.0, 10.0, 0.0).nearest(1.0), RangeEnd::Low);
}

#[test]
fn a_thumb_stops_at_the_other_one_or_at_the_gap() {
    let apart = thumbs(2.0, 6.0, 0.0);
    assert_eq!(
        (apart.bounded(RangeEnd::Low, 9.0), apart.bounded(RangeEnd::High, 0.0)),
        (6.0, 2.0)
    );
    let gapped = thumbs(2.0, 6.0, 3.0);
    assert_eq!(
        (gapped.bounded(RangeEnd::Low, 9.0), gapped.bounded(RangeEnd::High, 0.0)),
        (3.0, 5.0)
    );
    assert_eq!(
        thumbs(0.0, 1.0, 3.0).bounded(RangeEnd::Low, 1.0),
        0.0,
        "never outside the range"
    );
}

#[test]
fn a_gap_that_is_no_whole_number_of_steps_keeps_the_thumbs_on_steps() {
    let gapped = thumbs(2.0, 6.0, 1.5);
    assert_eq!(
        (gapped.bounded(RangeEnd::Low, 9.0), gapped.bounded(RangeEnd::High, 0.0)),
        (4.0, 4.0)
    );
    let mut uneven = thumbs(8.0, 10.0, 0.5);
    uneven.steps.step = 4.0;
    assert_eq!(
        (uneven.bounded(RangeEnd::Low, 10.0), uneven.bounded(RangeEnd::High, 0.0)),
        (8.0, 10.0),
        "the end of the range is a step too"
    );
}

#[test]
fn the_state_tells_both_values_when_one_changed() {
    let mut state = RangeState::new(2.0, 6.0);
    assert_eq!(
        state.apply(RangeInput::Press {
            end: RangeEnd::Low,
            value: 2.0,
            beside: 0.0
        }),
        None
    );
    assert!(state.is_dragging());
    assert_eq!(state.apply(RangeInput::Move(RangeEnd::Low, 4.0)), Some((4.0, 6.0)));
    assert_eq!(state.apply(RangeInput::Release), None);
    assert!(!state.is_dragging());
    assert_eq!(RangeState::new(6.0, 2.0).high, 6.0, "turned ends meet");
}

#[test]
fn each_thumb_is_a_slider_with_its_value() {
    let cx = ViewCx::default();
    let state = RangeState::new(2.0, 3.0);
    let built: Built<RangeInput> = range_slider(&cx, "price", "Price", &state, 0.0..=10.0)
        .thumb_names("Price from", "Price to")
        .build(|input| input)
        .build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let low = built.node.find(&NodeKey::new("price-low")).unwrap();
    assert_eq!((low.role, low.name.clone()), (Role::Slider, Some("Price from".into())));
    assert_eq!(low.state.value, Some(Value::Number(2.0)));
    assert!(!low.listens.interactive(), "the track under it hears the pointer");
    assert!(
        !zelazo_behavior::is_focusable(&built.node),
        "only the thumbs are Tab stops"
    );
}
