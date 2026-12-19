use zelazo_app::Element;
use zelazo_ir::{
    Dimension, LayoutStyle, NodeKey, Overflow, Polyline, Role, Size, Spin, State, Style, Value,
    tokens::{color, radius},
};

use crate::style::{boxed, token};

const BAR_HEIGHT: f32 = 8.0;

const SPINNER_TURN_MS: u32 = 900;
const SPINNER_STEPS: u16 = 24;
const SPINNER_SWEEP: f32 = 270.0;
const SPINNER_START: f32 = -90.0;

/// An arc that turns on the clock while something of unknown length is going on, `size` units wide. It is a progress
/// bar without a value in the tree. The turning is done by the window's animator, so it costs no view, layout or scene.
pub fn spinner<Msg>(key: &str, name: impl Into<String>, size: f32) -> Element<Msg> {
    let width = (size / 8.0).max(1.5);
    let radius = (size - width) / 2.0;
    let line = Polyline::arc([size / 2.0, size / 2.0], radius, SPINNER_START, SPINNER_SWEEP, width)
        .spinning(Spin::new(SPINNER_TURN_MS, SPINNER_STEPS));
    Element::new(key, Role::ProgressBar)
        .named(name.into())
        .state(State {
            busy: true,
            ..State::default()
        })
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(size),
                height: Dimension::Px(size),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(Element::line(NodeKey::joined(key, "-arc"), line).style(Style {
            foreground: Some(token(color::ACCENT)),
            ..Style::default()
        }))
}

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
    fn a_spinner_is_a_busy_named_progress_bar_without_a_value_around_one_turning_arc() {
        let built = spinner::<u8>("s", "Loading", 24.0).build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        assert_eq!((built.node.role, built.node.state.value), (Role::ProgressBar, None));
        assert!(built.node.state.busy);
        assert_eq!(built.node.children.len(), 1);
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
