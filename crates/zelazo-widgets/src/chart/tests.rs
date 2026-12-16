use super::*;

#[test]
fn ticks_are_round_and_cover_the_data() {
    assert_eq!(nice_ticks(0.0, 10.0, 5), [0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
    assert_eq!(nice_ticks(3.2, 97.0, 5), [0.0, 20.0, 40.0, 60.0, 80.0, 100.0]);
    assert_eq!(nice_ticks(-0.3, 0.4, 4), [-0.4, -0.2, 0.0, 0.2, 0.4].map(|v: f64| v));
    assert_eq!(
        nice_ticks(5.0, 5.0, 4),
        [4.0, 4.5, 5.0, 5.5, 6.0],
        "one value gets room around it"
    );
    assert!(nice_ticks(f64::NAN, 1.0, 4).is_empty());
}

#[test]
fn labels_are_short() {
    assert_eq!(tick_label(0.2), "0.2");
    assert_eq!(tick_label(40.0), "40");
    assert_eq!(tick_label(-0.0), "0");
    assert_eq!(tick_label(20_000.0), "20k");
    assert_eq!(tick_label(0.30000000000000004), "0.3");
}
