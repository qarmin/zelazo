use zelazo_app::Built;
use zelazo_ir::{Dimension, Node};

use super::*;

fn built(slider: Slider) -> Built<f64> {
    let built = slider.on_change(|value| value).build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    built
}

fn piece<'a>(built: &'a Built<f64>, name: &str) -> Option<&'a Node> {
    built.node.find(&NodeKey::joined("s", name))
}

/// Where a piece starts and how long it is, from the left.
fn across(node: &Node) -> (f32, f32) {
    let Dimension::Px(width) = node.layout.size.width else {
        panic!("a piece has a width");
    };
    (node.layout.inset.left.unwrap(), width)
}

#[test]
fn the_fill_goes_from_the_start_from_a_value_or_is_not_there() {
    let half = || slider("s", "S", 25.0, -100.0..=100.0).width(216.0);
    assert_eq!(across(piece(&built(half()), "-fill").unwrap()), (0.0, 133.0));
    let around_zero = built(half().fill(SliderFill::From(0.0)));
    assert_eq!(across(piece(&around_zero, "-fill").unwrap()), (108.0, 25.0));
    let below = built(
        slider("s", "S", -50.0, -100.0..=100.0)
            .width(216.0)
            .fill(SliderFill::From(0.0)),
    );
    assert_eq!(across(piece(&below, "-fill").unwrap()), (58.0, 50.0));
    assert!(piece(&built(half().fill(SliderFill::None)), "-fill").is_none());
}

#[test]
fn an_upright_slider_is_high_and_fills_from_the_bottom() {
    let built = built(slider("s", "S", 100.0, 0.0..=100.0).vertical(116.0));
    let size = built.node.layout.size;
    assert_eq!((size.width, size.height), (Dimension::Px(24.0), Dimension::Px(116.0)));
    let fill = piece(&built, "-fill").unwrap();
    assert_eq!(
        (fill.layout.inset.top, fill.layout.size.height),
        (Some(8.0), Dimension::Px(108.0))
    );
}

#[test]
fn a_bar_thumb_is_narrower_and_as_high() {
    let built = built(slider("s", "S", 0.0, 0.0..=1.0).thumb(ThumbShape::Bar).ticks(0.5));
    let thumb = piece(&built, "-thumb").unwrap();
    assert!(across(thumb).1 < 8.0);
    assert_eq!(thumb.layout.size.height, Dimension::Px(16.0));
    assert!(piece(&built, "-tick-2").is_some() && piece(&built, "-tick-3").is_none());
}
