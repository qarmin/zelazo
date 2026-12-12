use zelazo_app::Element;
use zelazo_ir::tokens::{color, radius};
use zelazo_ir::{Dimension, LayoutStyle, NodeKey, Overflow, Role, Size, State, Value};

use crate::style::boxed;

const BAR_HEIGHT: f32 = 8.0;

/// A horizontal bar showing `value` from 0.0 to 1.0; anything else (NaN, infinite, outside the range) is clamped.
pub fn progress_bar<Msg>(key: &str, name: impl Into<String>, value: f32) -> Element<Msg> {
    let shown = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    let fill = Element::container(NodeKey::joined(key, "-fill"))
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Percent(shown * 100.0),
                height: Dimension::Percent(100.0),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(boxed(color::ACCENT, None, radius::FULL));
    Element::new(key, Role::ProgressBar)
        .named(name.into())
        .state(State {
            value: Some(Value::Number(f64::from(shown))),
            ..State::default()
        })
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(BAR_HEIGHT),
            },
            shrink: 0.0,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .style(boxed(color::SURFACE_VARIANT, None, radius::FULL))
        .child(fill)
}

#[cfg(test)]
mod tests {
    use zelazo_ir::NodeKey;

    use super::*;

    fn fill_percent(value: f32) -> (Option<Value>, Dimension) {
        let node = progress_bar::<u8>("p", "Saving", value).build().node;
        let fill = node.find(&NodeKey::new("p-fill")).expect("fill").layout.size.width;
        (node.state.value, fill)
    }

    #[test]
    fn the_fill_width_and_the_node_value_follow_the_progress() {
        assert_eq!(
            fill_percent(0.25),
            (Some(Value::Number(0.25)), Dimension::Percent(25.0))
        );
        assert_eq!(fill_percent(0.0).1, Dimension::Percent(0.0));
        assert_eq!(fill_percent(1.0).1, Dimension::Percent(100.0));
    }

    #[test]
    fn out_of_range_and_non_finite_values_are_clamped() {
        assert_eq!(fill_percent(-3.0).0, Some(Value::Number(0.0)));
        assert_eq!(fill_percent(7.0).0, Some(Value::Number(1.0)));
        assert_eq!(fill_percent(f32::NAN).0, Some(Value::Number(0.0)));
        assert_eq!(fill_percent(f32::INFINITY).0, Some(Value::Number(0.0)));
    }

    #[test]
    fn the_bar_is_a_named_progress_bar_without_diagnostics() {
        let built = progress_bar::<u8>("p", "Saving", 0.5).build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        assert_eq!(
            (built.node.role, built.node.name),
            (Role::ProgressBar, Some("Saving".into()))
        );
    }
}
