use super::*;

const STEPS: Steps = Steps {
    min: 0.0,
    max: 255.0,
    step: 5.0,
    scale: SliderScale::Linear,
};

fn logarithmic(min: f64, max: f64, step: f64) -> Steps {
    Steps {
        min,
        max,
        step,
        scale: SliderScale::Logarithmic { smallest: 1.0 },
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

#[test]
fn values_snap_to_steps_inside_the_range() {
    assert_eq!(STEPS.snap(12.4), 10.0);
    assert_eq!(STEPS.snap(-3.0), 0.0);
    assert_eq!(STEPS.snap(300.0), 255.0);
    assert_eq!(STEPS.snap(f64::NAN), 0.0);
    assert_eq!(STEPS.fraction(127.5), 0.5);
    assert_eq!(STEPS.value_at(0.5), 130.0);
    assert_eq!((STEPS.value_at(-1.0), STEPS.value_at(7.0)), (0.0, 255.0));
}

#[test]
fn keys_step_page_and_jump_to_the_ends() {
    assert_eq!(STEPS.key(Key::Right, 100.0), Some(105.0));
    assert_eq!(STEPS.key(Key::Down, 0.0), Some(0.0));
    assert_eq!(STEPS.key(Key::PageUp, 100.0), Some(150.0));
    assert_eq!(STEPS.key(Key::End, 3.0), Some(255.0));
    assert_eq!(STEPS.key(Key::Tab, 3.0), None);
}

#[test]
fn the_end_of_a_range_between_two_steps_is_a_value_too() {
    let steps = Steps::over(&(0.0..=10.0)).by(3.0);
    assert_eq!(
        [4.0, 9.4, 9.6, 10.0, 99.0].map(|value| steps.snap(value)),
        [3.0, 9.0, 10.0, 10.0, 10.0]
    );
    assert_eq!((steps.value_at(0.97), steps.value_at(1.0)), (10.0, 10.0));
    assert_eq!([Key::Right, Key::End].map(|key| steps.key(key, 9.0)), [Some(10.0); 2]);
    assert_eq!(steps.key(Key::Right, 10.0), Some(10.0));
    assert_eq!(steps.key(Key::Left, 10.0), Some(9.0));
    let short = Steps::over(&(0.0..=0.5));
    assert_eq!([0.2, 0.3].map(|value| short.snap(value)), [0.0, 0.5]);
}

#[test]
fn a_value_a_slider_gave_stays_where_it_is() {
    for (min, max, step) in [
        (0.0, 10.0, 3.0),
        (-1.0, 1.0, 0.3),
        (0.0, 1.0, 0.1),
        (0.1, 0.7, 0.25),
        (0.0, 0.5, 1.0),
    ] {
        let steps = Steps::over(&(min..=max)).by(step);
        for at in 0..=100 {
            let value = steps.value_at(f64::from(at) / 100.0);
            for value in [Some(value), steps.key(Key::Right, value), steps.key(Key::Left, value)] {
                let value = value.unwrap();
                assert_eq!(steps.snap(value), value, "{steps:?}");
            }
        }
        let up = |value: &f64| steps.key(Key::Right, *value).filter(|next| next > value);
        let values: Vec<f64> = std::iter::successors(Some(min), up).collect();
        assert_eq!(values.last(), Some(&max), "{steps:?}");
        for pair in values.windows(2) {
            assert_eq!(steps.key(Key::Left, pair[1]), Some(pair[0]), "{steps:?}");
        }
    }
}

#[test]
fn without_steps_a_key_moves_a_hundredth_of_the_track() {
    let free = Steps { step: 0.0, ..STEPS };
    assert_eq!(free.snap(12.4), 12.4);
    assert!(near(free.key(Key::Right, 0.0).unwrap(), 2.55));
    assert!(near(free.key(Key::PageDown, 255.0).unwrap(), 229.5));
}

#[test]
fn every_decade_of_a_logarithmic_range_is_as_long() {
    let steps = logarithmic(1.0, 10_000.0, 0.0);
    for (value, fraction) in [(1.0, 0.0), (10.0, 0.25), (100.0, 0.5), (10_000.0, 1.0)] {
        assert!(near(steps.fraction(value), fraction), "{value}");
        assert!(near(steps.value_at(fraction), value), "{value}");
    }
    let below_zero = logarithmic(-10_000.0, -1.0, 0.0);
    assert!(near(below_zero.fraction(-100.0), 0.5));
    assert!(near(below_zero.value_at(0.25), -1000.0));
}

#[test]
fn a_logarithmic_range_around_zero_is_even_there_and_the_same_on_both_sides() {
    let steps = logarithmic(-1000.0, 1000.0, 0.0);
    assert!(near(steps.fraction(0.0), 0.5));
    assert!(near(steps.fraction(10.0) + steps.fraction(-10.0), 1.0));
    for value in [-1000.0, -31.0, -0.5, 0.0, 0.25, 7.0, 999.0] {
        assert!(near(steps.value_at(steps.fraction(value)), value), "{value}");
    }
    let odd = Steps {
        scale: SliderScale::Logarithmic { smallest: f64::NAN },
        ..steps
    };
    assert!(odd.fraction(10.0).is_finite());
}

#[test]
fn a_key_on_a_logarithmic_scale_grows_with_the_value_and_always_moves() {
    let steps = logarithmic(1.0, 1_000_000.0, 1.0);
    assert_eq!(
        steps.key(Key::Right, 1.0),
        Some(2.0),
        "a step where a hundredth of the track is less"
    );
    let up = steps.key(Key::Right, 100_000.0).unwrap();
    assert!((114_000.0..116_000.0).contains(&up), "{up}");
    assert_eq!(steps.key(Key::Left, 1.0), Some(1.0));
    assert_eq!(steps.key(Key::PageUp, 900_000.0), Some(1_000_000.0));
}

#[test]
fn an_empty_or_turned_range_stays_at_its_start() {
    for (min, max) in [(5.0, 5.0), (9.0, 2.0)] {
        for scale in [SliderScale::Linear, SliderScale::Logarithmic { smallest: 1.0 }] {
            let steps = Steps {
                min,
                max,
                step: 1.0,
                scale,
            };
            assert_eq!((steps.fraction(7.0), steps.value_at(0.5)), (0.0, min));
            assert_eq!(steps.key(Key::Right, min), Some(min));
        }
    }
}

#[test]
fn the_start_of_an_upright_track_is_its_bottom() {
    let flat = Track {
        length: 116.0,
        thumb: 16.0,
        thickness: 4.0,
        vertical: false,
        from_right: false,
        shape: ThumbShape::Circle,
    };
    let upright = Track { vertical: true, ..flat };
    assert_eq!((flat.fraction_at(8.0, 0.0), flat.fraction_at(108.0, 0.0)), (0.0, 1.0));
    assert_eq!(
        (upright.fraction_at(0.0, 108.0), upright.fraction_at(0.0, 8.0)),
        (0.0, 1.0)
    );
    assert_eq!(flat.center(0.5), 58.0);
    let turned = Track {
        from_right: true,
        ..flat
    };
    assert_eq!(
        (turned.fraction_at(108.0, 0.0), turned.fraction_at(8.0, 0.0)),
        (0.0, 1.0)
    );
    let left = |track: Track| {
        track
            .line::<()>("line".into(), (0.0, 30.0), color::ACCENT)
            .build()
            .node
            .layout
            .inset
            .left
    };
    assert_eq!((left(flat), left(turned)), (Some(0.0), Some(86.0)));
}

#[test]
fn ticks_stand_on_multiples_and_not_in_a_gray_bar() {
    let track = Track {
        length: 116.0,
        thumb: 16.0,
        thickness: 4.0,
        vertical: false,
        from_right: false,
        shape: ThumbShape::Circle,
    };
    let count = |every: f64| track.ticks::<()>("s", STEPS, every).len();
    assert_eq!(count(50.0), 6);
    assert_eq!(count(1.0), 0, "255 lines on 100 pixels");
    assert_eq!((count(0.0), count(-5.0), count(f64::NAN)), (0, 0, 0));
}

#[test]
fn a_range_read_from_no_data_draws_and_answers_like_an_empty_one() {
    let (infinite, nan) = (f64::INFINITY, f64::NAN);
    for (min, max) in [
        (infinite, -infinite),
        (nan, nan),
        (nan, 1.0),
        (0.0, infinite),
        (-infinite, infinite),
    ] {
        for scale in [SliderScale::Linear, SliderScale::Logarithmic { smallest: 1.0 }] {
            for step in [0.0, 1.0, nan] {
                let steps = Steps {
                    scale,
                    ..Steps::over(&(min..=max)).by(step)
                };
                for value in [0.5, nan, infinite] {
                    let (snapped, fraction) = (steps.snap(value), steps.fraction(value));
                    assert!(
                        snapped.is_finite() && (0.0..=1.0).contains(&fraction),
                        "{steps:?} {value}"
                    );
                }
                assert!(steps.value_at(0.5).is_finite(), "{steps:?}");
                assert!(steps.key(Key::Right, 0.5).is_some_and(f64::is_finite), "{steps:?}");
            }
        }
    }
}

#[test]
fn a_value_on_a_step_is_the_number_a_person_would_write() {
    let tenths = Steps::over(&(0.0..=1.0)).by(0.1);
    let shown: Vec<String> = (0..=10)
        .map(|count| tenths.snap(f64::from(count) / 10.0).to_string())
        .collect();
    assert_eq!(
        shown,
        ["0", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1"]
    );
    assert_eq!(Steps::over(&(-0.35..=1.0)).by(0.2).snap(0.3), 0.25);
    let thirds = Steps::over(&(0.0..=1.0)).by(1.0 / 3.0);
    assert_eq!(
        thirds.snap(0.3),
        1.0 / 3.0,
        "a step no decimals can write stays as it is"
    );
}
