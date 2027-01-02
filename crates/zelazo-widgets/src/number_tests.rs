use super::*;

fn percent() -> NumberSpec {
    NumberSpec::new(0.0..=100.0)
}

fn drag(dx: f32, started: bool) -> NumberInput {
    NumberInput::Drag {
        dx,
        started,
        fine: false,
    }
}

#[test]
fn a_step_decides_how_many_decimals_are_written() {
    let written = |step: f64, value: f64| NumberSpec::new(0.0..=10.0).step(step).digits(value);
    assert_eq!(written(1.0, 3.0), "3");
    assert_eq!(written(5.0, 3.0), "3");
    assert_eq!(written(0.1, 3.0), "3.0");
    assert_eq!(written(0.25, 3.0), "3.00");
    assert_eq!(written(2.5, 3.0), "3.0");
    assert_eq!(written(0.001, 3.0), "3.000");
    assert_eq!(NumberSpec::new(0.0..=1.0).step(0.1).decimals(3).digits(0.5), "0.500");
}

#[test]
fn a_step_that_is_no_step_is_left_out() {
    let spec = NumberSpec::new(0.0..=10.0).step(0.5);
    for step in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(spec.clone().step(step), spec);
    }
}

#[test]
fn typed_text_is_read_with_a_comma_a_minus_sign_and_the_units() {
    let spec = NumberSpec::new(-50.0..=50.0).step(0.1).prefix("x: ").suffix(" mm");
    assert_eq!(spec.text(1.25), "x: 1.2 mm");
    assert_eq!(spec.read("12.5"), Some(12.5));
    assert_eq!(spec.read(" 12,5 "), Some(12.5));
    assert_eq!(spec.read("x: 12,5 mm"), Some(12.5));
    assert_eq!(spec.read("7mm"), Some(7.0));
    assert_eq!(spec.read("\u{2212}3"), Some(-3.0));
    assert_eq!(spec.read("0.26"), Some(0.3), "rounded to what is shown");
    assert_eq!(spec.read("900"), Some(50.0), "out of range is the end of the range");
    for text in ["", "-", "1,234.5", "abc", "nan", "inf", "1e999"] {
        assert_eq!(spec.read(text), None, "{text:?}");
    }
}

#[test]
fn the_decimal_mark_of_a_language_is_written_and_read() {
    let spec = NumberSpec::new(-10.0..=10.0).step(0.5).suffix(" mm").decimal_mark(',');
    assert_eq!(
        (spec.text(-1.5).as_str(), spec.digits(-0.01).as_str()),
        ("-1,5 mm", "0,0")
    );
    assert_eq!((spec.read("1,5 mm"), spec.read("1.5")), (Some(1.5), Some(1.5)));
    let mut state = NumberState::new(1.5);
    state.apply(NumberInput::Edit, &spec);
    assert_eq!(state.draft(), Some("1,5"));
    assert_eq!(state.apply(NumberInput::Step(1), &spec), Some(2.0));
    assert_eq!(state.draft(), Some("2,0"));
}

#[test]
fn a_negative_value_that_rounds_to_zero_has_no_sign() {
    let spec = NumberSpec::new(-1.0..=1.0).step(0.1);
    assert_eq!(spec.digits(-0.04), "0.0");
    assert_eq!(spec.read("-0.04").map(f64::to_bits), Some(0.0_f64.to_bits()));
}

#[test]
fn a_drag_adds_up_slow_moves_and_comes_back_at_once_from_an_end() {
    let spec = percent().speed(0.25);
    let mut state = NumberState::new(98.0);
    assert_eq!(state.apply(drag(1.0, true), &spec), None, "not a drag yet");
    assert!(!state.is_dragging());
    assert_eq!(
        state.apply(drag(3.0, false), &spec),
        Some(99.0),
        "the four pixels count"
    );
    assert!(state.is_dragging());
    assert_eq!(state.apply(drag(1.0, false), &spec), None);
    assert_eq!(state.apply(drag(1.0, false), &spec), Some(100.0));
    assert_eq!(state.apply(drag(500.0, false), &spec), None);
    assert_eq!(state.apply(drag(-4.0, false), &spec), Some(99.0));
    assert_eq!(state.apply(NumberInput::Drop, &spec), None);
    assert_eq!((state.is_dragging(), state.draft()), (false, None));
}

#[test]
fn a_drag_goes_by_steps_from_the_start_of_the_range_and_shift_makes_it_finer() {
    let spec = NumberSpec::new(1.0..=21.0).step(5.0).speed(1.0);
    let mut state = NumberState::new(1.0);
    assert_eq!(state.apply(drag(8.0, true), &spec), Some(11.0));
    let mut fine = NumberState::new(1.0);
    let slow = NumberInput::Drag {
        dx: 30.0,
        started: true,
        fine: true,
    };
    assert_eq!(fine.apply(slow, &spec), Some(6.0), "3, on the nearest step");
}

#[test]
fn a_short_range_takes_a_long_drag_and_an_endless_one_a_step_a_pixel() {
    let mut short = NumberState::new(0.0);
    assert_eq!(short.apply(drag(150.0, true), &NumberSpec::new(0.0..=10.0)), Some(5.0));
    let endless = NumberSpec::new(f64::NEG_INFINITY..=f64::INFINITY).step(0.5);
    let mut state = NumberState::new(0.0);
    assert_eq!(state.apply(drag(-10.0, true), &endless), Some(-5.0));
    assert_eq!(state.apply(NumberInput::End(true), &endless), None, "there is no end");
}

#[test]
fn an_unsteady_click_opens_the_number_for_typing() {
    let mut state = NumberState::new(5.0);
    state.apply(drag(2.0, true), &percent());
    state.apply(NumberInput::Drop, &percent());
    assert_eq!((state.value, state.draft()), (5.0, Some("5")));
    assert!(state.opened_selected());
}

#[test]
fn a_draft_is_the_value_only_once_it_is_taken() {
    let spec = percent().step(0.5);
    let mut state = NumberState::new(5.0);
    state.apply(NumberInput::Edit, &spec);
    assert_eq!(state.draft(), Some("5.0"));
    assert_eq!(state.apply(NumberInput::Text("7,5".into()), &spec), None);
    assert_eq!(state.value, 5.0);
    assert_eq!(state.apply(NumberInput::Commit, &spec), Some(7.5));
    assert_eq!(state.draft(), None);
    state.apply(NumberInput::Edit, &spec);
    state.apply(NumberInput::Text("9".into()), &spec);
    assert_eq!(state.apply(NumberInput::Cancel, &spec), None);
    assert_eq!((state.value, state.draft()), (7.5, None));
    state.apply(NumberInput::Type('x'), &spec);
    assert_eq!(state.apply(NumberInput::Commit, &spec), None, "no number, no change");
    assert_eq!(state.value, 7.5);
}

#[test]
fn opening_and_leaving_a_number_keeps_the_digits_that_do_not_show() {
    let mut state = NumberState::new(0.123_456);
    let spec = NumberSpec::new(0.0..=1.0).step(0.01);
    state.apply(NumberInput::Edit, &spec);
    assert_eq!(state.draft(), Some("0.12"));
    assert_eq!(state.apply(NumberInput::Commit, &spec), None);
    assert_eq!(state.value, 0.123_456);
}

#[test]
fn steps_go_from_what_is_typed_and_show_in_the_open_field() {
    let spec = percent();
    let mut state = NumberState::new(5.0);
    assert_eq!(state.apply(NumberInput::Step(-10), &spec), Some(0.0));
    state.apply(NumberInput::Edit, &spec);
    state.apply(NumberInput::Text("40".into()), &spec);
    assert_eq!(state.apply(NumberInput::Step(1), &spec), Some(41.0));
    assert_eq!(state.draft(), Some("41"));
    assert_eq!(state.apply(NumberInput::End(true), &spec), Some(100.0));
}

#[test]
fn a_tenth_added_ten_times_is_one() {
    let spec = NumberSpec::new(0.0..=1.0).step(0.1);
    let mut state = NumberState::new(0.0);
    for _ in 0..10 {
        state.apply(NumberInput::Step(1), &spec);
    }
    assert_eq!(state.value, 1.0);
}

#[test]
fn what_is_no_number_stays_inside_a_range_without_a_start() {
    let spec = NumberSpec::new(f64::NEG_INFINITY..=-5.0);
    assert_eq!(spec.fit(f64::NAN), -5.0);
    let spec = percent().speed(f64::NAN);
    let mut state = NumberState::new(50.0);
    let drag = NumberInput::Drag {
        dx: 6.0,
        started: true,
        fine: false,
    };
    let moved = state.apply(drag, &spec).unwrap();
    assert!((50.0..60.0).contains(&moved), "{moved}");
}
